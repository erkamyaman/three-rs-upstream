//! Port of three.js examples/webgpu_backdrop_area.html. The glass box draws
//! after the transparent floor. In checker mode its alpha mask and opacity
//! both read the box's current world scale, including inspector changes.

use std::collections::HashMap;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::core::ObjectRef;
use three_rs::loaders::GltfLoader;
use three_rs::materials::Side;
use three_rs::nodes::display::{
    hash_blur_with, viewport_linear_depth, viewport_shared_texture_at, HashBlurOptions,
};
use three_rs::nodes::tsl::{
    checker, distance, float, hue, linear_depth, model_scale, position_world, screen_uv, time, uv,
};
use three_rs::nodes::NodeRef;
use three_rs::{
    box_geometry, AmbientLight, Background, Color, Mesh, MeshBasicNodeMaterial, PerspectiveCamera,
    Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub volume: ObjectRef,
    effect: Effect,
    inactive: HashMap<Effect, MeshBasicNodeMaterial>,
    pub mixer: AnimationMixer,
    pub timer: Timer,
}

/// The page's four inspector options. The initial frame uses Checker.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Blurred,
    Checker,
    Depth,
    Pixel,
}

fn blur(amount: NodeRef) -> NodeRef {
    hash_blur_with(
        viewport_shared_texture_at,
        screen_uv(),
        amount,
        HashBlurOptions::default(),
    )
}

fn material(effect: Effect) -> MeshBasicNodeMaterial {
    let mut material = MeshBasicNodeMaterial {
        transparent: true,
        side: Side::Double,
        ..Default::default()
    };
    material.backdrop_node = Some(match effect {
        Effect::Checker => {
            let mask = checker(uv().mul(3.0).mul(model_scale().xy()));
            material.backdrop_alpha_node = Some(mask.clone());
            material.opacity_node = Some(mask);
            blur(float(0.05))
        }
        Effect::Pixel => {
            material.side = Side::Front;
            viewport_shared_texture_at(screen_uv().mul(100.0).floor().div(100.0))
        }
        Effect::Blurred | Effect::Depth => {
            let depth_distance = distance(viewport_linear_depth(), linear_depth());
            let alpha = depth_distance
                .one_minus()
                .smoothstep(0.90, 2.0)
                .mul(10.0)
                .saturate();
            if matches!(effect, Effect::Depth) {
                alpha
            } else {
                let amount = depth_distance
                    .smoothstep(0.0, 0.6)
                    .mul(40.0)
                    .saturate()
                    .mul(0.1);
                let tint = NodeRef::from(Color::from_hex(0x003399)).mul(0.3);
                blur(amount).add(alpha.mix(tint, float(0.0)))
            }
        }
    });
    material
}

pub fn set_effect(app: &mut App, effect: Effect) {
    // A material clone gets a fresh ID. Swap the actual material back into
    // the inspector pool to reuse its shader and bindings on the next switch.
    if let Some(selected) = app.inactive.remove(&effect) {
        let mut object = app.volume.borrow_mut();
        let previous = object
            .mesh_mut()
            .unwrap()
            .material
            .replace(selected)
            .unwrap();
        app.inactive.insert(app.effect, previous);
        app.effect = effect;
    }
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50.0, INNER_WIDTH / INNER_HEIGHT, 0.25, 25.0);
    camera.node.borrow_mut().position.set(3., 2., 3.);
    camera.look_at(&Vector3::new(0., 1., 0.));

    let mut scene = Scene::new();
    let gradient = screen_uv()
        .y()
        .mix(Color::from_hex(0x66bbff), Color::from_hex(0x4466ff));
    scene.background = Some(Background::Node(hue(gradient, time().mul(0.1))));
    let timer = Timer::new();
    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 2.5));

    let path = three_rs::testing::three_js_dir().join("examples/models/gltf/Michelle.glb");
    let gltf = GltfLoader::load(path).expect("Michelle.glb");
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    scene.add(&gltf.scene);

    let volume = Mesh::new(
        Rc::new(box_geometry(2., 2., 2., 1, 1, 1)),
        material(Effect::Checker),
    );
    volume.borrow_mut().position.set(0., 1., 0.);
    volume.borrow_mut().render_order = 1.;
    scene.add(&volume);
    let floor = MeshBasicNodeMaterial {
        color: Color::from_hex(0xff6600),
        opacity_node: Some(
            distance(position_world().xz(), float(0.0))
                .one_minus()
                .saturate(),
        ),
        transparent: true,
        depth_write: false,
        ..Default::default()
    };
    scene.add(&Mesh::new(
        Rc::new(box_geometry(5., 0.01, 5., 1, 1, 1)),
        floor,
    ));

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 0.9;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 1., 0.);
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        volume,
        effect: Effect::Checker,
        inactive: [Effect::Blurred, Effect::Depth, Effect::Pixel]
            .into_iter()
            .map(|effect| (effect, material(effect)))
            .collect(),
        mixer,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.mixer.update(app.timer.get_delta());
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_backdrop_area.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
