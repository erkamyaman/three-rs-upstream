use super::volume::{smoke, view};
use super::{objects, Objects, RECT};
use std::cell::{RefCell, RefMut};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::Layers;
use three_rs::nodes::display::{bayer16, gaussian_blur, GaussianBlurNode};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{screen_coordinate, time, uniform_settable};
use three_rs::nodes::{NodeRef, Type};
use three_rs::renderer::PassOptions;
use three_rs::{
    box_geometry, pass, Mesh, ObjectRef, PassNode, PerspectiveCamera, RenderPipeline, Renderer,
    Scene,
};

pub const VOLUME_LAYER: u32 = 10;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub objects: Objects,
    pub fog: ObjectRef,
    pub scene_pass: PassNode,
    pub volume_pass: PassNode,
    pub blur: Rc<GaussianBlurNode>,
    pub pipeline: RenderPipeline,
    pub steps: SettableValue,
    pub smoke_amount: SettableValue,
    pub denoise_strength: SettableValue,
    pub intensity: SettableValue,
    gain: NodeRef,
    pending_bayer: Option<SettableValue>,
}

pub fn set_denoise(app: &mut App, enabled: bool) {
    let fog = if enabled {
        app.blur.node()
    } else {
        app.volume_pass.node()
    };
    app.pipeline.output_node = Some(app.scene_pass.node().add(fog.mul(app.gain.clone())));
}

pub(super) fn render(app: &mut App) {
    app.pipeline.render(&mut app.renderer);
    if let Some(ready) = app.pending_bayer.take() {
        ready.set(vec![1.]);
    }
}

pub fn init() -> App {
    let (renderer, camera, controls) = view(RECT);
    let scene = Rc::new(RefCell::new(Scene::new()));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    // Bayer.js starts its ImageBitmapLoader while building the first draw.
    // Both upstream pages bind the zero placeholder on that draw. Make the
    // generated tile available on the next frame without rebuilding shaders.
    let (ready, pending_bayer) = uniform_settable(Type::F32, vec![0.]);
    let jitter = bayer16(screen_coordinate()).x().mul(ready);
    let smoke = smoke(&scene_pass, jitter, time());
    let geometry = if RECT {
        box_geometry(50., 40., 50., 1, 1, 1)
    } else {
        box_geometry(20., 10., 20., 1, 1, 1)
    };
    let fog = Mesh::new(Rc::new(geometry), smoke.model.material());
    {
        let mut o = fog.borrow_mut();
        o.receive_shadow = true;
        o.position.y = if RECT { 20. } else { 2. };
        o.layers.set(VOLUME_LAYER);
    }
    scene.borrow().add(&fog);
    let objects = objects(&renderer, &scene.borrow());

    let mut options = PassOptions::default();
    options.depth_buffer = false;
    let volume_pass = PassNode::new_with_options(options);
    volume_pass.set_scene(scene.clone(), camera.clone());
    let mut layers = Layers::new();
    layers.set(VOLUME_LAYER);
    volume_pass.set_layers(layers);
    volume_pass.set_resolution_scale(0.25);
    let (strength, denoise_strength) = uniform_settable(Type::F32, vec![0.6]);
    let blur = Rc::new(gaussian_blur(
        &volume_pass.texture(),
        Some(strength),
        4,
        Default::default(),
    ));
    blur.attach();
    let (gain, intensity) = uniform_settable(Type::F32, vec![1.]);
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        objects,
        fog,
        scene_pass,
        volume_pass,
        blur,
        steps: smoke.steps,
        smoke_amount: smoke.amount,
        denoise_strength,
        intensity,
        gain,
        pending_bayer: Some(pending_bayer),
        pipeline: RenderPipeline::new(),
    };
    set_denoise(&mut app, true);
    app
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}
pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}
