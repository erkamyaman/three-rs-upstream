//! Moving least squares material point method, as in webgpu_compute_particles_fluid.
//! Transfer mass and velocity, compute pressure and viscosity, solve on a 64³
//! grid, then interpolate both the velocity and its affine field back to particles.
use three_rs::core::IndirectStorageBufferAttribute;
use three_rs::nodes::code::wgsl_fn;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::{Renderer, Vector3};

pub const MAX_PARTICLES: usize = 8192 * 16;
pub const INITIAL_COUNT: usize = 8192 * 4;
const SIDE: u32 = 64;
const CELLS: usize = (SIDE * SIDE * SIDE) as usize;
const FIXED_POINT: f64 = 1e7;
const GROUP: u32 = 64;
// A pair of vec3s and the three columns of a mat3, each padded to 16 bytes.
const STRIDE: u32 = 5;

pub struct Fluid {
    pub particles: StorageArray,
    pub count: usize,
    particle_count: SettableValue,
    dt: SettableValue,
    origin: SettableValue,
    direction: SettableValue,
    force: SettableValue,
    dispatch: [IndirectStorageBufferAttribute; 3],
    workgroups: ComputeFlow,
    clear: ComputeFlow,
    p2g_mass: ComputeFlow,
    p2g_stress: ComputeFlow,
    update_grid: ComputeFlow,
    g2p: ComputeFlow,
}

fn particle(particles: &StorageArray, slot: u32) -> NodeRef {
    particles.element(instance_index().mul(uint(STRIDE)).add(uint(slot)))
}

fn padded(v: NodeRef) -> NodeRef {
    vec4_join(vec![v, float(0.)])
}

fn gradient(particles: &StorageArray) -> NodeRef {
    join(
        Type::Mat3,
        (2..5).map(|slot| particle(particles, slot).xyz()).collect(),
    )
}

fn unpack(raw: &StorageArray, cell: &NodeRef, lane: u32) -> NodeRef {
    atomic_load(raw.element(cell.mul(uint(4)).add(uint(lane))))
        .to(Type::F32)
        .div(FIXED_POINT)
}

fn deposit(raw: &StorageArray, cell: &NodeRef, values: NodeRef, lanes: u32) -> Vec<NodeRef> {
    (0..lanes)
        .map(|lane| {
            atomic_add(
                raw.element(cell.mul(uint(4)).add(uint(lane))),
                values.element(lane as usize).mul(FIXED_POINT).to(Type::I32),
            )
        })
        .collect()
}

// Quadratic B-spline support. Iterating X then Y then Z preserves the order
// of floating-point sums, in particular density and the affine field.
fn stencil(
    position: &NodeRef,
    apply: impl FnOnce(NodeRef, NodeRef, NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let grid = to_var(None, position.mul(float(SIDE)));
    let diff = grid.fract().sub(0.5);
    let axis = |d: NodeRef| {
        let a = float(0.5).sub(d.clone());
        let b = float(0.5).add(d.clone());
        to_var(
            None,
            vec3_join(vec![
                float(0.5).mul(a.clone()).mul(a),
                float(0.75).sub(d.mul(d.clone())),
                float(0.5).mul(b.clone()).mul(b),
            ]),
        )
    };
    let wx = axis(diff.x());
    let wy = axis(diff.y());
    let wz = axis(diff.z());
    let nested = loop_n("gx", int(3), |gx| {
        vec![loop_n("gy", int(3), |gy| {
            vec![loop_n("gz", int(3), |gz| {
                let offset = join(
                    Type::UVec3,
                    vec![gx.to(Type::U32), gy.to(Type::U32), gz.to(Type::U32)],
                );
                let cell = grid.to(Type::UVec3).sub(uint(1)).add(offset);
                let index = cell
                    .x()
                    .mul(uint(SIDE * SIDE))
                    .add(cell.y().mul(uint(SIDE)))
                    .add(cell.z());
                let distance = cell.to(Type::Vec3).add(0.5).sub(grid.clone());
                let weight = wx
                    .element_node(gx.clone())
                    .mul(wy.element_node(gy.clone()))
                    .mul(wz.element_node(gz.clone()));
                apply(index, weight, distance)
            })]
        })]
    });
    block(vec![grid, wx, wy, wz], nested)
}

fn mass_kernel(particles: &StorageArray, raw: &StorageArray) -> ComputeFlow {
    let position = particle(particles, 0).xyz();
    let velocity = particle(particles, 1).xyz();
    let c = gradient(particles);
    let scatter = stencil(&position, |cell, weight, distance| {
        let momentum = weight.mul(velocity.add(c.mul(distance)));
        let values = to_var(None, vec4_join(vec![momentum, weight]));
        deposit(raw, &cell, values, 4)
    });
    ComputeFlow::new(vec![scatter], INITIAL_COUNT)
}

fn stress_kernel(particles: &StorageArray, raw: &StorageArray, dt: &NodeRef) -> ComputeFlow {
    let position = particle(particles, 0).xyz();
    let density = to_var(None, float(0.));
    let gather = stencil(&position, |cell, weight, _| {
        vec![density.add_assign(unpack(raw, &cell, 3).mul(weight))]
    });
    // The diagonal pressure term and symmetric velocity gradient form the
    // stress tensor. Particle mass is 1, hence volume = 1 / density.
    let stress = wgsl_fn(
        r"fn fluidStress(C: mat3x3<f32>, density: f32, dt: f32) -> mat3x3<f32> {
        let pressure = max(0.0, (pow(density / 1.5, 5.0) - 1.0) * 50.0);
        let diagonal = mat3x3<f32>(-pressure,0.0,0.0, 0.0,-pressure,0.0, 0.0,0.0,-pressure);
        let stress = diagonal + 0.1 * (C + transpose(C));
        return (dt * ((1.0 / density) * -4.0)) * stress;
    }",
        vec![],
    );
    let term = to_var(
        None,
        call_wgsl(
            &stress,
            vec![
                ("C", gradient(particles)),
                ("density", density.clone()),
                ("dt", dt.clone()),
            ],
        ),
    );
    let scatter = stencil(&position, |cell, weight, distance| {
        let momentum = to_var(None, weight.mul(term.clone()).mul(distance));
        deposit(raw, &cell, momentum, 3)
    });
    ComputeFlow::new(vec![density, gather, term, scatter], INITIAL_COUNT)
}

fn grid_kernel(raw: &StorageArray, velocities: &StorageArray) -> ComputeFlow {
    let i = instance_index();
    let mass = to_var(None, unpack(raw, &i, 3));
    let speed = |lane: u32, coordinate: NodeRef| {
        let wall = coordinate
            .equal(uint(0))
            .or(coordinate.equal(uint(SIDE - 1)));
        wall.select(float(0.), unpack(raw, &i, lane).div(mass.clone()))
    };
    let result = vec4_join(vec![
        speed(0, i.div(uint(SIDE * SIDE))),
        speed(1, i.div(uint(SIDE)).modulo(uint(SIDE))),
        speed(2, i.modulo(uint(SIDE))),
        mass.clone(),
    ]);
    ComputeFlow::new(
        vec![if_then(
            mass.greater_than(0.),
            vec![velocities.element(i).assign(result)],
        )],
        CELLS,
    )
}

fn gather_kernel(
    particles: &StorageArray,
    velocities: &StorageArray,
    dt: NodeRef,
    origin: NodeRef,
    direction: NodeRef,
    force: NodeRef,
) -> ComputeFlow {
    let position = to_var(None, particle(particles, 0).xyz());
    let velocity = to_var(None, vec3s(0.));
    let columns = [(); 3].map(|()| to_var(None, vec3s(0.)));
    let gather = stencil(&position, |cell, weight, distance| {
        let sample = to_var(None, velocities.element(cell).xyz().mul(weight));
        let mut accum = vec![sample.clone()];
        for (i, column) in columns.iter().enumerate() {
            accum.push(column.add_assign(sample.mul(distance.element(i))));
        }
        accum.push(velocity.add_assign(sample));
        accum
    });
    let mut body = vec![position.clone(), velocity.clone()];
    body.extend(columns.clone());
    body.push(gather);
    for (slot, column) in (2..5).zip(columns) {
        body.push(particle(particles, slot).assign(padded(column.mul(4.))));
    }
    let distance = length(cross(direction, position.sub(origin)));
    let influence = float(1.).sub(distance.mul(3.)).max(0.).pow(2.);
    body.extend([
        velocity.add_assign(vec3(0., -9.81 * 9.81, 0.).mul(dt.clone())),
        velocity.div_assign(float(SIDE)),
        velocity.add_assign(force.mul(influence)),
        position.add_assign(velocity.mul(dt.clone())),
        position.assign(position.clamp(1. / f64::from(SIDE), 1. - 1. / f64::from(SIDE))),
    ]);
    let next = to_var(None, position.add(velocity.mul(dt).mul(2.)));
    let centered = to_var(None, next.sub(0.5));
    let half = vec3s((f64::from(SIDE) * 0.5 - 9.) / f64::from(SIDE));
    let excess = step(half.clone(), abs(centered.clone()))
        .mul(centered.sub(half.mul(sign(centered.clone()))));
    let depth = length(excess.clone()).sub(6. / f64::from(SIDE));
    body.extend([
        next.clone(),
        centered.clone(),
        if_then(
            depth.greater_than(0.),
            vec![centered.sub_assign(excess.normalize().mul(depth).mul(1.3))],
        ),
        velocity.add_assign(centered.add(0.5).sub(next)),
        particle(particles, 0).assign(padded(position)),
        particle(particles, 1).assign(padded(velocity.mul(float(SIDE)))),
    ]);
    ComputeFlow::new(body, INITIAL_COUNT)
}

impl Fluid {
    pub fn new() -> Self {
        let mut random = DeterministicRandom::new();
        random.skip(5); // Inspector list IDs before setupBuffers().
        let mut data = vec![0.; MAX_PARTICLES * 20];
        for record in data.as_chunks_mut::<20>().0 {
            for channel in &mut record[..3] {
                *channel = (random.next() * 0.8 + 0.1) as f32;
            }
        }
        let particles = storage_f32(&data, Type::Vec4);
        let raw = instanced_array(CELLS * 4, Type::I32).to_atomic();
        let velocities = instanced_array(CELLS, Type::Vec4);
        let (dt, dt_value) = uniform_settable(Type::F32, vec![1. / 60.]);
        let (origin, origin_value) = uniform_settable(Type::Vec3, vec![0.; 3]);
        let (direction, direction_value) = uniform_settable(Type::Vec3, vec![0.; 3]);
        let (force, force_value) = uniform_settable(Type::Vec3, vec![0.; 3]);
        let clear = ComputeFlow::new(
            (0..4)
                .map(|lane| {
                    atomic_store(
                        raw.element(instance_index().mul(uint(4)).add(uint(lane))),
                        int(0),
                    )
                })
                .collect(),
            CELLS,
        );
        let p2g_mass = mass_kernel(&particles, &raw);
        let p2g_stress = stress_kernel(&particles, &raw, &dt);
        let update_grid = grid_kernel(&raw, &velocities);
        let g2p = gather_kernel(&particles, &velocities, dt, origin, direction, force);
        let (count, particle_count) = uniform_settable(Type::U32, vec![INITIAL_COUNT as f64]);
        let dispatch = [(); 3].map(|()| {
            IndirectStorageBufferAttribute::new(vec![INITIAL_COUNT as u32 / GROUP, 1, 1], 1)
        });
        let layout = struct_type(
            "ParticleDispatch",
            vec![
                StructMember::new("x", Type::U32),
                StructMember::new("y", Type::U32),
                StructMember::new("z", Type::U32),
            ],
        );
        let groups = count.sub(uint(1)).div(uint(GROUP)).add(uint(1));
        let workgroups = ComputeFlow::new(
            dispatch
                .iter()
                .map(|buffer| {
                    storage_struct(buffer, layout.clone())
                        .get("x")
                        .assign(groups.clone())
                })
                .collect(),
            1,
        );
        Self {
            particles,
            count: INITIAL_COUNT,
            particle_count,
            dt: dt_value,
            origin: origin_value,
            direction: direction_value,
            force: force_value,
            dispatch,
            workgroups,
            clear,
            p2g_mass,
            p2g_stress,
            update_grid,
            g2p,
        }
    }

    pub fn set_count(&mut self, count: usize) {
        self.count = count.clamp(1, MAX_PARTICLES);
        self.particle_count.set(vec![self.count as f64]);
        self.p2g_mass.count = self.count;
        self.p2g_stress.count = self.count;
        self.g2p.count = self.count;
    }

    pub fn position(&self) -> NodeRef {
        particle(&self.particles.to_read_only(), 0).xyz()
    }

    pub fn set_pointer(&self, origin: Vector3, direction: Vector3) {
        self.origin.set(origin.to_array().to_vec());
        self.direction.set(direction.to_array().to_vec());
    }

    pub fn step(&self, renderer: &mut Renderer, dt: f64, force: Vector3) {
        self.dt.set(vec![dt.clamp(0.00001, 1. / 60.)]);
        self.force.set(force.to_array().to_vec());
        renderer.compute(&self.workgroups).unwrap();
        renderer.compute(&self.clear).unwrap();
        renderer
            .compute_indirect(&self.p2g_mass, &self.dispatch[0])
            .unwrap();
        renderer
            .compute_indirect(&self.p2g_stress, &self.dispatch[1])
            .unwrap();
        renderer.compute(&self.update_grid).unwrap();
        renderer
            .compute_indirect(&self.g2p, &self.dispatch[2])
            .unwrap();
    }
}

impl Default for Fluid {
    fn default() -> Self {
        Self::new()
    }
}
