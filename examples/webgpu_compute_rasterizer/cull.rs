// Common instance / meshlet frustum and screen-space LOD selection. The
// helmet page additionally supplies a previous-frame depth pyramid test.
use super::{Buffers, COUNT, MAX_WORK};
use std::cell::RefCell;
use std::rc::Rc;
use three_rs::math::{CoordinateSystem, Frustum, Matrix4};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::PerspectiveCamera;
pub struct View {
    planes: Rc<RefCell<Vec<f64>>>,
    matrix: SettableValue,
    position: SettableValue,
    cot: SettableValue,
    pub size: SettableValue,
}

impl View {
    pub fn update(&self, camera: &PerspectiveCamera) -> Matrix4 {
        let mut vp = Matrix4::identity();
        vp.multiply_matrices(&camera.projection_matrix, &camera.matrix_world_inverse);
        let mut frustum = Frustum::default();
        frustum.set_from_projection_matrix(&vp, CoordinateSystem::WebGl, false);
        let mut data = self.planes.borrow_mut();
        for (dst, plane) in data.as_chunks_mut::<4>().0.iter_mut().zip(frustum.planes) {
            *dst = [
                plane.normal.x,
                plane.normal.y,
                plane.normal.z,
                plane.constant,
            ];
        }
        drop(data);
        self.matrix.set(vp.elements.to_vec());
        self.position
            .set(camera.node.borrow().position.to_array().to_vec());
        self.cot.set(vec![camera.projection_matrix.elements[5]]);

        vp
    }
}

pub struct Params<'a> {
    pub position_node: NodeRef,
    pub viewport: NodeRef,
    pub size: SettableValue,
    pub rate: NodeRef,
    pub error: NodeRef,
    pub radius: f64,
    pub errors: &'a [f64],
    pub history: Option<&'a dyn Fn(NodeRef, NodeRef, NodeRef) -> NodeRef>,
}
pub fn build(buffers: &Buffers, params: Params<'_>) -> (View, ComputeFlow, NodeRef) {
    let Params {
        position_node: pos,
        viewport,
        size,
        rate,
        error,
        radius,
        errors,
        history,
    } = params;
    let planes = Rc::new(RefCell::new(vec![0.; 24]));
    let source = planes.clone();
    let frustum = uniform_array_live(6, move || source.borrow().clone());
    let (vp, matrix) = uniform_settable(Type::Mat4, vec![0.; 16]);
    let (camera, position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let (fov, cot) = uniform_settable(Type::F32, vec![1.]);

    let i = instance_index();

    let angle = time().mul(rate).add(i.to_float());
    let c = angle.cos();
    let s = angle.sin();
    let world = to_var(
        None,
        mat4_join(vec![
            vec4_join(vec![c.clone(), float(0.), s.clone(), float(0.)]),
            vec4(0., 1., 0., 0.),
            vec4_join(vec![s.negate(), float(0.), c, float(0.)]),
            vec4_join(vec![pos.clone(), float(1.)]),
        ]),
    );
    let visible = |name, center: NodeRef, radius: NodeRef| {
        let ok = to_var(None, boolean(true));
        let check = loop_options(name, Type::U32, uint(0), uint(6), "<", |j| {
            let p = frustum.element_vec4(j.clone());
            let outside = p
                .xyz()
                .dot(center.clone())
                .add(p.w())
                .less_than(radius.negate());
            vec![if_then(outside, vec![ok.assign(boolean(false))])]
        });
        (ok, check)
    };
    let (instance_visible, check) = visible("plane", pos.clone(), float(radius));
    let mut checks = vec![instance_visible.clone(), check];
    if let Some(test) = history {
        let hidden = test(pos.clone(), float(radius), fov.clone());
        checks.push(if_then(
            instance_visible.clone(),
            vec![instance_visible.assign(hidden.not())],
        ));
    }
    let pixels = to_var(
        None,
        fov.div(camera.sub(pos).length().max(0.01))
            .mul(viewport.y())
            .div(2.),
    );
    let level = to_var(None, uint(0));
    let mut enqueue = vec![world.clone(), pixels.clone(), level.clone()];
    // Ascending writes leave the coarsest qualifying level selected.
    for (lod, threshold) in errors.iter().enumerate().skip(1) {
        enqueue.push(if_then(
            pixels.mul(*threshold).less_than_equal(error.clone()),
            vec![level.assign(uint(lod as u32))],
        ));
    }
    let info = to_var(None, buffers.geometry.levels.element(level));
    let chunks = info.y().add(uint(63)).div(uint(64));
    enqueue.push(info.clone());
    enqueue.push(loop_options(
        "chunk",
        Type::U32,
        uint(0),
        chunks,
        "<",
        |chunk| {
            let bound = to_var(
                None,
                buffers.geometry.bounds.element(info.z().add(chunk.clone())),
            );
            let center = to_var(
                None,
                world.mul(vec4_join(vec![bound.xyz(), float(1.)])).xyz(),
            );
            let (pass, test) = visible("chunkPlane", center.clone(), bound.w());
            let mut per_chunk = vec![bound.clone(), center, pass.clone(), test];
            if let Some(test) = history {
                // Read before this invocation overwrites its own world transform.
                let prev = buffers
                    .world
                    .element(i.clone())
                    .mul(vec4_join(vec![bound.xyz(), float(1.)]))
                    .xyz();
                let hidden = test(to_var(None, prev), bound.w(), fov.clone());
                per_chunk.push(if_then(pass.clone(), vec![pass.assign(hidden.not())]));
            }
            let next = to_var(
                None,
                atomic_add(buffers.work_count.to_atomic().element(uint(0)), uint(1)),
            );
            let item = join(
                Type::UVec4,
                vec![i.clone(), info.x(), info.y(), chunk.clone()],
            );
            let push = if_then(
                next.less_than(uint(MAX_WORK)),
                vec![buffers.work.element(next.clone()).assign(item)],
            );
            per_chunk.push(if_then(pass, vec![next, push]));
            per_chunk
        },
    ));
    enqueue.extend([
        buffers.world.element(i.clone()).assign(world.clone()),
        buffers.mvp.element(i).assign(vp.mul(world)),
    ]);
    checks.push(if_then(instance_visible, enqueue));
    let flow = ComputeFlow::new(checks, COUNT);
    (
        View {
            planes,
            matrix,
            position,
            cot,
            size,
        },
        flow,
        vp,
    )
}
