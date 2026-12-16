//! Port of `three.js/examples/webgpu_materials_displacementmap.html`.
//! A displaced OBJ mesh under three point lights and a filtered cube map.
//! The inspector stays at its defaults. Orthographic OrbitControls aren't
//! available here, so the camera keeps the page's initial pose.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::ObjLoader;
use three_rs::materials::Side;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::{
    AmbientLight, Color, CubeTextureLoader, Mesh, MeshStandardNodeMaterial, ObjectRef,
    OrthographicCamera, PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene,
    TextureLoader, Vector3,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;
const HEIGHT: f64 = 500.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: OrthographicCamera,
    pub mesh: ObjectRef,
    pub environment: PmremEnvironment,
    point_light: ObjectRef,
    camera_light: ObjectRef,
    /// The moving light's angle at the start of the next frame, in radians.
    pub angle: f64,
}

fn point(color: u32, intensity: f64) -> ObjectRef {
    // The page sets both distance and decay to zero.
    let light = PointLight::new(Color::from_hex(color), intensity, 0.0);
    light.borrow_mut().light_mut().unwrap().decay = 0.0;
    light
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);

    let scene = Scene::new();
    let half_width = HEIGHT * INNER_WIDTH / INNER_HEIGHT;
    let mut camera = OrthographicCamera::new(-half_width, half_width, HEIGHT, -HEIGHT, 1., 10000.);
    camera.object.position.z = 1500.;
    camera.look_at(&Vector3::ZERO);

    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 0.2));
    let point_light = point(0xff0000, 1.5);
    point_light.borrow_mut().position.z = 2500.;
    scene.add(&point_light);
    let camera_light = point(0xff6666, 3.0);
    scene.add(&camera_light);
    let blue = point(0x0000ff, 1.5);
    blue.borrow_mut().position.set(-1000., 0., 1000.);
    scene.add(&blue);

    let examples = three_rs::testing::three_js_dir().join("examples");
    let cube = CubeTextureLoader::new()
        .set_path(examples.join("textures/cube/SwedishRoyalCastle"))
        .load(["px.jpg", "nx.jpg", "py.jpg", "ny.jpg", "pz.jpg", "nz.jpg"])
        .unwrap();
    let mut environment = PmremEnvironment::new(&cube);
    environment.update(&mut renderer).unwrap();

    let ninja = examples.join("models/obj/ninja");
    let loader = TextureLoader::new();
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xc1c1c1), 0.4, 1.0);
    material.normal_map = Some(loader.load(ninja.join("normal.png")).unwrap());
    material.normal_scale.set(1., -1.);
    material.ao_map = Some(loader.load(ninja.join("ao.jpg")).unwrap());
    material.displacement_map = Some(loader.load(ninja.join("displacement.jpg")).unwrap());
    material.displacement_scale = 2.436143;
    material.displacement_bias = -0.428408;
    material.pmrem_env = Some(environment.handle());
    material.side = Side::Double;

    let mut geometry = {
        let group = ObjLoader::new()
            .load(ninja.join("ninjaHead_Low.obj"))
            .unwrap()
            .group;
        let group = group.borrow();
        let head = group.children[0].borrow();
        head.geometry().unwrap().clone()
    };
    Rc::make_mut(&mut geometry).center();
    let mesh = Mesh::new(geometry, material);
    mesh.borrow_mut().scale.multiply_scalar(25.);
    scene.add(&mesh);
    App {
        renderer,
        scene,
        camera,
        mesh,
        environment,
        point_light,
        camera_light,
        angle: 0.,
    }
}

pub fn animate(app: &mut App) {
    // The orthographic camera is stored by value. Its child light's local
    // position is the origin, so its world position follows the camera.
    app.camera_light.borrow_mut().position = app.camera.object.position;
    app.point_light
        .borrow_mut()
        .position
        .set(2500. * app.angle.cos(), 0., 2500. * app.angle.sin());
    app.angle += 0.01;
    app.environment.update(&mut app.renderer).unwrap();
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.left = -HEIGHT * width / height;
    app.camera.right = HEIGHT * width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_displacementmap.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
