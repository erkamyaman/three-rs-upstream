//! webgpu_animation_retargeting.html. Transfer Michelle's SambaDance clip
//! onto Soldier's rig with the page's joint offsets. Each character has its
//! own clip and mixer. The floor is a planar reflector.
use std::cell::RefCell;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::skeleton_utils::{retarget_clip, RetargetOptions};
use three_rs::animation::{AnimationClip, AnimationMixer, SceneResolver};
use three_rs::helpers::SkeletonHelper;
use three_rs::loaders::GltfLoader;
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{
    blend_dodge, color, distance, float, hue, normal_world_geometry, screen_uv, time,
};
use three_rs::nodes::NodeRef;
use three_rs::objects::Skeleton;
use three_rs::{
    box_geometry, Background, Color, DirectionalLight, Euler, Group, HemisphereLight, Matrix4,
    Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
    Timer, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub helpers: ObjectRef,
    pub source_helper: SkeletonHelper,
    pub target_helper: SkeletonHelper,
    pub source_mixer: AnimationMixer,
    pub mixer: AnimationMixer,
    pub clip: AnimationClip,
    pub reflection: ReflectorNode,
    timer: Timer,
}

// Polar-ray pattern from the page's lightSpeed function (Shadertoy 7ly3D1).
fn light_speed(suv: NodeRef) -> NodeRef {
    let r = suv.length();
    let a = suv.y().atan2(suv.x());
    let offset = float(0.1)
        .mul(a.mul(10.).sub(time().mul(0.6)).sin())
        .mul(a.mul(48.).add(time().mul(0.3)).cos())
        .mul(a.mul(3.7).add(time()).cos());
    let pulse = |phase: NodeRef| phase.sin().mul(0.5).add(0.5);
    let wave = time().mul(22.).sub(r.add(offset).pow(0.3).mul(60.));
    pulse(a.mul(150.).add(time()))
        .mul(pulse(a.mul(80.).sub(time().mul(0.6))))
        .mul(pulse(a.mul(45.).add(time().mul(0.8))))
        .mul(a.add(wave).cos().one_minus())
        .mul(r.mul(2.))
        .to_vec3()
}

fn background() -> NodeRef {
    let vignette = distance(screen_uv(), 0.5).mix(
        hue(color(0x0175ad), time().mul(0.1)),
        hue(color(0x02274f), time().mul(0.5)),
    );
    let normal = normal_world_geometry();
    let rays = light_speed(normal.xy()).saturate();
    let sky = normal.y().remap_clamp(-0.1, 1., 0., 1.).mix(0., rays);
    blend_dodge(vignette, sky)
}

fn options(scale: f64) -> RetargetOptions {
    let mut opt = RetargetOptions {
        hip: "mixamorigHips".into(),
        scale,
        ..Default::default()
    };
    let mut cw45 = Matrix4::identity();
    cw45.make_rotation_y(FRAC_PI_4);
    let mut ccw180 = Matrix4::identity();
    ccw180.make_rotation_y(-PI);
    let mut cw180 = Matrix4::identity();
    cw180.make_rotation_y(PI);
    let mut foot = Matrix4::identity();
    foot.make_rotation_from_euler(&Euler::new(FRAC_PI_4, PI, 0.));
    for name in ["Hips", "Spine", "Spine2", "Head"] {
        let name = format!("mixamorig{name}");
        opt.names.insert(name.clone(), name);
    }
    for (side, rotation) in [("Left", cw45), ("Right", ccw180)] {
        for (joint, offset) in [
            ("Shoulder", rotation),
            ("Arm", rotation),
            ("ForeArm", rotation),
            ("Hand", rotation),
            ("UpLeg", cw180),
            ("Leg", cw180),
            ("Foot", foot),
            ("ToeBase", cw180),
        ] {
            let name = format!("mixamorig{side}{joint}");
            opt.names.insert(name.clone(), name.clone());
            opt.local_offsets.insert(name, offset);
        }
    }
    opt
}

pub fn init() -> App {
    let base = three_rs::testing::three_js_dir().join("examples/models/gltf");
    let source = GltfLoader::load(base.join("Michelle.glb")).unwrap();
    let target = GltfLoader::load(base.join("Soldier.glb")).unwrap();
    let timer = Timer::new();
    let mut scene = Scene::new();
    scene.background = Some(Background::Node(background()));
    let helpers = Group::new();
    helpers.borrow_mut().visible = false;
    scene.add(&helpers);
    scene.add(&HemisphereLight::new(
        Color::from_hex(0xe9c0a5),
        Color::from_hex(0x0175ad),
        5.,
    ));
    let light = DirectionalLight::new(Color::from_hex(0xfff9ea), 4.);
    light.borrow_mut().position.set(2., 5., 2.);
    scene.add(&light);
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.25, 50.);
    camera.node.borrow_mut().position.set(0., 1., 4.);
    scene.add(&source.scene);
    scene.add(&target.scene);
    source.scene.borrow_mut().position.x -= 0.8;
    source.scene.borrow_mut().set_rotation(0., FRAC_PI_2, 0.);
    target.scene.borrow_mut().position.x += 0.7;
    target.scene.borrow_mut().position.z -= 0.1;
    target.scene.borrow_mut().scale.set_scalar(0.01);
    target.scene.borrow_mut().set_rotation(0., -FRAC_PI_2, 0.);
    let source_helper = SkeletonHelper::new(&source.scene);
    let target_helper = SkeletonHelper::new(&target.scene);
    helpers.add(&source_helper.node);
    helpers.add(&target_helper.node);
    let skeleton = Rc::new(RefCell::new(Skeleton::new(
        source_helper.bones.clone(),
        None,
    )));
    let mut source_mixer = AnimationMixer::new(Box::new(source.scene_resolver()));
    let action = source_mixer.clip_action(&source.animations[0], None, None);
    source_mixer.play(action);
    let skin = target.scene.children()[0].children()[0].clone();
    let clip = retarget_clip(
        &skin,
        &skeleton,
        &source.animations[0],
        &options(1. / target.scene.borrow().scale.y),
    )
    .unwrap();
    let mut mixer = AnimationMixer::new(Box::new(SceneResolver::new(skin)));
    let action = mixer.clip_action(&clip, None, None);
    mixer.play(action);
    let reflection = reflector(ReflectorParameters::default());
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&reflection.target());
    let mut floor = MeshBasicNodeMaterial::new();
    floor.color_node = Some(reflection.node());
    floor.opacity = 0.2;
    floor.transparent = true;
    let floor = Mesh::new(Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)), floor);
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);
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
    App {
        renderer,
        scene,
        camera,
        controls,
        helpers,
        source_helper,
        target_helper,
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
    if app.helpers.borrow().visible {
        app.scene.update_matrix_world();
        app.source_helper.update_matrix_world(false);
        app.target_helper.update_matrix_world(false);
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_animation_retargeting.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
