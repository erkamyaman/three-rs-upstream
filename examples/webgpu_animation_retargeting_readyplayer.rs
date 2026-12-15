//! webgpu_animation_retargeting_readyplayer.html. Import a Mixamo FBX and
//! sample its clip on a Ready Player Me rig with different bone names and
//! units. Both animated characters also appear in the planar reflection.
use std::cell::RefCell;
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::skeleton_utils::{retarget_clip, RetargetOptions};
use three_rs::animation::{AnimationClip, AnimationMixer, SceneResolver};
use three_rs::helpers::SkeletonHelper;
use three_rs::loaders::{FbxLoader, GltfLoader};
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{color, distance, position_world, screen_uv, vec2, vec4_join};
use three_rs::objects::Skeleton;
use three_rs::{
    box_geometry, Background, Color, DirectionalLight, HemisphereLight, Mesh,
    MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
    Timer, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub source: ObjectRef,
    pub target: ObjectRef,
    pub source_mixer: AnimationMixer,
    pub mixer: AnimationMixer,
    pub clip: AnimationClip,
    pub reflection: ReflectorNode,
    timer: Timer,
}

pub fn init() -> App {
    let base = three_rs::testing::three_js_dir().join("examples/models");
    let source = FbxLoader::new().load(base.join("fbx/mixamo.fbx")).unwrap();
    let target = GltfLoader::load(base.join("gltf/readyplayer.me.glb")).unwrap();
    let timer = Timer::new();
    let mut scene = Scene::new();
    let horizontal = screen_uv().x().mix(color(0x13172b), color(0x311649));
    let light_effect = distance(screen_uv(), vec2(0.5, 1.))
        .one_minus()
        .mul(color(0x0c5d68));
    scene.background = Some(Background::Node(horizontal.add(light_effect)));
    scene.add(&HemisphereLight::new(
        Color::from_hex(0x311649),
        Color::from_hex(0x0c5d68),
        10.,
    ));
    let back = DirectionalLight::new(Color::from_hex(0xffffff), 10.);
    back.borrow_mut().position.set(0., 5., -5.);
    scene.add(&back);
    let key = DirectionalLight::new(Color::from_hex(0xfff9ea), 4.);
    key.borrow_mut().position.set(3., 5., 3.);
    scene.add(&key);
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.25, 50.);
    camera.node.borrow_mut().position.set(0., 3., 5.);
    scene.add(&source.scene);
    scene.add(&target.scene);
    source.scene.borrow_mut().position.x -= 0.9;
    target.scene.borrow_mut().position.x += 0.9;
    source.scene.borrow_mut().scale.set_scalar(0.01);

    let skeleton = Rc::new(RefCell::new(Skeleton::new(
        SkeletonHelper::new(&source.scene).bones,
        None,
    )));
    let mut source_mixer = AnimationMixer::new(Box::new(SceneResolver::new(source.scene.clone())));
    let action = source_mixer.clip_action(&source.animations[0], None, None);
    source_mixer.play(action);
    let skin = target.scene.children()[0].children()[1].clone();
    let mut options = RetargetOptions {
        hip: "mixamorigHips".into(),
        scale: 0.01,
        ..Default::default()
    };
    for bone in SkeletonHelper::new(&target.scene).bones {
        let name = bone.borrow().name.clone();
        options
            .names
            .insert(name.clone(), format!("mixamorig{name}"));
    }
    let clip = retarget_clip(&skin, &skeleton, &source.animations[0], &options).unwrap();
    let mut mixer = AnimationMixer::new(Box::new(SceneResolver::new(skin.clone())));
    let action = mixer.clip_action(&clip, None, None);
    mixer.play(action);

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 3.;
    controls.max_distance = 12.;
    controls.target.set(0., 1., 0.);
    controls.max_polar_angle = FRAC_PI_2;
    let reflection = reflector(ReflectorParameters::default());
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&reflection.target());
    let mut floor = MeshBasicNodeMaterial::new();
    let mask = distance(position_world().xz(), 0.)
        .mul(0.1)
        .saturate()
        .one_minus();
    floor.color_node = Some(vec4_join(vec![reflection.node().rgb(), mask]));
    floor.opacity = 0.2;
    floor.transparent = true;
    let floor = Mesh::new(Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)), floor);
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);
    App {
        renderer,
        scene,
        camera,
        controls,
        source: source.scene,
        target: skin,
        source_mixer,
        mixer,
        clip,
        reflection,
        timer,
    }
}

pub fn animate(app: &mut App) {
    let dt = app.timer.update().get_delta();
    app.source_mixer.update(dt);
    app.mixer.update(dt);
    app.controls.update(&mut app.camera, None);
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
        .unwrap_or_else(|| "target/webgpu_animation_retargeting_readyplayer.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
