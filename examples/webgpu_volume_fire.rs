//! Port of webgpu_volume_fire.html. The first frame has cold, empty fields.
//! The fluid advances in fixed 1/120 s substeps on subsequent frames.
//! As in the page, vertices can collide at a voxel. The GPU is free to pick
//! the last writer, so the moving plume is not bit deterministic.
//! Inspector settings are fields and drag_teapot accepts a world-space pose.
mod noise {
    include!("shared/fire_noise.rs");
}
mod fluid {
    include!("shared/fire_fluid.rs");
}
mod shading {
    include!("shared/fire_shading.rs");
}

use fluid::{Fluid, Input};
use noise::Noise;
use shading::{Fire, Smoke};
use std::cell::{RefCell, RefMut};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::Layers;
use three_rs::math::Plane;
use three_rs::nodes::display::{bloom, gaussian_blur, BloomNode, GaussianBlurNode};
use three_rs::nodes::tsl::{float, saturation, uniform_value, vec4_join};
use three_rs::nodes::Type;
use three_rs::utils::now_ms;
use three_rs::{
    box_geometry, pass, plane_geometry, teapot_geometry, Background, Color, Mesh,
    MeshStandardNodeMaterial, ObjectRef, PassNode, PerspectiveCamera, PointLight, Raycaster,
    RenderPipeline, Renderer, Scene, SpotLight, ToneMapping, Vector2, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const VOLUME_LAYER: u32 = 10;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    drag: Option<(Plane, Vector3)>,
    pub teapot: ObjectRef,
    pub point: ObjectRef,
    pub fluid: Fluid,
    pub fire: Fire,
    pub simulate: bool,
    pub speed: f64,
    pub turbulence: f64,
    pub smoke_lifespan: f64,
    pub fire_lifespan: f64,
    pub simulation_time: f64,
    pub steps: Input,
    pub scene_pass: PassNode,
    pub volume_pass: PassNode,
    pub blur: Rc<GaussianBlurNode>,
    pub bloom: Option<BloomNode>,
    pub pipeline: RenderPipeline,
    pub denoise_strength: Input,
    frame: Input,
    min_y: f64,
    last_pos: Vector3,
    last_time: f64,
    accumulator: f64,
}

fn spotlight(scene: &Scene) -> ObjectRef {
    let key = SpotLight::new(Color::from_hex(0xffffff), 1000.);
    {
        let mut o = key.borrow_mut();
        o.position.set(-4.5, 15.4, 9.);
        o.cast_shadow = true;
        o.layers.enable(VOLUME_LAYER);
        let light = o.light_mut().unwrap();
        light.angle = std::f64::consts::PI / 5.;
        light.penumbra = 1.;
        light.decay = 2.;
        light.distance = 0.;
        let shadow = light.shadow.as_mut().unwrap();
        shadow.intensity = 0.98;
        shadow.map_size.set(1024., 1024.);
        shadow.camera.set_near(1.);
        shadow.camera.set_far(60.);
        shadow.bias = -0.001;
        shadow.focus = 1.;
        let target = light.target.as_ref().unwrap();
        target.borrow_mut().position.set(1., 0., 0.);
        scene.add(target);
    }
    scene.add(&key);
    key
}

pub fn init() -> App {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 2.;
    renderer.shadow_map_enabled = true;
    renderer.shadow_map_transmitted = true;
    renderer.start_animation_clock();
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(0)));
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(14., 5.5, 4.4);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 3.6, 0.);
    controls.min_distance = 2.;
    controls.max_distance = 40.;
    controls.update(&mut camera, None);

    let geometry = Rc::new(teapot_geometry(0.8, 28));
    let min_y = 0.8 - geometry.compute_bounding_box().unwrap().min.y;
    let noise = Noise::new();
    let fluid = Fluid::new(&mut renderer, &noise, &geometry.position().unwrap().array());
    let fire = Fire::new();
    let key = spotlight(&scene);
    let smoke = Smoke {
        noise,
        fields: fluid.fields.clone(),
        light: uniform_value(Type::Vec3, key.borrow().position.to_array().to_vec()),
        absorption: fire.absorption.node.clone(),
        intensity: fire.intensity.node.clone(),
        hue: fire.hue.node.clone(),
        glow_spread: fire.spread.node.clone(),
        asymmetry: fire.asymmetry.node.clone(),
    };
    let steps = Input::new(Type::I32, vec![16.]);
    let frame = Input::scalar(0.);
    let (material, shadow_material) = smoke.materials(steps.node.clone(), frame.node.clone());
    let box_geo = Rc::new(box_geometry(12., 12., 24., 1, 1, 1));
    let fog = Mesh::new(box_geo.clone(), material);
    fog.borrow_mut().position.y = 6.4;
    fog.borrow_mut().receive_shadow = true;
    fog.borrow_mut().layers.set(VOLUME_LAYER);
    scene.add(&fog);
    let shadow = Mesh::new(box_geo, shadow_material);
    shadow.borrow_mut().position.y = 6.4;
    shadow.borrow_mut().cast_shadow = true;
    scene.add(&shadow);

    let floor = Mesh::new(
        Rc::new(plane_geometry(80., 80., 1, 1)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0x111115), 0.8, 0.),
    );
    floor.borrow_mut().position.y = 0.8;
    floor
        .borrow_mut()
        .set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);
    let mut pot = MeshStandardNodeMaterial::standard(Color::from_hex(0), 1., 1.);
    pot.emissive_node = Some(fire.teapot_emission(&fluid.controls));
    let teapot = Mesh::new(geometry, pot);
    teapot.borrow_mut().receive_shadow = true;
    teapot.borrow_mut().position.y = min_y;
    scene.add(&teapot);
    teapot.update_matrix_world(true);
    let last_pos = teapot.borrow().position;
    fluid.controls.position.set_vec(last_pos.to_array());
    fluid
        .controls
        .matrix
        .set_vec(teapot.borrow().matrix_world.to_array());
    let point = PointLight::new(Color::from_hex(0xffffff), 1., 100.);
    point.borrow_mut().light_mut().unwrap().color_node = Some(fire.point_color(&fluid.controls));
    point.borrow_mut().layers.enable(VOLUME_LAYER);
    teapot.add(&point);

    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let volume_pass = pass(scene.clone(), camera.clone());
    let mut layer = Layers::new();
    layer.set(VOLUME_LAYER);
    volume_pass.set_layers(layer);
    volume_pass.set_resolution_scale(0.5);
    let denoise_strength = Input::scalar(0.5);
    let blur = Rc::new(gaussian_blur(
        &volume_pass.texture(),
        Some(denoise_strength.node.clone()),
        1,
        Default::default(),
    ));
    blur.attach();
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        drag: None,
        fluid,
        fire,
        teapot,
        point,
        steps,
        scene_pass,
        volume_pass,
        blur,
        simulate: true,
        speed: 1.2,
        turbulence: 3.2,
        smoke_lifespan: 3.5,
        fire_lifespan: 1.3,
        simulation_time: 0.,
        pipeline: RenderPipeline::new(),
        bloom: None,
        denoise_strength,
        frame,
        min_y,
        last_pos,
        last_time: now_ms(),
        accumulator: 0.,
    };
    set_postprocessing(&mut app, true, true);
    app
}

pub fn set_postprocessing(app: &mut App, denoise: bool, glow: bool) {
    let fog = if denoise {
        app.blur.node()
    } else {
        app.volume_pass.node()
    };
    let adjusted = vec4_join(vec![saturation(fog.rgb(), float(1.1)), fog.w()]).mul(0.5);
    let scene = app.scene_pass.node().max(adjusted.clone()).add(adjusted);
    app.bloom = glow.then(|| {
        let node = bloom(scene.clone());
        node.threshold.set(vec![0.5]);
        node.strength.set(vec![0.1]);
        node.radius.set(vec![1.]);
        node
    });
    app.pipeline.output_node = Some(if let Some(node) = &app.bloom {
        scene.add(node.node())
    } else {
        scene
    });
}

fn pointer_ray(app: &App, x: f64, y: f64) -> Option<Raycaster> {
    let (w, h) = app.renderer.size();
    if w <= 0. || h <= 0. || !x.is_finite() || !y.is_finite() {
        return None;
    }
    let mut ray = Raycaster::default();
    ray.set_from_camera(
        &Vector2::new(2. * x / w - 1., 1. - 2. * y / h),
        &*app.camera.borrow(),
    );
    Some(ray)
}

/// DragControls holds the initial cursor offset in a camera-facing plane
/// through the object's origin, so grabbing the handle never snaps the pot.
pub fn pointer_down(app: &mut App, x: f64, y: f64) {
    pointer_up(app);
    app.camera.borrow_mut().update_matrix_world();
    app.teapot.update_matrix_world(true);
    let Some(ray) = pointer_ray(app, x, y) else {
        return;
    };
    if ray.intersect_object(&app.teapot, false).is_empty() {
        return;
    }
    let center = app.teapot.borrow().position;
    let normal = app.camera.borrow().node.get_world_direction();
    let mut plane = Plane::default();
    plane.set_from_normal_and_coplanar_point(&normal, &center);
    if let Some(mut offset) = ray.ray.intersect_plane(&plane) {
        offset.sub(&center);
        app.drag = Some((plane, offset));
        app.controls.enabled = false;
    }
}

pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let Some((plane, offset)) = app.drag else {
        return;
    };
    let Some(ray) = pointer_ray(app, x, y) else {
        return;
    };
    if let Some(mut position) = ray.ray.intersect_plane(&plane) {
        position.sub(&offset);
        drag_teapot(app, position);
    }
}

pub fn pointer_up(app: &mut App) {
    if app.drag.take().is_some() {
        app.controls.enabled = true;
    }
}

pub fn drag_teapot(app: &mut App, p: Vector3) {
    app.teapot.borrow_mut().position.set(
        p.x.clamp(-4.5, 4.5),
        p.y.clamp(app.min_y, 10.5),
        p.z.clamp(-10.5, 10.5),
    );
}

fn temporal(app: &mut App) {
    let t = app.simulation_time;
    app.fluid.controls.time.set(t % 1000.);
    app.fire.update(t);
    app.teapot.borrow_mut().set_rotation(0., t * 0.25, 0.);
    app.teapot.update_matrix_world(true);
    app.fluid
        .controls
        .matrix
        .set_vec(app.teapot.borrow().matrix_world.to_array());
}

pub fn animate(app: &mut App) {
    app.renderer.begin_animation_frame();
    app.frame.set(app.renderer.node_frame().frame_id as f64);
    let now = now_ms();
    let delta = ((now - app.last_time) * 0.001).clamp(0., 1. / 30.);
    app.last_time = now;
    let position = app.teapot.borrow().position;
    let mut velocity = Vector3::default();
    if delta > 0. {
        velocity
            .sub_vectors(&position, &app.last_pos)
            .multiply_scalar(1. / delta);
    }
    app.last_pos = position;
    let u = &app.fluid.controls;
    u.speed.set(velocity.length());
    u.velocity.set_vec(velocity.to_array());
    u.position.set_vec(position.to_array());

    if app.simulate && app.speed > 0. {
        let step = app.speed / 120.;
        app.accumulator = (app.accumulator + delta * app.speed).min(step * 8.);
        u.dt.set(step);
        u.turbulence.set(app.turbulence / app.speed.sqrt());
        u.dissipation.set(if app.smoke_lifespan >= 100. {
            0.
        } else {
            app.smoke_lifespan.recip()
        });
        u.cooling.set(app.fire_lifespan.recip());
        while app.accumulator >= step {
            app.simulation_time += step;
            temporal(app);
            app.fluid.step(&mut app.renderer);
            app.accumulator -= step;
        }
    } else {
        temporal(app);
    }
    let controls = &app.fluid.controls;
    let size = (controls.temperature.value() / 8.34
        * (controls.density.value() / 11.02)
        * (app.fire.intensity.value() / 5.63))
        .sqrt();
    let t = (app.simulation_time / 3.).clamp(0., 1.);
    let fade = t * t * (3. - 2. * t);
    app.point.borrow_mut().light_mut().unwrap().distance = (40. * size.max(0.2) * fade).max(0.01);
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
        .unwrap_or_else(|| "target/webgpu_volume_fire.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
