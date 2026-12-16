//! Port of three.js/examples/webgpu_lights_ies_spotlight.html. Four animated
//! light targets sample distinct measured photometric profiles.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_8};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::helpers::SpotLightHelper;
use three_rs::loaders::IesLoader;
use three_rs::materials::phong::SpotProjection;
use three_rs::{
    box_geometry, plane_geometry, Color, Mesh, MeshPhongNodeMaterial, ObjectRef, PerspectiveCamera,
    Renderer, RendererParameters, Scene, SpotLight,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub lights: [ObjectRef; 4],
    pub helpers: [SpotLightHelper; 4],
}

pub fn init() -> App {
    let scene = Scene::new();
    let dir = three_rs::testing::three_js_dir().join("examples/ies");
    let loader = IesLoader::new();
    let lights = [
        (0xff0000, 6.5, 6.5, "007cfb11e343e2f42e3b476be4ab684e.ies"),
        (0x00ff00, -6.5, 6.5, "06b4cfdc8805709e767b5e2e904be8ad.ies"),
        (0x0000ff, -6.5, -6.5, "02a7562c650498ebb301153dbbf59207.ies"),
        (0xffffff, 6.5, -6.5, "1a936937a49c63374e6d4fbed9252b29.ies"),
    ]
    .map(|(color, x, z, file)| {
        let light = SpotLight::new(Color::from_hex(color), 500.);
        {
            let mut object = light.borrow_mut();
            object.position.set(x, 3., z);
            object.cast_shadow = true;
            let spot = object.light_mut().unwrap();
            spot.angle = FRAC_PI_8;
            spot.penumbra = 0.7;
            spot.distance = 20.;
            spot.projection = Some(SpotProjection::Ies(loader.load(dir.join(file)).unwrap()));
        }
        light
    });
    let helpers = std::array::from_fn(|i| {
        let light = &lights[i];
        let helper = SpotLightHelper::new(light, None);
        helper.node.borrow_mut().visible = false;
        scene.add(light);
        scene.add(light.borrow().light().unwrap().target.as_ref().unwrap());
        scene.add(&helper.node);
        helper
    });
    let material = MeshPhongNodeMaterial::phong(Color::from_hex(0x999999));
    let floor = Mesh::new(Rc::new(plane_geometry(200., 200., 1, 1)), material.clone());
    floor.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);
    let cube = Mesh::new(Rc::new(box_geometry(2., 2., 2., 1, 1, 1)), material);
    cube.borrow_mut().position.y = 1.;
    cube.borrow_mut().cast_shadow = true;
    scene.add(&cube);

    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    let mut camera = PerspectiveCamera::new(35., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(16., 4., 1.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 2.;
    controls.max_distance = 50.;
    controls.enable_pan = false;
    App {
        renderer,
        scene,
        camera,
        controls,
        lights,
        helpers,
    }
}

pub fn set_helper_visible(app: &mut App, visible: bool) {
    for helper in &app.helpers {
        helper.node.borrow_mut().visible = visible;
    }
}

pub fn animate(app: &mut App) {
    let time = three_rs::utils::now_ms() / 1000.;
    for (i, (light, helper)) in app.lights.iter().zip(&mut app.helpers).enumerate() {
        let t = (((time + i as f64) * FRAC_PI_2).sin() + 1.) / 2.;
        {
            let source = light.borrow();
            let mut target = source
                .light()
                .unwrap()
                .target
                .as_ref()
                .unwrap()
                .borrow_mut();
            target.position.x = source.position.x * (1. - t);
            target.position.z = source.position.z * (1. - t);
        }
        helper.update();
    }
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
        .unwrap_or_else(|| "target/webgpu_lights_ies_spotlight.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
