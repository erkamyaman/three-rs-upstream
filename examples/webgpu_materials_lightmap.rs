//! Port of three.js examples/webgpu_materials_lightmap.html. The original
//! Object JSON specifies the light map on uv1 and bump/specular on uv. Its
//! 2.5 intensity remains in effect until the user moves the inspector slider.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::ObjectRef;
use three_rs::loaders::ObjectLoader;
use three_rs::materials::Side;
use three_rs::nodes::tsl::{float, mix, position_local, vec4_join};
use three_rs::{
    sphere_geometry, Color, DirectionalLight, Mesh, MeshBasicNodeMaterial, PerspectiveCamera,
    Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub object: ObjectRef,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(40.0, INNER_WIDTH / INNER_HEIGHT, 1.0, 10000.0);
    camera.node.borrow_mut().position.set(700., 200., -500.);
    let scene = Scene::new();
    let top = Color::from_hex(0xd5deff);
    let light = DirectionalLight::new(top, 1.);
    light.borrow_mut().position.set(300., 250., -500.);
    scene.add(&light);

    let h = position_local().add(400.).normalize().y();
    let sky_color = mix(Color::from_hex(0xffffff), top, h.max(0.).pow(0.6));
    let sky = MeshBasicNodeMaterial {
        color_node: Some(vec4_join(vec![sky_color, float(1.)])),
        side: Side::Back,
        ..Default::default()
    };
    scene.add(&Mesh::new(Rc::new(sphere_geometry(4000., 32, 15)), sky));

    let path =
        three_rs::testing::three_js_dir().join("examples/models/json/lightmap/lightmap.json");
    let object = ObjectLoader::new().load(path).unwrap();
    scene.add(&object);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.max_polar_angle = 0.9 * std::f64::consts::FRAC_PI_2;
    controls.enable_zoom = false;
    App {
        renderer,
        scene,
        camera,
        controls,
        object,
    }
}

/// The inspector slider's onChange callback.
pub fn set_light_map_intensity(app: &mut App, value: f64) {
    for material in &mut app.object.borrow_mut().mesh_mut().unwrap().materials {
        material.light_map_intensity = value;
    }
}

pub fn animate(app: &mut App) {
    app.renderer.render(&app.scene, &mut app.camera);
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_lightmap.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
