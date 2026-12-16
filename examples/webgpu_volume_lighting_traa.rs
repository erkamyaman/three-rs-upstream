//! webgpu_volume_lighting_traa.html. Opaque prepass depth limits an additive
//! volume. The scene writes colour and velocity for temporal reconstruction.
//! Freezing scene motion still advances the 32-sample ray jitter sequence.
mod volume {
    include!("shared/volume.rs");
}
mod teapot {
    include!("shared/volume_teapot.rs");
}
use std::cell::{RefCell, RefMut};
use std::rc::Rc;
use teapot::Teapot;
use three_rs::addons::controls::OrbitControls;
use three_rs::materials::Blending;
use three_rs::nodes::display::{halton_offsets, traa, TraaNode, JITTER_COUNT};
use three_rs::nodes::mrt;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    interleaved_gradient_noise, output_property, screen_coordinate, uniform_settable, vec2_join,
};
use three_rs::nodes::velocity::velocity;
use three_rs::nodes::Type;
use three_rs::utils::now_ms;
use three_rs::{
    box_geometry, depth_pass, pass, Mesh, ObjectRef, PassNode, PerspectiveCamera, RenderPipeline,
    Renderer, Scene,
};
pub const DPR: f64 = volume::DPR;
pub const INNER_HEIGHT: f64 = volume::INNER_HEIGHT;
pub const INNER_WIDTH: f64 = volume::INNER_WIDTH;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub objects: Teapot,
    pub fog: ObjectRef,
    pub animated: bool,
    pub pre_pass: PassNode,
    pub scene_pass: PassNode,
    pub traa_node: TraaNode,
    pub pipeline: RenderPipeline,
    pub steps: SettableValue,
    pub smoke_amount: SettableValue,
    pub temporal_offset: SettableValue,
    pub temporal_rotation: SettableValue,
    pub shader_time: SettableValue,
    offsets: [(f64, f64); JITTER_COUNT],
    frame: usize,
    last_time: f64,
    animation_time: f64,
}

pub fn init() -> App {
    let (renderer, camera, controls) = volume::view(false);
    let scene = Rc::new(RefCell::new(Scene::new()));
    let camera = Rc::new(RefCell::new(camera));
    let mut pre_pass = depth_pass(scene.clone(), camera.clone());
    pre_pass.set_transparent(false);
    let (offset, temporal_offset) = uniform_settable(Type::F32, vec![0.]);
    let (rotation, temporal_rotation) = uniform_settable(Type::F32, vec![0.]);
    let (clock, shader_time) = uniform_settable(Type::F32, vec![0.]);
    let jitter = vec2_join(vec![offset.clone(), rotation]);
    let grain = interleaved_gradient_noise(screen_coordinate().add(jitter.mul(100.)))
        .add(offset)
        .fract();
    let smoke = volume::smoke(&pre_pass, grain, clock);
    let mut material = smoke.model.material();
    material.blending = Blending::Additive;
    let fog = Mesh::new(Rc::new(box_geometry(20., 10., 20., 1, 1, 1)), material);
    fog.borrow_mut().receive_shadow = true;
    fog.borrow_mut().position.y = 2.;
    scene.borrow().add(&fog);
    let objects = Teapot::new(&scene.borrow(), None);
    let scene_pass = pass(scene.clone(), camera.clone());
    scene_pass.set_mrt(mrt(vec![
        ("output", output_property()),
        ("velocity", velocity()),
    ]));
    let _ = scene_pass.texture_node("output");
    let _ = scene_pass.texture_node("velocity");
    let traa_node = traa(
        &scene_pass.texture(),
        &pre_pass.depth_texture(),
        &scene_pass.texture_named("velocity"),
        camera.clone(),
    );
    let mut pipeline = RenderPipeline::new();
    traa_node.attach(&mut pipeline);
    pipeline.output_node = Some(traa_node.node());
    App {
        renderer,
        scene,
        camera,
        controls,
        objects,
        fog,
        animated: true,
        pre_pass,
        scene_pass,
        traa_node,
        pipeline,
        steps: smoke.steps,
        smoke_amount: smoke.amount,
        temporal_offset,
        temporal_rotation,
        shader_time,
        offsets: halton_offsets(),
        frame: 0,
        last_time: now_ms(),
        animation_time: 0.,
    }
}

pub fn set_traa(app: &mut App, enabled: bool) {
    let mut pipeline = RenderPipeline::new();
    pipeline.output_node = Some(if enabled {
        app.traa_node.attach(&mut pipeline);
        app.traa_node.node()
    } else {
        app.scene_pass.texture_node("output")
    });
    app.pipeline = pipeline;
}

pub fn animate(app: &mut App) {
    let now = now_ms();
    let delta = (now - app.last_time) * 0.001;
    app.last_time = now;
    let (offset, rotation) = app.offsets[app.frame];
    app.temporal_offset.set(vec![offset]);
    app.temporal_rotation.set(vec![rotation]);
    app.frame = (app.frame + 1) % JITTER_COUNT;
    if app.animated {
        app.animation_time += delta;
    }
    app.shader_time.set(vec![app.animation_time]);
    app.objects.update(app.animation_time);
    app.pipeline.render(&mut app.renderer);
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
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_volume_lighting_traa.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
