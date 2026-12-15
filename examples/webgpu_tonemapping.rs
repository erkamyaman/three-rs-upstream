//! Port of three.js examples/webgpu_tonemapping.html. The Venice mask uses
//! Draco geometry and WebP textures. A sunset environment lights the mask
//! alongside a low directional sun and supplies the blurred background.

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{GltfLoader, HdrLoader};
use three_rs::materials::ToneMapping;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::{
    Background, Color, DirectionalLight, PerspectiveCamera, Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

/// Choices in the page's inspector. Hosts can set renderer.tone_mapping,
/// renderer.tone_mapping_exposure, scene.background_blurriness and
/// scene.background_intensity between draws.
pub const TONE_MAPPING_OPTIONS: [(&str, ToneMapping); 7] = [
    ("None", ToneMapping::None),
    ("Linear", ToneMapping::Linear),
    ("Reinhard", ToneMapping::Reinhard),
    ("Cineon", ToneMapping::Cineon),
    ("ACESFilmic", ToneMapping::AcesFilmic),
    ("AgX", ToneMapping::AgX),
    ("Neutral", ToneMapping::Neutral),
];

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub environment: PmremEnvironment,
}

pub fn init() -> App {
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 1.;

    let mut scene = Scene::new();
    scene.background_blurriness = 0.3;
    scene.background_intensity = 1.;
    let sun = DirectionalLight::new(Color::from_hex(0xfff3ee), 3.);
    sun.borrow_mut().position.set(1., 0.05, 0.7);
    scene.add(&sun);

    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.01, 10.);
    camera.node.borrow_mut().position.set(-0.02, 0.03, 0.05);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_pan = false;
    controls.enable_damping = true;
    controls.min_distance = 0.03;
    controls.max_distance = 0.2;
    controls.target.set(0., 0.03, 0.);
    controls.update(&mut camera, None);

    let examples = three_rs::testing::three_js_dir().join("examples");
    let hdr = HdrLoader::new()
        .load(examples.join("textures/equirectangular/venice_sunset_1k.hdr"))
        .expect("venice_sunset_1k.hdr");
    let gltf =
        GltfLoader::load(examples.join("models/gltf/venice_mask.glb")).expect("venice_mask.glb");
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    scene.background = Some(Background::Pmrem(environment.handle()));
    scene.environment = Some(environment.handle());
    scene.add(&gltf.scene);

    App {
        renderer,
        scene,
        camera,
        controls,
        environment,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.environment.update(&mut app.renderer).unwrap();
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_tonemapping.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
