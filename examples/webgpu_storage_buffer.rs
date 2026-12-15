//! Port of three.js/examples/webgpu_storage_buffer.html. Every second a
//! compute pass reverses four storage arrays. Each horizontal band reads
//! the first component of one array at an index determined by the pixel.
//!
//! Both halves use WebGPU, as in webgpu_texturegrad. The right half models
//! WebGL's PBO reads with a separate GPU snapshot of the previous values.
//! It does not run a WebGL driver or display the page's browser timestamps.

use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::tsl::{
    block, float, if_then, instance_index, storage_barrier, storage_f32, to_var, uint, uv, vec3,
    vec3_join, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::utils::now_ms;
use three_rs::{
    plane_geometry, Color, Mesh, MeshBasicNodeMaterial, OrthographicCamera, PerspectiveCamera,
    Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const SIZE: usize = 32;
const BAR_COUNT: f64 = 32.;

pub struct Canvas {
    pub scene: Scene,
    pub camera: OrthographicCamera,
    pub buffers: [StorageArray; 4],
    snapshot: Option<ComputeFlow>,
    invert: ComputeFlow,
}

pub struct App {
    pub renderer: Renderer,
    pub canvases: [Canvas; 2],
    width: f64,
    height: f64,
    next_step_ms: Option<f64>,
}

fn buffers() -> [StorageArray; 4] {
    [Type::F32, Type::Vec2, Type::Vec3, Type::Vec4]
        .map(|ty| storage_f32(&vec![0.; SIZE * ty.components()], ty))
}

fn invert_in_place(arrays: &[StorageArray; 4]) -> ComputeFlow {
    let mut statements = Vec::new();
    for array in arrays {
        let mirror = uint(SIZE as u32 - 1).sub(instance_index());
        let value = to_var(None, array.element(mirror));
        statements.push(value.clone());
        // All lanes must finish reading storage before any overwrite it.
        // The page uses workgroupBarrier, which only orders workgroup memory.
        statements.push(storage_barrier());
        statements.push(array.element(instance_index()).assign(value));
    }
    let mut flow = ComputeFlow::new(statements, SIZE);
    // Three suppresses the early return in a kernel with barriers. Dispatch
    // exactly one lane per element so no extra lanes address the last slot.
    flow.workgroup_size = [SIZE as u32, 1, 1];
    flow
}

fn invert_from_snapshot(arrays: &[StorageArray; 4]) -> (ComputeFlow, ComputeFlow) {
    let previous = buffers();
    let mut copy = Vec::new();
    let mut invert = Vec::new();
    for (array, snapshot) in arrays.iter().zip(&previous) {
        let slot = array.element(instance_index());
        copy.push(snapshot.element(instance_index()).assign(slot.clone()));
        let mirror = uint(SIZE as u32 - 1).sub(instance_index());
        invert.push(slot.assign(snapshot.element(mirror)));
    }
    (ComputeFlow::new(copy, SIZE), ComputeFlow::new(invert, SIZE))
}

fn color_node(arrays: &[StorageArray; 4]) -> NodeRef {
    let index = to_var(None, uv().x().mul(SIZE as f64).floor().to_uint());
    let color = to_var(None, vec3(0., 0., 0.));
    let mut statements = vec![
        index.clone(),
        if_then(
            index.greater_than_equal(uint(SIZE as u32)),
            vec![index.assign(uint(SIZE as u32 - 1))],
        ),
        color.clone(),
    ];
    for (band, array) in arrays.iter().enumerate() {
        let sample = to_var(None, array.element(index.clone()));
        let value = sample
            .to_float()
            .div(SIZE as f64)
            .mul(BAR_COUNT)
            .floor()
            .div(BAR_COUNT);
        let rgb = match band {
            0 => vec3_join(vec![value, float(0.), float(0.)]),
            1 => vec3_join(vec![float(0.), value, float(0.)]),
            2 => vec3_join(vec![float(0.), float(0.), value]),
            _ => value.to(Type::Vec3),
        };
        statements.push(if_then(
            uv().y().greater_than(band as f64 * 0.25),
            vec![sample, color.assign(rgb)],
        ));
    }
    block(statements, color)
}

fn init_canvas(renderer: &mut Renderer, external: bool) -> Canvas {
    let aspect = (INNER_WIDTH / 2.) / INNER_HEIGHT;
    let mut camera = OrthographicCamera::new(-aspect, aspect, 1., -1., 0., 2.);
    camera.object.position.z = 1.;
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(if external { 0x212121 } else { 0x313131 }));

    let buffers = buffers();
    let init = ComputeFlow::new(
        buffers
            .iter()
            .map(|a| a.element(instance_index()).assign(instance_index()))
            .collect(),
        SIZE,
    );
    renderer.compute(&init).unwrap();
    let (snapshot, invert) = if external {
        let (copy, invert) = invert_from_snapshot(&buffers);
        (Some(copy), invert)
    } else {
        (None, invert_in_place(&buffers))
    };

    let mut material = MeshBasicNodeMaterial::new();
    material.color = Color::from_hex(0x00ff00);
    material.color_node = Some(color_node(&buffers));
    scene.add(&Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material));
    Canvas {
        scene,
        camera,
        buffers,
        snapshot,
        invert,
    }
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let canvases = [
        init_canvas(&mut renderer, false),
        init_canvas(&mut renderer, true),
    ];
    renderer.info_mut().auto_reset = false;
    App {
        renderer,
        canvases,
        width: INNER_WIDTH,
        height: INNER_HEIGHT,
        next_step_ms: None,
    }
}

pub fn animate(app: &mut App) {
    app.renderer.info_mut().reset();
    // stepAnimation runs immediately, then setTimeout schedules each next
    // inversion one second later. Redrawing the same state must not flip it.
    if app.next_step_ms.is_none_or(|next| now_ms() >= next) {
        for canvas in &app.canvases {
            if let Some(snapshot) = &canvas.snapshot {
                app.renderer.compute(snapshot).unwrap();
            }
            app.renderer.compute(&canvas.invert).unwrap();
        }
        app.next_step_ms = Some(now_ms() + 1000.);
    }
    let half = app.width / 2.;
    app.renderer.set_scissor_test(true);
    for (i, canvas) in app.canvases.iter_mut().enumerate() {
        let left = i as f64 * half;
        app.renderer.set_viewport(left, 0., half, app.height);
        app.renderer.set_scissor(left, 0., half, app.height);
        app.renderer.render(&canvas.scene, &mut canvas.camera);
    }
    app.renderer.set_scissor_test(false);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.width = width;
    app.height = height;
    app.renderer.set_size(width, height);
    let aspect = (width / 2.) / height;
    for canvas in &mut app.canvases {
        let camera = &mut canvas.camera;
        let frustum_height = camera.top - camera.bottom;
        camera.left = -frustum_height * aspect / 2.;
        camera.right = frustum_height * aspect / 2.;
        camera.update_projection_matrix();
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
        .unwrap_or_else(|| "target/webgpu_storage_buffer.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
