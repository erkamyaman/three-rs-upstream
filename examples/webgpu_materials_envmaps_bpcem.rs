//! Port of three.js/examples/webgpu_materials_envmaps_bpcem.html. A hidden
//! floor is excluded from its own six-face probe. The box projection bends
//! the reflection ray to account for the nearby walls.

mod rect_area {
    include!("shared/rect_area.rs");
}

use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::TextureLoader;
use three_rs::materials::environment::EnvironmentNode;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    bump_map, float, get_parallax_correct_normal, reflect_vector, texture, uniform_settable, vec3,
};
use three_rs::nodes::Type;
use three_rs::textures::Wrapping;
use three_rs::{
    plane_geometry, Color, ColorSpace, CubeCamera, CubeRenderTarget, Mesh,
    MeshStandardNodeMaterial, MinFilter, ObjectRef, PerspectiveCamera, RectAreaLight, Renderer,
    RendererParameters, Scene, TextureFilter, TextureType,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub cube_camera: CubeCamera,
    pub ground: ObjectRef,
    pub roughness: SettableValue,
    pub box_projected: bool,
    alternate: MeshStandardNodeMaterial,
    environment: PmremEnvironment,
    capture: bool,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.1, 1000.);
    camera.node.borrow_mut().position.set(0., 200., -200.);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let scene = Scene::new();

    let target = CubeRenderTarget::new(512, TextureType::HalfFloat).unwrap();
    target
        .texture
        .set_filters(MinFilter::LinearMipmapLinear, TextureFilter::Linear);
    target.texture.set_generate_mipmaps(true);
    let environment = PmremEnvironment::new(&target.texture);
    let cube_camera = CubeCamera::new(1., 1000., target);
    let textures = three_rs::testing::three_js_dir().join("examples/textures");
    let loader = TextureLoader::new();
    // Chrome applies the JPEG's embedded Adobe RGB profile before the
    // texture reaches WebGPU. The resulting red byte drives roughness.
    let rough_map = loader
        .load_adobe_rgb_jpeg(textures.join("lava/lavatile.jpg"))
        .unwrap();
    rough_map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
    rough_map.set_repeat(2., 1.);
    let (amount, roughness) = uniform_settable(Type::F32, vec![0.25]);
    let white = Color::from_hex(0xffffff);
    let mut floor = MeshStandardNodeMaterial::standard(white, 1., 0.);
    floor.roughness_node = Some(texture(&rough_map).mul(amount).x());
    floor.metalness_node = Some(float(1.));
    let mut alternate = floor.clone();
    alternate.pmrem_env = Some(environment.handle());
    let map = environment.handle();
    floor.env_node = Some(EnvironmentNode::new(move |_, level| {
        let ray = get_parallax_correct_normal(
            reflect_vector(),
            vec3(200., 200., 100.),
            vec3(0., -50., 0.),
        );
        map.sample(ray, level)
    }));
    let ground = Mesh::new(Rc::new(plane_geometry(200., 100., 100, 1)), floor);
    ground.borrow_mut().rotate_x(-FRAC_PI_2);
    ground.borrow_mut().position.set(0., -49., 0.);
    scene.add(&ground);

    let diffuse = loader.load(textures.join("brick_diffuse.jpg")).unwrap();
    diffuse.set_color_space(ColorSpace::Srgb);
    let bump = loader.load(textures.join("brick_bump.jpg")).unwrap();
    let mut wall = MeshStandardNodeMaterial::standard(white, 1., 0.);
    wall.color_node = Some(texture(&diffuse));
    wall.normal_node = Some(bump_map(&bump, float(5.)));
    let plane = Rc::new(plane_geometry(100., 100., 1, 1));
    for (x, z, angle) in [
        (-50., -50., 0.),
        (50., -50., 0.),
        (-50., 50., PI),
        (50., 50., PI),
        (100., 0., -FRAC_PI_2),
        (-100., 0., FRAC_PI_2),
    ] {
        let panel = Mesh::new(plane.clone(), wall.clone());
        panel.borrow_mut().position.set(x, 0., z);
        panel.borrow_mut().rotate_y(angle);
        scene.add(&panel);
    }

    let tables = rect_area::textures(&renderer);
    for (x, angle, hex) in [(-99., -FRAC_PI_2, 0x9aaeff), (99., FRAC_PI_2, 0xf3aaaa)] {
        let light = RectAreaLight::new(Color::from_hex(hex), 5., 50., 50., &tables);
        light.borrow_mut().position.set(x, 5., 0.);
        // A light looks along -Z, so both emitters face the room center.
        light.borrow_mut().rotate_y(angle);
        scene.add(&light);
        rect_area::add_helper(&light, white, 50., 50.);
    }

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., -10., 0.);
    controls.min_distance = 10.;
    controls.max_distance = 400.;
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        cube_camera,
        ground,
        roughness,
        box_projected: true,
        alternate,
        environment,
        capture: true,
    }
}

pub fn set_box_projected(app: &mut App, enabled: bool) {
    if enabled != app.box_projected {
        let mut ground = app.ground.borrow_mut();
        let material = ground.mesh_mut().unwrap().material.as_mut().unwrap();
        std::mem::swap(material, &mut app.alternate);
        app.box_projected = enabled;
    }
}

pub fn animate(app: &mut App) {
    // Defer the one-time capture until the viewer has installed its device.
    if app.capture {
        app.ground.borrow_mut().visible = false;
        app.cube_camera.node.borrow_mut().position = app.ground.borrow().position;
        app.cube_camera.update(&mut app.renderer, &mut app.scene);
        app.ground.borrow_mut().visible = true;
        app.environment.update(&mut app.renderer).unwrap();
        app.capture = false;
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
        .unwrap_or_else(|| "target/webgpu_materials_envmaps_bpcem.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
