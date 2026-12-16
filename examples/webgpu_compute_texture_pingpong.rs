//! Port of three.js examples/webgpu_compute_texture_pingpong.html.
//! Keep the two storage bindings distinct. Each dispatch reads the previous
//! result and writes the texture displayed by this frame.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    float, instance_index, int, ivec2, join, storage_texture, texture_store, to_const, uint,
    uniform_settable, vec2, vec2_join, vec4_join,
};
use three_rs::nodes::{ComputeFlow, NodeRef, StorageAccess, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::{
    plane_geometry, Mesh, MeshBasicNodeMaterial, ObjectRef, OrthographicCamera, PerspectiveCamera,
    Renderer, RendererParameters, Scene, Texture, TextureType,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;
pub const SIZE: u32 = 512;

pub fn init_noise(ping: &Texture, seed: &NodeRef) -> ComputeFlow {
    let x = to_const(None, instance_index().modulo(uint(SIZE)));
    let y = to_const(None, instance_index().div(uint(SIZE)));
    let uv = to_const(
        None,
        vec2_join(vec![
            x.to(Type::F32).div(SIZE as f64),
            y.to(Type::F32).div(SIZE as f64),
        ]),
    );
    let rand2 = |scale: f64| {
        uv.add(seed.mul(scale))
            .dot(vec2(12.9898, 4.1414))
            .sin()
            .mul(43758.5453)
            .fract()
    };
    let a = rand2(100.);
    let b = rand2(200.);
    let c = rand2(300.);
    let color = vec4_join(vec![a.sub(&c), b.sub(c), b.sub(a), float(1.)]);
    let store = texture_store(&storage_texture(ping), join(Type::UVec2, vec![x, y]), color);
    ComputeFlow::new(vec![store], (SIZE * SIZE) as usize)
}

pub fn blur(source: &Texture, destination: &Texture) -> ComputeFlow {
    let read = storage_texture(source).set_access(StorageAccess::ReadOnly);
    let pos = to_const(
        None,
        ivec2(
            instance_index().modulo(uint(SIZE)).to(Type::I32),
            instance_index().div(uint(SIZE)).to(Type::I32),
        ),
    );
    let sample = |x, y| read.load(pos.add(ivec2(int(x), int(y))));
    let mean = sample(-1, 1)
        .add(sample(-1, -1))
        .add(sample(0, 0))
        .add(sample(1, -1))
        .add(sample(1, 1))
        .div(5.);
    let color = vec4_join(vec![mean.rgb().mul(1.05), float(1.)]);
    let store = texture_store(&storage_texture(destination), pos, color);
    ComputeFlow::new(vec![store], (SIZE * SIZE) as usize)
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: OrthographicCamera,
    pub plane: ObjectRef,
    pub ping: Texture,
    pub pong: Texture,
    init: ComputeFlow,
    to_ping: ComputeFlow,
    to_pong: ComputeFlow,
    seed: SettableValue,
    random: DeterministicRandom,
    phase: bool,
    last_update: i64,
}

pub fn init() -> App {
    let aspect = INNER_WIDTH / INNER_HEIGHT;
    let mut camera = OrthographicCamera::new(-aspect, aspect, 1.0, -1.0, 0.0, 2.0);
    camera.object.position.z = 1.;
    camera.update_matrix_world();
    let scene = Scene::new();
    let ping = Texture::storage(SIZE, SIZE);
    let pong = Texture::storage(SIZE, SIZE);
    ping.set_texture_type(TextureType::HalfFloat);
    pong.set_texture_type(TextureType::HalfFloat);
    let (seed_node, seed) = uniform_settable(Type::Vec2, vec![0., 0.]);
    let init = init_noise(&ping, &seed_node);
    let to_pong = blur(&ping, &pong);
    let to_ping = blur(&pong, &ping);
    let material = MeshBasicNodeMaterial {
        map: Some(pong.clone()),
        ..Default::default()
    };
    let plane = Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material);
    scene.add(&plane);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        scene,
        camera,
        plane,
        ping,
        pong,
        init,
        to_ping,
        to_pong,
        seed,
        random: DeterministicRandom::new(),
        phase: true,
        last_update: -1,
    }
}

pub fn animate(app: &mut App) {
    let seconds = (three_rs::utils::now_ms() / 1000.).floor() as i64;
    // Only reseed when the next pass reads ping. A second boundary on the
    // other phase must wait one frame, or the blur would overwrite the seed.
    if app.phase && seconds != app.last_update {
        app.seed.set(vec![app.random.next(), app.random.next()]);
        app.renderer.compute(&app.init).unwrap();
        app.last_update = seconds;
    }
    let (step, output) = if app.phase {
        (&app.to_pong, &app.pong)
    } else {
        (&app.to_ping, &app.ping)
    };
    app.renderer.compute(step).unwrap();
    app.plane
        .borrow_mut()
        .mesh_mut()
        .unwrap()
        .material
        .as_mut()
        .unwrap()
        .map = Some(output.clone());
    app.phase = !app.phase;
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.renderer.set_size(width, height);

    let aspect = width / height;
    let frustum_height = app.camera.top - app.camera.bottom;
    app.camera.left = -frustum_height * aspect / 2.0;
    app.camera.right = frustum_height * aspect / 2.0;
    app.camera.update_projection_matrix();
}

/// The example's controls, for a host that has a pointer. `None` here:
/// the page creates none.
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

/// The controls and the camera at once, for a host delivering pointer events.
/// `None` here: the page creates no controls.
pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_compute_texture_pingpong.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
