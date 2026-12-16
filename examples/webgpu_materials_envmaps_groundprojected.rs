//! Port of `three.js/examples/webgpu_materials_envmaps_groundprojected.html`.
//! The sunrise HDR feeds two distinct stages. The car's materials sample a
//! filtered PMREM environment, while the grounded skybox samples a cube map
//! with a direction computed from the current camera and ground plane.

use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::grounded_skybox::get_ground_projected_normal;
use three_rs::geometries::icosahedron_geometry;
use three_rs::loaders::{GltfLoader, HdrLoader, TextureLoader};
use three_rs::materials::{Blending, Side, ToneMapping};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{cube_texture, float};
use three_rs::renderer::cube_render_target;
use three_rs::{
    plane_geometry, Background, Color, CubeTexture, Mesh, MeshBasicNodeMaterial,
    MeshPhysicalNodeMaterial, MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Renderer,
    RendererParameters, Scene, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub environment: PmremEnvironment,
    skybox: ObjectRef,
    cube: CubeTexture,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(-20., 7., 20.);
    camera.look_at(&Vector3::new(0., 4., 0.));
    let mut scene = Scene::new();

    let examples = three_rs::testing::three_js_dir().join("examples");
    let hdr = HdrLoader::new()
        .load(examples.join("textures/equirectangular/blouberg_sunrise_2_1k.hdr"))
        .expect("sunrise HDR");
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    scene.environment = Some(environment.handle());

    let models = examples.join("models/gltf");
    let gltf = GltfLoader::load(models.join("ferrari.glb")).expect("ferrari.glb");
    let car = gltf.scene.children()[0].clone();
    car.borrow_mut().scale.multiply_scalar(4.);
    car.borrow_mut().set_rotation(0., PI, 0.);
    let set_material = |name: &str, material| {
        let part = car.get_object_by_name(name).expect(name);
        part.borrow_mut().mesh_mut().expect("car mesh").material = Some(material);
    };
    let mut body = MeshPhysicalNodeMaterial::physical(Color::from_hex(0), 0.8, 1.);
    body.clearcoat = 1.;
    body.clearcoat_roughness = 0.2;
    set_material("body", body);
    let details = MeshStandardNodeMaterial::standard(Color::default(), 0.5, 1.);
    for name in ["rim_fl", "rim_fr", "rim_rr", "rim_rl", "trim"] {
        set_material(name, details.clone());
    }
    let mut glass = MeshPhysicalNodeMaterial::physical(Color::default(), 0., 0.25);
    glass.transmission = 1.;
    set_material("glass", glass);

    let mut shadow = MeshBasicNodeMaterial::new();
    shadow.map = Some(
        TextureLoader::new()
            .load(models.join("ferrari_ao.png"))
            .expect("ferrari_ao.png"),
    );
    shadow.blending = Blending::Multiply;
    shadow.transparent = true;
    shadow.premultiplied_alpha = true;
    let plane = Mesh::new(Rc::new(plane_geometry(0.655 * 4., 1.3 * 4., 1, 1)), shadow);
    plane.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    car.add(&plane);
    scene.add(&car);

    let cube = cube_render_target::from_equirectangular_texture(&mut renderer, &hdr).unwrap();
    let radius = 100.;
    let height = 15.;
    let mut sky = MeshBasicNodeMaterial::new();
    sky.side = Side::Double;
    let dir = get_ground_projected_normal(float(radius), float(height));
    sky.color_node = Some(cube_texture(&cube, dir));
    let skybox = Mesh::new(Rc::new(icosahedron_geometry(1., 16)), sky);
    skybox.borrow_mut().scale.set_scalar(radius);
    scene.add(&skybox);

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 2., 0.);
    controls.max_polar_angle = FRAC_PI_2;
    controls.max_distance = 80.;
    controls.min_distance = 20.;
    controls.enable_pan = false;
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        environment,
        skybox,
        cube,
    }
}

/// The page's Grounded switch. The car stays lit by the filtered environment
/// in either mode. Disabling projection samples the same HDR as a normal sky.
pub fn set_grounded(app: &mut App, enabled: bool) {
    if enabled {
        app.scene.add(&app.skybox);
        app.scene.background = None;
    } else {
        app.scene.remove(&app.skybox);
        app.scene.background = Some(Background::CubeTexture(app.cube.clone()));
    }
}

pub fn animate(app: &mut App) {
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_envmaps_groundprojected.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
