//! webgpu_vxgi.html. A lit Cornell room with a moving point emitter,
//! voxelized surfaces, a diffuse bounce and temporal cone tracing.
use std::cell::{RefCell, RefMut};
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::{box_geometry, cylinder_geometry, plane_geometry};
use three_rs::{
    AmbientLight, Background, Color, Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera,
    PointLight, Renderer, Scene,
};
#[path = "shared/vxgi.rs"]
pub mod vxgi;
use vxgi::Pipeline;
/// Inspect the lighting components without rebuilding scene resources.
pub fn key(app: &mut App, key: &str) {
    use vxgi::Output;
    app.pipeline.output = match key {
        "1" => Output::Combined,
        "2" => Output::Direct,
        "3" => Output::Indirect,
        "4" => Output::Occlusion,
        "5" => {
            let mut settings = app.pipeline.gi.settings();
            settings.directional_radiance = !settings.directional_radiance;
            app.pipeline.gi.set_settings(settings);
            return;
        }
        _ => return,
    };
}

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene: Rc<RefCell<Scene>>,
    pub controls: OrbitControls,
    pub emitter: ObjectRef,
    pub light: ObjectRef,
    pub pipeline: Pipeline,
}

pub fn init() -> App {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.start_animation_clock();
    let camera = Rc::new(RefCell::new(PerspectiveCamera::new(
        40.,
        INNER_WIDTH / INNER_HEIGHT,
        0.1,
        100.,
    )));
    camera.borrow().node.borrow_mut().position.set(0., 10., 30.);
    let mut controls = OrbitControls::new(&mut camera.borrow_mut());
    controls.target.set(0., 7., 0.);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_pan = true;
    controls.min_distance = 1.;
    controls.max_distance = 100.;
    let _ = controls.update(&mut camera.borrow_mut(), None);
    let mut room = Scene::new();
    room.background = Some(Background::Color(Color::from_hex(0xaaaaaa)));
    let plane = Rc::new(plane_geometry(1., 1., 1, 1));
    let physical = |hex| MeshBasicNodeMaterial::physical(Color::from_hex(hex), 1., 0.);
    let h = FRAC_PI_2;
    for (color, [w, d], [x, y, z], [rx, ry, rz]) in [
        (0xff0000, [20., 15.], [-10., 7.5, 0.], [0., h, 0.]),
        (0x00ff00, [20., 15.], [9.999, 7.5, 0.], [0., -h, 0.]),
        (0xffffff, [20., 20.], [0., 0., 0.], [-h, 0., 0.]),
        (0xffffff, [15., 20.], [0., 7.5, -10.], [0., 0., -h]),
        (0xffffff, [20., 20.], [0., 14.999, 0.], [h, 0., 0.]),
    ] {
        let wall = Mesh::new(plane.clone(), physical(color));
        let mut o = wall.borrow_mut();
        o.scale.set(w, d, 1.);
        o.set_rotation(rx, ry, rz);
        o.position.set(x, y, z);
        o.receive_shadow = true;
        drop(o);
        room.add(&wall);
    }
    for (w, height, x, z, angle) in [(5., 7., -3., -2., 0.25 * PI), (4., 4., 4., 4., -0.1 * PI)] {
        let cube = Mesh::new(
            Rc::new(box_geometry(w, height, w, 1, 1, 1)),
            physical(0xffffff),
        );
        let mut o = cube.borrow_mut();
        o.set_rotation(0., angle, 0.);
        o.position.set(x, height * 0.5, z);
        o.cast_shadow = true;
        o.receive_shadow = true;
        drop(o);
        room.add(&cube);
    }
    let emitter = Mesh::new(
        Rc::new(cylinder_geometry(2.5, 2.5, 1., 64)),
        MeshBasicNodeMaterial::new(),
    );
    emitter.borrow_mut().position.y = 15.;
    room.add(&emitter);
    let light = PointLight::new(Color::from_hex(0xffffff), 100., 100.);
    {
        let mut o = light.borrow_mut();
        o.cast_shadow = true;
        o.position.set(0., 13., 0.);
        o.light_mut()
            .unwrap()
            .shadow
            .as_mut()
            .unwrap()
            .map_size
            .set(1024., 1024.);
    }
    room.add(&light);
    room.add(&AmbientLight::new(Color::from_hex(0x0c0c0c), 1.));
    let model = room.node.clone();
    let scene = Rc::new(RefCell::new(room));
    let pipeline = Pipeline::new(scene.clone(), camera.clone(), model, light.clone(), 64);
    App {
        renderer,
        camera,
        controls,
        scene,
        emitter,
        light,
        pipeline,
    }
}

pub fn animate(app: &mut App) {
    let _ = app.controls.update(&mut app.camera.borrow_mut(), None);
    app.pipeline.render(&mut app.renderer);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}
pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}
pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, data) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_vxgi.png".into());
    three_rs::testing::write_png(&path, width, height, &data);
}
