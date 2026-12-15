//! Port of `three.js/examples/webgpu_morphtargets_face.html`.
//!
//! The Face Cap model uses meshopt-compressed geometry, a KTX2 base colour
//! map and 52 relative blend shapes. The page plays only its first clip.
//! Inspector controls are omitted. The mixer still updates the actual mesh
//! on every frame, including the initial pose at time zero.

use std::f64::consts::{FRAC_PI_2, PI};

use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::{GltfLoader, Ktx2Loader};
use three_rs::materials::ToneMapping;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::{
    Color, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, RoomEnvironment, Scene,
    Timer,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub timer: Timer,
    pub mixer: AnimationMixer,
    pub head: ObjectRef,
    pub environment: PmremEnvironment,
}

pub fn init() -> App {
    let timer = Timer::new();
    let mut camera = PerspectiveCamera::new(45.0, INNER_WIDTH / INNER_HEIGHT, 1.0, 20.0);
    camera.node.borrow_mut().position.set(-1.8, 0.8, 3.0);

    let mut scene = Scene::new();
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;

    let mut room = RoomEnvironment::new();
    let environment = PmremEnvironment::from_scene(&mut renderer, &mut room, 0.04).unwrap();
    scene.set_background(Color::from_hex(0x666666));
    scene.environment = Some(environment.handle());

    let ktx2 = Ktx2Loader::new().detect_support(&renderer);
    let gltf = GltfLoader::load_with_ktx2(
        three_rs::testing::three_js_dir().join("examples/models/gltf/facecap.glb"),
        &ktx2,
    )
    .expect("three-rs: facecap.glb loads");
    let mesh = gltf.scene.children()[0].clone();
    scene.add(&mesh);
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver_for(&mesh)));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    let head = mesh
        .get_object_by_name("mesh_2")
        .expect("three-rs: Face Cap head");

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.min_distance = 2.5;
    controls.max_distance = 5.0;
    controls.min_azimuth_angle = -FRAC_PI_2;
    controls.max_azimuth_angle = FRAC_PI_2;
    controls.max_polar_angle = PI / 1.8;
    controls.target.set(0.0, 0.15, -0.2);

    App {
        renderer,
        scene,
        camera,
        controls,
        timer,
        mixer,
        head,
        environment,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.mixer.update(app.timer.get_delta());
    app.renderer.render(&app.scene, &mut app.camera);
    app.controls.update(&mut app.camera, None);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_morphtargets_face.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
