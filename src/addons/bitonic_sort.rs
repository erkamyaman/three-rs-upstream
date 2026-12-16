//! GPU sort for unsigned keys, from `examples/jsm/gpgpu/BitonicSort.js`.
//! Each lane processes two keys. Whole workgroups sort in shared memory,
//! then global passes alternate between the caller's buffer and a scratch buffer.

use crate::nodes::tsl::{
    if_else, instance_index, instanced_array, invocation_local_index, loop_options, storage_data,
    to_var, uint, workgroup_array, workgroup_barrier, StorageArray, WorkgroupArray,
};
use crate::nodes::{BufferSource, ComputeFlow, Node, NodeRef, Type};
use crate::{Error, Renderer};

/// One renderer.compute call. Global passes write to the opposite buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatch {
    /// Sort each block of twice the workgroup size independently.
    SwapLocal,
    /// Start a merge by comparing mirrored pairs across workgroups.
    FlipGlobal {
        /// Read from scratch when true, from the data buffer otherwise.
        from_temp: bool,
        /// Number of keys in the block being merged.
        span: u32,
    },
    /// Compare corresponding keys in each half across workgroups.
    DisperseGlobal {
        /// Read from scratch when true, from the data buffer otherwise.
        from_temp: bool,
        /// Number of keys in the block being merged.
        span: u32,
    },
    /// Complete the merge in workgroup memory.
    DisperseLocal {
        /// Operate on scratch when true, on the data buffer otherwise.
        from_temp: bool,
    },
    /// Advance the GPU's algorithm and span for the following step.
    SetAlgo,
    /// Copy the final scratch result back into the caller's data buffer.
    Align,
    /// Reset the GPU's algorithm and spans for the next sort.
    Reset,
}

/// The dispatch sequence and counts, available without a GPU.
#[derive(Debug, PartialEq, Eq)]
pub struct SortPlan {
    /// Number of comparison lanes per swap dispatch.
    pub dispatch_size: u32,
    /// Number of lanes in each workgroup after capping to the input.
    pub workgroup_size: u32,
    /// Number of pairwise swap rounds, including those fused into local passes.
    pub swap_op_count: u32,
    /// Number of sorting steps, excluding bookkeeping and copies.
    pub step_count: u32,
    /// All GPU calls, including bookkeeping and copies.
    pub dispatches: Vec<Dispatch>,
}

/// Plan a power-of-two sort of at least two keys. As in Three, zero selects
/// 64 lanes and small inputs cap the workgroup at half the key count.
/// A full workgroup is required because every lane must reach each barrier.
pub fn plan(count: u32, workgroup_size: u32) -> Option<SortPlan> {
    use Dispatch::*;
    let dispatch_size = count / 2;
    let requested = if workgroup_size == 0 {
        64
    } else {
        workgroup_size
    };
    let workgroup_size = requested.min(dispatch_size);
    if !count.is_power_of_two() || !workgroup_size.is_power_of_two() || workgroup_size > 256 {
        return None;
    }
    let local = workgroup_size * 2;
    let mut dispatches = vec![SwapLocal];
    let mut from_temp = false;
    let mut step_count = 1;
    let mut block = local;
    while block < count {
        block *= 2;
        let mut span = block;
        while span > local {
            dispatches.push(SetAlgo);
            dispatches.push(if span == block {
                FlipGlobal { from_temp, span }
            } else {
                DisperseGlobal { from_temp, span }
            });
            from_temp = !from_temp;
            step_count += 1;
            span /= 2;
        }
        dispatches.extend([SetAlgo, DisperseLocal { from_temp }]);
        step_count += 1;
    }
    if from_temp {
        dispatches.push(Align);
    }
    dispatches.push(Reset);
    let n = count.ilog2();
    Some(SortPlan {
        dispatch_size,
        workgroup_size,
        swap_op_count: n * (n + 1) / 2,
        step_count,
        dispatches,
    })
}

/// Compare opposite ends of the same block.
pub fn get_bitonic_flip_indices(index: NodeRef, span: NodeRef) -> [NodeRef; 2] {
    let half = span.div(uint(2));
    let base = index.div(half.clone()).mul(span.clone());
    let lane = index.modulo(half);
    [
        base.add(lane.clone()),
        base.add(span.sub(lane).sub(uint(1))),
    ]
}

/// Compare matching offsets in the two halves of a block.
pub fn get_bitonic_disperse_indices(index: NodeRef, span: NodeRef) -> [NodeRef; 2] {
    let half = span.div(uint(2));
    let left = index
        .div(half.clone())
        .mul(span)
        .add(index.modulo(half.clone()));
    [left.clone(), left.add(half)]
}

// The two inputs must be captured before either slot is overwritten.
fn local_swap(shared: &WorkgroupArray, [i, j]: [NodeRef; 2]) -> Vec<NodeRef> {
    let a = to_var(None, shared.element(i.clone()));
    let b = to_var(None, shared.element(j.clone()));
    vec![
        workgroup_barrier(),
        a.clone(),
        b.clone(),
        shared.element(i).assign(a.min(b.clone())),
        shared.element(j).assign(a.max(b)),
    ]
}

fn local_pass(data: &StorageArray, lanes: u32, initial: bool) -> Vec<NodeRef> {
    let shared = workgroup_array(Type::U32, 2 * lanes as usize);
    let local = invocation_local_index().mul(uint(2));
    let global = instance_index().mul(uint(2));
    let mut body = vec![
        shared
            .element(local.clone())
            .assign(data.element(global.clone())),
        shared
            .element(local.add(uint(1)))
            .assign(data.element(global.add(uint(1)))),
    ];
    // Use exponents as loop counters: each flip doubles the span and
    // each following disperse halves it, down to a two-element pair.
    let disperse = |levels: NodeRef| {
        loop_options("merge", Type::U32, uint(0), levels.clone(), "<", |j| {
            let span = uint(1).shift_left(levels.sub(j.clone()));
            local_swap(
                &shared,
                get_bitonic_disperse_indices(invocation_local_index(), span),
            )
        })
    };
    let levels = uint((2 * lanes).ilog2());
    body.push(if initial {
        loop_options("level", Type::U32, uint(1), levels, "<=", |i| {
            let span = uint(1).shift_left(i.clone());
            let mut flip = local_swap(
                &shared,
                get_bitonic_flip_indices(invocation_local_index(), span),
            );
            flip.push(disperse(i.sub(uint(1))));
            flip
        })
    } else {
        disperse(levels)
    });
    body.extend([
        workgroup_barrier(),
        data.element(global.clone())
            .assign(shared.element(local.clone())),
        data.element(global.add(uint(1)))
            .assign(shared.element(local.add(uint(1)))),
    ]);
    body
}

// infoStorage holds the next algorithm, its span, and the largest span so
// far. Besides driving global passes it is read by the example's material.
fn set_algo(info: &StorageArray, lanes: u32) -> ComputeFlow {
    let algo = info.element(uint(0));
    let span = info.element(uint(1));
    let largest = info.element(uint(2));
    let grow = to_var(
        None,
        algo.equal(uint(1))
            .select(uint(lanes * 4), largest.mul(uint(2))),
    );
    let shrink = to_var(None, span.div(uint(2)));
    ComputeFlow::new(
        vec![if_else(
            algo.less_than_equal(uint(2)),
            vec![
                grow.clone(),
                algo.assign(uint(3)),
                span.assign(grow.clone()),
                largest.assign(grow),
            ],
            vec![
                shrink.clone(),
                algo.assign(
                    shrink
                        .less_than_equal(uint(lanes * 2))
                        .select(uint(2), uint(4)),
                ),
                span.assign(shrink),
            ],
        )],
        1,
    )
}

/// A reusable, in-place bitonic sort. All data and scratch storage stay on the GPU.
pub struct BitonicSort {
    info: StorageArray,
    steps: Vec<Vec<ComputeFlow>>,
    current: usize,
}

impl BitonicSort {
    /// See [`plan`] for valid sizes. Reject dispatches beyond the renderer's
    /// single-axis WebGPU workgroup limit and inputs other than writable
    /// scalar u32 storage. An atomic view needs different WGSL operations.
    pub fn new(data: &StorageArray, workgroup_size: u32) -> Option<Self> {
        use Dispatch::*;
        let count = u32::try_from(data.count()).ok()?;
        let plan = plan(count, workgroup_size)?;
        let lanes = plan.workgroup_size;
        let largest_dispatch = if plan.dispatches.contains(&Align) {
            count
        } else {
            plan.dispatch_size
        };
        if data.element_ty() != Type::U32 || largest_dispatch / lanes > 65_535 {
            return None;
        }
        let element = data.element(uint(0));
        let Node::BufferElement { buffer, .. } = element.node() else {
            return None;
        };
        match &buffer.source {
            BufferSource::Storage => {}
            BufferSource::StorageData {
                init,
                read_only: false,
            } if init.len() >= data.count() => {}
            _ => return None,
        }
        let info = storage_data(&[1, 2, 2], Type::U32);
        let temp = instanced_array(data.count(), Type::U32);
        let pass = |body, size| {
            let mut flow = ComputeFlow::new(body, size as usize);
            flow.workgroup_size = [lanes, 1, 1];
            flow
        };
        let global = |read: &StorageArray,
                      write: &StorageArray,
                      indices: fn(NodeRef, NodeRef) -> [NodeRef; 2]| {
            let [i, j] = indices(instance_index(), info.element(uint(1)));
            let a = read.element(i.clone());
            let b = read.element(j.clone());
            pass(
                vec![
                    write.element(i).assign(a.min(b.clone())),
                    write.element(j).assign(a.max(b)),
                ],
                plan.dispatch_size,
            )
        };
        let flip =
            [(data, &temp), (&temp, data)].map(|(a, b)| global(a, b, get_bitonic_flip_indices));
        let disperse =
            [(data, &temp), (&temp, data)].map(|(a, b)| global(a, b, get_bitonic_disperse_indices));
        let local = [data, &temp].map(|a| pass(local_pass(a, lanes, false), plan.dispatch_size));
        let next = set_algo(&info, lanes);
        let mut steps = Vec::new();
        for step in plan
            .dispatches
            .split_inclusive(|d| matches!(d, SetAlgo | Reset))
        {
            let mut flows = Vec::new();
            for &dispatch in step {
                flows.push(match dispatch {
                    SwapLocal => pass(local_pass(data, lanes, true), plan.dispatch_size),
                    FlipGlobal { from_temp, .. } => flip[from_temp as usize].clone(),
                    DisperseGlobal { from_temp, .. } => disperse[from_temp as usize].clone(),
                    DisperseLocal { from_temp } => local[from_temp as usize].clone(),
                    SetAlgo => next.clone(),
                    Align => pass(
                        vec![data
                            .element(instance_index())
                            .assign(temp.element(instance_index()))],
                        count,
                    ),
                    Reset => ComputeFlow::new(
                        vec![
                            info.element(uint(0)).assign(uint(1)),
                            info.element(uint(1)).assign(uint(2)),
                            info.element(uint(2)).assign(uint(2)),
                        ],
                        1,
                    ),
                });
            }
            steps.push(flows);
        }
        Some(Self {
            info,
            steps,
            current: 0,
        })
    }

    /// GPU-visible `[algorithm, current span, largest span]` for the next step.
    /// Algorithm values follow Three's StepType: local sort (1), local
    /// disperse (2), global flip (3) and global disperse (4).
    pub fn info_storage(&self) -> &StorageArray {
        &self.info
    }

    /// Number of calls to [`Self::compute_step`] for one complete sort.
    pub fn step_count(&self) -> u32 {
        self.steps.len() as u32
    }

    /// Run one sorting step, aligning the final result and resetting at the end.
    pub fn compute_step(&mut self, renderer: &mut Renderer) -> Result<(), Error> {
        for flow in &self.steps[self.current] {
            renderer.compute(flow)?;
        }
        self.current = (self.current + 1) % self.steps.len();
        Ok(())
    }

    /// Sort the buffer, completing the current cycle if already started.
    pub fn compute(&mut self, renderer: &mut Renderer) -> Result<(), Error> {
        for _ in self.current..self.steps.len() {
            self.compute_step(renderer)?;
        }
        Ok(())
    }
}
