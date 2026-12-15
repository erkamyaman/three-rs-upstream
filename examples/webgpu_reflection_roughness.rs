//! Port of three.js/examples/webgpu_reflection_roughness.html. Perlin noise
//! controls both the floor's physical roughness and the reflected image's LOD.

use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{TextureLoader, UltraHdrLoader};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{
    float, range_fog_factor, texture_uv, time, uniform_settable, uv, vec2_join, vec4_join,
};
use three_rs::nodes::Type;
use three_rs::objects::Background;
use three_rs::renderer::cube_render_target;
use three_rs::textures::Wrapping;
use three_rs::{
    box_geometry, Color, ColorSpace, Mesh, MeshStandardNodeMaterial, PerspectiveCamera, Renderer,
    RendererParameters, Scene, Texture, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub reflection: ReflectorNode,
    pub blur_strength: SettableValue,
    pub environment: PmremEnvironment,
    background: Option<Texture>,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 30.);
    camera.node.borrow_mut().position.set(-4., 1., 4.);
    let mut scene = Scene::new();
    let textures = three_rs::testing::three_js_dir().join("examples/textures");
    let background = UltraHdrLoader::new()
        .load(textures.join("equirectangular/spruit_sunrise_2k.hdr.jpg"))
        .unwrap();
    let environment = PmremEnvironment::from_equirectangular(&background);
    scene.environment = Some(environment.handle());

    let loader = TextureLoader::new();
    let grid = loader.load(textures.join("uv_grid_directx.jpg")).unwrap();
    grid.set_color_space(ColorSpace::Srgb);
    let perlin = loader
        .load(textures.join("noises/perlin/rgb-256x256.png"))
        .unwrap();
    perlin.set_color_space(ColorSpace::Srgb);
    perlin.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);

    let white = Color::from_hex(0xffffff);
    let mut material = MeshStandardNodeMaterial::standard(white, 1., 0.);
    material.map = Some(grid.clone());
    material.roughness_map = Some(grid.clone());
    material.emissive_map = Some(grid);
    material.emissive = white;
    let cube = Mesh::new(Rc::new(box_geometry(1., 1., 1., 1, 1, 1)), material);
    cube.borrow_mut().position.set(0., 1.25, 0.);
    cube.borrow_mut().scale.set_scalar(2.);
    scene.add(&cube);

    let mut options = ReflectorParameters::default();
    options.resolution_scale = 0.5;
    options.bounces = false;
    options.generate_mipmaps = true;
    let reflection = reflector(options);
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&reflection.target());
    let animated_uv = uv()
        .mul(10.)
        .add(vec2_join(vec![time().mul(0.1), float(0.)]));
    let roughness = texture_uv(&perlin, animated_uv).x().mul(2.).saturate();
    let mut floor = MeshStandardNodeMaterial::standard(white, 1., 1.);
    floor.transparent = true;
    floor.roughness_node = Some(roughness.mul(0.2));
    let (strength, blur_strength) = uniform_settable(Type::F32, vec![0.9]);
    let dirty = reflection.bicubic(roughness.mul(strength));
    let opacity = range_fog_factor(7., 25.).one_minus();
    floor.color_node = Some(vec4_join(vec![dirty.rgb(), opacity]));
    scene.add(&Mesh::new(
        Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)),
        floor,
    ));

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 1.5;

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 10.;
    controls.max_polar_angle = FRAC_PI_2;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = -0.1;
    controls.target.set(0., 0.75, 0.);
    controls.update(&mut camera, None);

    App {
        renderer,
        scene,
        camera,
        controls,
        reflection,
        blur_strength,
        environment,
        background: Some(background),
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    // Allocate the GPU resources on the device that actually presents the scene.
    if let Some(map) = app.background.take() {
        let cube =
            cube_render_target::from_equirectangular_texture(&mut app.renderer, &map).unwrap();
        app.scene.background = Some(Background::CubeTexture(cube));
    }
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
        .unwrap_or_else(|| "target/webgpu_reflection_roughness.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
