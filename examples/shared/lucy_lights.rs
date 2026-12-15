// Scene shared by the two Lucy projection examples.

use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::helpers::{CameraHelper, SpotLightHelper};
use three_rs::loaders::PlyLoader;
use three_rs::materials::phong::SpotProjection;
use three_rs::{
    plane_geometry, Color, HemisphereLight, Mesh, MeshBasicNodeMaterial, ObjectRef,
    PerspectiveCamera, Renderer, RendererParameters, Scene, ShadowCamera, SpotLight, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub light: ObjectRef,
    pub helper: SpotLightHelper,
    pub lucy: ObjectRef,
}

pub(super) fn setup(projection: SpotProjection) -> App {
    let projector = matches!(projection, SpotProjection::Projector(_));
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = if projector {
        ToneMapping::AcesFilmic
    } else {
        ToneMapping::Neutral
    };
    renderer.tone_mapping_exposure = 1.;
    renderer.shadow_map_enabled = true;

    let scene = Scene::new();
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(7., 4., 1.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 2.;
    controls.max_distance = 10.;
    controls.max_polar_angle = std::f64::consts::FRAC_PI_2;
    controls.target.set(0., 1., 0.);
    controls.update(&mut camera, None);

    scene.add(&HemisphereLight::new(
        Color::from_hex(0xffffff),
        Color::from_hex(0x8d8d8d),
        if projector { 0.15 } else { 0.25 },
    ));
    let light = SpotLight::new(Color::from_hex(0xffffff), 100.);
    {
        let mut object = light.borrow_mut();
        if !projector {
            object.name = "spotLight".into();
        }
        object.position.set(2.5, 5., 2.5);
        object.cast_shadow = true;
        let spot = object.light_mut().unwrap();
        spot.projection = Some(projection);
        spot.angle = std::f64::consts::FRAC_PI_6;
        spot.penumbra = 1.;
        spot.decay = 2.;
        spot.distance = 0.;
        let shadow = spot.shadow.as_mut().unwrap();
        shadow.map_size.set(1024., 1024.);
        shadow.camera.set_near(if projector { 1. } else { 2. });
        shadow.camera.set_far(10.);
        shadow.focus = 1.;
        shadow.intensity = 1.;
    }
    scene.add(&light);
    let helper = SpotLightHelper::new(&light, None);
    helper.node.borrow_mut().visible = projector;
    scene.add(&helper.node);
    if !projector {
        let object = light.borrow();
        let shadow = object.light().unwrap().shadow.as_ref().unwrap();
        if let ShadowCamera::Perspective(camera) = &shadow.camera {
            let camera_helper = CameraHelper::new(camera);
            camera_helper.node.borrow_mut().visible = false;
            scene.add(&camera_helper.node);
        }
    }

    let size = if projector { 200. } else { 10. };
    let floor = Mesh::new(
        Rc::new(plane_geometry(size, size, 1, 1)),
        MeshBasicNodeMaterial::lambert(Color::from_hex(0xbcbcbc)),
    );
    {
        let mut object = floor.borrow_mut();
        object.position.y = -1.;
        object.set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
        object.receive_shadow = true;
    }
    scene.add(&floor);

    let path = three_rs::testing::three_js_dir().join("examples/models/ply/binary/Lucy100k.ply");
    let mut geometry = PlyLoader::new().load(path).unwrap();
    // The light pages scale the vertices before deriving normals.
    geometry.scale(0.0024, 0.0024, 0.0024);
    geometry.compute_vertex_normals();
    let lucy = Mesh::new(
        Rc::new(geometry),
        MeshBasicNodeMaterial::lambert(Color::from_hex(0xffffff)),
    );
    {
        let mut object = lucy.borrow_mut();
        object.set_rotation(0., -std::f64::consts::FRAC_PI_2, 0.);
        object.position.y = 0.8;
        object.cast_shadow = true;
        object.receive_shadow = true;
    }
    scene.add(&lucy);

    App {
        renderer,
        scene,
        camera,
        controls,
        light,
        helper,
        lucy,
    }
}

pub fn animate(app: &mut App) {
    let phase = three_rs::utils::now_ms() / 3000.;
    app.light
        .borrow_mut()
        .position
        .set(phase.cos() * 2.5, 5., phase.sin() * 2.5);
    app.helper.update();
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

pub(super) fn run(init: fn() -> App, name: &str) {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| format!("target/{name}.png"));
    three_rs::testing::write_png(&path, width, height, &pixels);
}
