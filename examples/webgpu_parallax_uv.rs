//! Port of three.js examples/webgpu_parallax_uv.html. A repeating ice layer
//! modulates the view-dependent offset into a second ice texture. Both the
//! blurred sky and the material's lighting use the same filtered HDR image.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::circle_geometry;
use three_rs::loaders::{HdrLoader, TextureLoader};
use three_rs::materials::ToneMapping;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    blend_overlay, normal_map, parallax_uv_with_normal, texture_uv, uniform_settable, uv,
};
use three_rs::nodes::Type;
use three_rs::textures::Wrapping;
use three_rs::{
    Background, Color, ColorSpace, Mesh, MeshStandardNodeMaterial, PerspectiveCamera, Renderer,
    RendererParameters, Scene,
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
    /// The two writable uniforms exposed by the page's inspector.
    pub scale_uv: SettableValue,
    pub parallax_scale: SettableValue,
}

pub fn init() -> App {
    let mut scene = Scene::new();
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(15., 7., 15.);

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Reinhard;
    renderer.tone_mapping_exposure = 6.;

    let textures = three_rs::testing::three_js_dir().join("examples/textures");
    let hdr = HdrLoader::new()
        .load(textures.join("equirectangular/752-hdri-skies-com_1k.hdr"))
        .expect("752-hdri-skies-com_1k.hdr");
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    scene.environment = Some(environment.handle());
    scene.background = Some(Background::Pmrem(environment.handle()));
    scene.background_blurriness = 0.4;

    let loader = TextureLoader::new();
    let load = |name: &str, space| {
        let texture = loader
            .load(textures.join("ambientcg").join(name))
            .expect(name);
        texture.set_color_space(space);
        texture.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
        texture
    };
    let top = load("Ice002_1K-JPG_Color.jpg", ColorSpace::Srgb);
    let roughness = load("Ice002_1K-JPG_Roughness.jpg", ColorSpace::NoColorSpace);
    let normal = load("Ice002_1K-JPG_NormalGL.jpg", ColorSpace::NoColorSpace);
    let displacement = load("Ice002_1K-JPG_Displacement.jpg", ColorSpace::NoColorSpace);
    let bottom = load("Ice003_1K-JPG_Color.jpg", ColorSpace::Srgb);

    let (scale, scale_uv) = uniform_settable(Type::F32, vec![3.]);
    let scaled = uv().mul(scale);
    let (strength, parallax_scale) = uniform_settable(Type::F32, vec![0.5]);
    let offset = texture_uv(&displacement, scaled.clone()).mul(strength);
    let mapped_normal = normal_map(texture_uv(&normal, scaled.clone()));
    let displaced = parallax_uv_with_normal(scaled.clone(), offset, mapped_normal.clone()).xy();
    let ice = blend_overlay(
        texture_uv(&top, scaled.clone()).rgb(),
        texture_uv(&bottom, displaced).rgb(),
    );
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(ice.mul(5.));
    material.roughness_node = Some(texture_uv(&roughness, scaled));
    material.normal_node = Some(mapped_normal);

    let ground = Mesh::new(Rc::new(circle_geometry(25., 64)), material);
    ground.borrow_mut().rotate_x(-std::f64::consts::FRAC_PI_2);
    scene.add(&ground);

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 0., 0.);
    controls.max_distance = 40.;
    controls.min_distance = 10.;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = -1.;
    controls.update(&mut camera, None);

    App {
        renderer,
        scene,
        camera,
        controls,
        environment,
        scale_uv,
        parallax_scale,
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
        .unwrap_or_else(|| "target/webgpu_parallax_uv.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
