//! Port of three.js/examples/webgpu_lights_rectarealight.html. Three colored
//! panels rotate independently above a floor with alternating roughness.

mod rect_area {
    include!("shared/rect_area.rs");
}

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::tsl::{checker, uv};
use three_rs::{
    box_geometry, torus_knot_geometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef,
    PerspectiveCamera, RectAreaLight, Renderer, RendererParameters, Scene, Timer,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub lights: [ObjectRef; 3],
    timer: Timer,
}

pub fn init() -> App {
    let timer = Timer::new();
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(0., 5., -15.);
    let scene = Scene::new();

    let tables = rect_area::textures(&renderer);
    let lights = [(-5., 0xff0000), (0., 0x00ff00), (5., 0x0000ff)].map(|(x, hex)| {
        let color = Color::from_hex(hex);
        let light = RectAreaLight::new(color, 5., 4., 10., &tables);
        light.borrow_mut().position.set(x, 6., 5.);
        scene.add(&light);
        rect_area::add_helper(&light, color, 4., 10.);
        light
    });

    let mut floor = MeshStandardNodeMaterial::standard(Color::from_hex(0x444444), 1., 0.);
    floor.roughness_node = Some(checker(uv().mul(400.)));
    scene.add(&Mesh::new(
        Rc::new(box_geometry(2000., 0.1, 2000., 1, 1, 1)),
        floor,
    ));
    let knot = Mesh::new(
        Rc::new(torus_knot_geometry(1.5, 0.5, 200, 16, 2., 3.)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0., 0.),
    );
    knot.borrow_mut().position.set(0., 5.5, 0.);
    scene.add(&knot);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target = knot.borrow().position;
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        lights,
        timer,
    }
}

pub fn animate(app: &mut App) {
    let dt = app.timer.update().get_delta();
    for (light, speed) in app.lights.iter().zip([-1., 0.5, 1.]) {
        let mut object = light.borrow_mut();
        let r = object.rotation;
        object.set_rotation(r.x, r.y + speed * dt, r.z);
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
        .unwrap_or_else(|| "target/webgpu_lights_rectarealight.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
