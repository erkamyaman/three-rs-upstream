//! Port of three.js/examples/webgpu_reflection_blurred.html. The same animated
//! rings illuminate the dancer and tint a depth-masked planar reflection.

use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::{GltfLoader, TextureLoader};
use three_rs::materials::Side;
use three_rs::nodes::display::{hash_blur_with, HashBlurOptions};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{
    distance, float, hue, mix, normal_world, position_world, range_fog_factor, time, to_const,
    uniform_settable, vec4_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    box_geometry, plane_geometry, Background, Color, ColorSpace, HemisphereLight, Mesh,
    MeshStandardNodeMaterial, PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene,
    Timer, ToneMapping, Vector3,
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
    pub radius: SettableValue,
    pub roughness: SettableValue,
    pub mixer: AnimationMixer,
    pub timer: Timer,
}

fn animated_circle() -> NodeRef {
    let pos = position_world().xz();
    let color = mix(
        Color::from_hex(0x74ccf4),
        Color::from_hex(0x7f00c5),
        distance(pos.clone(), float(0.)).div(10.).saturate(),
    );
    // drawCircle() as called with radius 0.5, width 0.8, power 0.01.
    let dist = pos
        .mul(0.1)
        .length()
        .mul(5.)
        .sub(time().mul(0.5).fract())
        .fract()
        .sub(0.5)
        .abs();
    let intensity = float(0.5).div(dist.clone()).pow(0.8);
    let rings = color
        .mul(intensity)
        .mul(0.01)
        .mul(float(0.8).sub(dist).max(0.));
    let fade_y = position_world().y().mul(0.7).one_minus().max(0.);
    hue(rings.mul(fade_y), time())
}

fn floor_color(
    reflection: &ReflectorNode,
    rings: NodeRef,
    radius: NodeRef,
    roughness: NodeRef,
) -> NodeRef {
    let mut options = HashBlurOptions::default();
    options.repeats = float(40.);
    options.premultiplied_alpha = true;
    let blurred = to_const(
        None,
        hash_blur_with(
            |uv| {
                let sample = reflection.sample(uv.clone());
                let mask = reflection.sample_depth(uv);
                vec4_join(vec![sample.rgb(), sample.a().mul(mask)])
            },
            reflection.uv_node.clone(),
            mix(0.01, 0.1, radius),
            options,
        ),
    );
    let depth = reflection.sample_depth(reflection.uv_node.clone());
    let mask = blurred
        .a()
        .mul(depth)
        .remap_clamp(0., mix(0.3, 0.03, roughness.clone()), 0., 1.);
    let strength = mask.mul(roughness.mul(2.).min(1.));
    let reflected = mix(reflection.node().rgb(), blurred.rgb(), strength).mul(0.1);
    vec4_join(vec![
        rings.add(reflected),
        range_fog_factor(7., 25.).one_minus(),
    ])
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 30.);
    camera.node.borrow_mut().position.set(-2.5, 2., 2.5);
    camera.look_at(&Vector3::new(0., 0.4, 0.));
    let mut scene = Scene::new();
    let white = Color::from_hex(0xffffff);
    let blue = Color::from_hex(0x0066ff);
    let sky = normal_world().y().mix(0., blue).mul(0.1);
    scene.background = Some(Background::Node(hue(sky, time())));
    scene.add(&HemisphereLight::new(white, blue, 10.));
    let timer = Timer::new();

    let assets = three_rs::testing::three_js_dir().join("examples");
    let grid = TextureLoader::new()
        .load(assets.join("textures/uv_grid_directx.jpg"))
        .unwrap();
    grid.set_color_space(ColorSpace::Srgb);
    let mut material = MeshStandardNodeMaterial::standard(white, 1., 0.);
    material.map = Some(grid);
    material.side = Side::Double;
    let panel = Mesh::new(Rc::new(plane_geometry(2., 2., 1, 1)), material);
    panel.borrow_mut().position.set(0., 1., -3.);
    scene.add(&panel);

    let rings = animated_circle();
    let light = PointLight::new(white, 1., 0.);
    light.borrow_mut().light_mut().unwrap().color_node = Some(rings.mul(50.));
    scene.add(&light);

    let mut options = ReflectorParameters::default();
    options.resolution_scale = 0.5;
    options.depth = true;
    options.bounces = false;
    let reflection = reflector(options);
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&reflection.target());
    let (roughness_node, roughness) = uniform_settable(Type::F32, vec![0.9]);
    let (radius_node, radius) = uniform_settable(Type::F32, vec![0.2]);
    let mut floor = MeshStandardNodeMaterial::standard(white, 1., 0.);
    floor.transparent = true;
    floor.color_node = Some(floor_color(&reflection, rings, radius_node, roughness_node));
    scene.add(&Mesh::new(
        Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)),
        floor,
    ));

    let gltf = GltfLoader::load(assets.join("models/gltf/Michelle.glb")).expect("Michelle.glb");
    gltf.scene.borrow().children[0].borrow().children[0]
        .borrow_mut()
        .cast_shadow = true;
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    scene.add(&gltf.scene);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 1.3;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 10.;
    controls.max_polar_angle = FRAC_PI_2;
    controls.auto_rotate_speed = -0.1;
    controls.target.set(0., 0.5, 0.);
    controls.update(&mut camera, None);

    App {
        renderer,
        scene,
        camera,
        controls,
        reflection,
        radius,
        roughness,
        mixer,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.controls.update(&mut app.camera, None);
    app.mixer.update(app.timer.get_delta());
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
        .unwrap_or_else(|| "target/webgpu_reflection_blurred.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
