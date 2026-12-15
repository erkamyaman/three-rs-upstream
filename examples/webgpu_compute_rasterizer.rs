//! Hybrid visibility-buffer rasterization, following webgpu_compute_rasterizer.
//! GPU culling makes a queue of visible 64-triangle chunks. A compute kernel
//! rasterizes small triangles. Large triangles go to a hardware indirect draw
//! over the software result, sharing depth. No CPU readback in the frame loop.
#[path = "webgpu_compute_rasterizer/display.rs"]
mod display;
#[path = "webgpu_compute_rasterizer/meshlets.rs"]
mod meshlets;
#[path = "webgpu_compute_rasterizer/scan.rs"]
mod scan;

use meshlets::{Geometry, ERRORS};
use std::cell::RefCell;
use std::rc::Rc;
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::core::IndirectStorageBufferAttribute;
use three_rs::math::{CoordinateSystem, Frustum, Matrix4};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    atomic_add, atomic_store, boolean, float, if_then, instance_index, instanced_array, join,
    loop_options, mat4_join, storage_f32, storage_struct, struct_type, time, to_var, uint,
    uniform_array_live, uniform_settable, vec4, vec4_join, StorageArray, StructMember,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::textures::Wrapping;
use three_rs::{
    Color, ColorSpace, PerspectiveCamera, Renderer, RendererParameters, Scene, Texture,
    TextureLoader, Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const GRID: usize = 400;
const COUNT: usize = GRID * GRID;
const MAX_WORK: u32 = 2_820_000;
const MAX_HARDWARE: u32 = 100_000;
const TRI_BITS: u32 = 14;
const INST_BITS: u32 = 32 - TRI_BITS;
const TRI_MASK: u32 = (1 << TRI_BITS) - 1;
const INST_MASK: u32 = (1 << INST_BITS) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Software,
    Hardware,
    Both,
}

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub mode: Mode,
    pub animation_speed: SettableValue,
    pub texture_mode: SettableValue,
    pub pixel_error: SettableValue,
    pub max_raster_size: SettableValue,
    pub buffers: Buffers,
    screen: Screen,
    timer: Timer,
    view: View,
    cull: ComputeFlow,
    pub dispatch: IndirectStorageBufferAttribute,
    dispatch_args: ComputeFlow,
    pub draw: IndirectStorageBufferAttribute,
    draw_args: ComputeFlow,
    settings: Settings,
}

struct Settings {
    texture: Texture,
    textured: NodeRef,
    max_size: NodeRef,
    size: NodeRef,
}

pub struct Buffers {
    geometry: Geometry,
    world: StorageArray,
    mvp: StorageArray,
    pub work_count: StorageArray,
    work: StorageArray,
    pub hardware: StorageArray,
}

struct Screen {
    resolve: Scene,
    hardware: Scene,
    clear: ComputeFlow,
    raster: ComputeFlow,
    pub triangles: StorageArray,
    pub instances: StorageArray,
}

struct View {
    planes: Rc<RefCell<Vec<f64>>>,
    matrix: SettableValue,
    position: SettableValue,
    cot: SettableValue,
    size: SettableValue,
}

fn cull(
    buffers: &Buffers,
    viewport: NodeRef,
    size: SettableValue,
    rate: NodeRef,
    error: NodeRef,
) -> (View, ComputeFlow) {
    let mut instances = Vec::with_capacity(COUNT * 4);
    for row in 0..GRID {
        for col in 0..GRID {
            instances.extend([
                (row as f32 - GRID as f32 / 2.) * 4.,
                -1.,
                (col as f32 - GRID as f32 / 2.) * 4.,
                1.,
            ]);
        }
    }
    let data = storage_f32(&instances, Type::Vec4).to_read_only();
    let planes = Rc::new(RefCell::new(vec![0.; 24]));
    let source = planes.clone();
    let frustum = uniform_array_live(6, move || source.borrow().clone());
    let (vp, matrix) = uniform_settable(Type::Mat4, vec![0.; 16]);
    let (camera, position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let (fov, cot) = uniform_settable(Type::F32, vec![1.]);

    let i = instance_index();
    let pos = data.element(i.clone()).xyz();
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
    let (instance_visible, check) = visible("plane", pos.clone(), float(2.));
    let pixels = to_var(
        None,
        fov.div(camera.sub(pos).length().max(0.01))
            .mul(viewport.y())
            .div(2.),
    );
    let level = to_var(None, uint(0));
    let mut enqueue = vec![world.clone(), pixels.clone(), level.clone()];
    // Ascending writes leave the coarsest qualifying level selected.
    for (lod, threshold) in ERRORS.iter().enumerate().skip(1) {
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
            vec![
                bound,
                center,
                pass.clone(),
                test,
                if_then(pass, vec![next, push]),
            ]
        },
    ));
    enqueue.extend([
        buffers.world.element(i.clone()).assign(world.clone()),
        buffers.mvp.element(i).assign(vp.mul(world)),
    ]);
    let flow = ComputeFlow::new(
        vec![
            instance_visible.clone(),
            check,
            if_then(instance_visible, enqueue),
        ],
        COUNT,
    );
    (
        View {
            planes,
            matrix,
            position,
            cot,
            size,
        },
        flow,
    )
}

fn arguments(
    name: &'static str,
    fields: &[(&'static str, NodeRef)],
) -> (IndirectStorageBufferAttribute, ComputeFlow) {
    let attr = IndirectStorageBufferAttribute::new(vec![0; fields.len()], fields.len());
    let layout = struct_type(
        name,
        fields
            .iter()
            .map(|(n, _)| StructMember::new(n, Type::U32))
            .collect(),
    );
    let args = storage_struct(&attr, layout);
    let body = fields
        .iter()
        .map(|(k, v)| args.get(k).assign(v.clone()))
        .collect();
    (attr, ComputeFlow::new(body, 1))
}

impl Screen {
    fn new(
        buffers: &Buffers,
        settings: &Settings,
        draw: &IndirectStorageBufferAttribute,
        width: usize,
        height: usize,
    ) -> Self {
        let count = width * height;
        let triangles = instanced_array(count, Type::U32);
        let instances = instanced_array(count, Type::U32);
        let mut clear = ComputeFlow::new(
            vec![
                atomic_store(triangles.to_atomic().element(instance_index()), uint(0)),
                atomic_store(instances.to_atomic().element(instance_index()), uint(0)),
                if_then(
                    instance_index().equal(uint(0)),
                    vec![
                        atomic_store(buffers.work_count.to_atomic().element(uint(0)), uint(0)),
                        atomic_store(buffers.hardware.to_atomic().element(uint(0)), uint(0)),
                    ],
                ),
            ],
            count,
        );
        clear.workgroup_size = [256, 1, 1];
        let raster = scan::kernel(buffers, settings, &triangles, &instances);
        let hardware = display::hardware(buffers, settings, draw);
        let resolve = display::resolve(buffers, settings, &triangles, &instances);
        Self {
            triangles,
            instances,
            clear,
            raster,
            hardware,
            resolve,
        }
    }
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 1_000_000.);
    // PerspectiveCamera starts with WebGL clip depth in JS. The first
    // cull and software raster happen before WebGPURenderer.render changes
    // its projection. Subsequent culls see the converted projection.
    camera.coordinate_system = CoordinateSystem::WebGl;
    camera.update_projection_matrix();
    camera.node.borrow_mut().position.set(0., 15., 50.);
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 30.;
    controls.look_speed = 0.2;
    controls.look_at(&camera.node, &Vector3::new(0., -1.5, 0.));
    let buffers = Buffers {
        geometry: Geometry::new(),
        world: instanced_array(COUNT, Type::Mat4),
        mvp: instanced_array(COUNT, Type::Mat4),
        work_count: instanced_array(1, Type::U32),
        work: instanced_array(MAX_WORK as usize, Type::UVec4),
        hardware: instanced_array(MAX_HARDWARE as usize + 1, Type::U32),
    };
    let texture = TextureLoader::new()
        .load(three_rs::testing::three_js_dir().join("examples/textures/uv_grid_directx.jpg"))
        .unwrap();
    texture.set_color_space(ColorSpace::Srgb);
    texture.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
    let (textured, texture_mode) = uniform_settable(Type::F32, vec![0.]);
    let (rate, animation_speed) = uniform_settable(Type::F32, vec![1.]);
    let (error, pixel_error) = uniform_settable(Type::F32, vec![4.]);
    let (max_size, max_raster_size) = uniform_settable(Type::F32, vec![16.]);
    let (viewport, size) = uniform_settable(Type::Vec2, vec![INNER_WIDTH, INNER_HEIGHT]);
    let (view, cull) = cull(&buffers, viewport.clone(), size, rate, error);
    let settings = Settings {
        texture,
        textured,
        max_size,
        size: viewport,
    };
    let count = buffers.work_count.element(uint(0)).min(uint(MAX_WORK));
    let (dispatch, dispatch_args) = arguments(
        "Dispatch",
        &[
            ("nx", count.min(uint(65535))),
            ("ny", count.add(uint(65534)).div(uint(65535))),
            ("nz", uint(1)),
        ],
    );
    let n = buffers.hardware.element(uint(0)).min(uint(MAX_HARDWARE));
    let (draw, draw_args) = arguments(
        "Draw",
        &[
            ("vertexCount", n.mul(uint(3))),
            ("instanceCount", uint(1)),
            ("firstVertex", uint(0)),
            ("firstInstance", uint(0)),
        ],
    );
    let screen = Screen::new(
        &buffers,
        &settings,
        &draw,
        INNER_WIDTH as usize,
        INNER_HEIGHT as usize,
    );
    App {
        renderer,
        camera,
        controls,
        mode: Mode::Both,
        animation_speed,
        texture_mode,
        pixel_error,
        max_raster_size,
        buffers,
        screen,
        timer: Timer::new(),
        view,
        cull,
        dispatch,
        dispatch_args,
        draw,
        draw_args,
        settings,
    }
}

pub fn visibility(app: &App) -> (&StorageArray, &StorageArray) {
    (&app.screen.triangles, &app.screen.instances)
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let camera = &mut app.camera;
    app.controls.update(&camera.node, app.timer.get_delta());
    camera.update_matrix_world();
    let mut vp = Matrix4::identity();
    vp.multiply_matrices(&camera.projection_matrix, &camera.matrix_world_inverse);
    let mut frustum = Frustum::default();
    frustum.set_from_projection_matrix(&vp, CoordinateSystem::WebGl, false);
    let mut data = app.view.planes.borrow_mut();
    for (dst, plane) in data.as_chunks_mut::<4>().0.iter_mut().zip(frustum.planes) {
        *dst = [
            plane.normal.x,
            plane.normal.y,
            plane.normal.z,
            plane.constant,
        ];
    }
    drop(data);
    app.view.matrix.set(vp.elements.to_vec());
    app.view
        .position
        .set(camera.node.borrow().position.to_array().to_vec());
    app.view.cot.set(vec![camera.projection_matrix.elements[5]]);
    let renderer = &mut app.renderer;
    let screen = &mut app.screen;
    renderer.compute(&screen.clear).unwrap();
    renderer.compute(&app.cull).unwrap();
    renderer.compute(&app.dispatch_args).unwrap();
    renderer
        .compute_indirect(&screen.raster, &app.dispatch)
        .unwrap();
    renderer.compute(&app.draw_args).unwrap();
    if camera.coordinate_system == CoordinateSystem::WebGl {
        camera.coordinate_system = CoordinateSystem::WebGpu;
        camera.update_projection_matrix();
    }
    if app.mode != Mode::Hardware {
        renderer.render(&screen.resolve, &mut *camera);
    }
    if app.mode != Mode::Software {
        if app.mode == Mode::Hardware {
            screen.hardware.set_background(Color::new(0.1, 0.1, 0.1));
        } else {
            screen.hardware.background = None;
        }
        renderer.auto_clear = app.mode == Mode::Hardware;
        renderer.render(&screen.hardware, camera);
        renderer.auto_clear = true;
    }
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let w = width.max(1.);
    let h = height.max(1.);
    app.camera.aspect = w / h;
    app.camera.update_projection_matrix();
    app.renderer.set_size(w, h);
    app.view.size.set(vec![w, h]);
    if w as usize * h as usize != app.screen.triangles.count() {
        app.screen = Screen::new(
            &app.buffers,
            &app.settings,
            &app.draw,
            w as usize,
            h as usize,
        );
    }
}
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_compute_rasterizer.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
