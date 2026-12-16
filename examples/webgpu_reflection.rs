//! Port of three.js/examples/webgpu_reflection.html. Instanced boxes follow
//! a recursive branch generator and two staggered sinusoidal effectors. The
//! floor perturbs the planar reflection using its normal map before the
//! scene's linear depth drives a two-pass Gaussian blur.

use std::cell::{RefCell, RefMut};
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::lights::ShadowCamera;
use three_rs::loaders::TextureLoader;
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{
    blend_overlay, distance, float, instanced_data_attribute, normal_world_geometry,
    position_geometry, position_local, screen_uv, texture_uv, time, to_const, uniform_settable, uv,
    vec2, vec3_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::textures::Wrapping;
use three_rs::{
    box_geometry, pass, Background, Color, ColorSpace, DirectionalLight, Fog, Mesh,
    MeshPhongNodeMaterial, MeshStandardNodeMaterial, ObjectRef, PassNode, PerspectiveCamera,
    RenderPipeline, Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub reflection: ReflectorNode,
    pub tree: ObjectRef,
    pub effectors: [SettableValue; 2],
    pub scene_pass: PassNode,
    pub blur_pass: GaussianBlurNode,
    pub render_pipeline: RenderPipeline,
    timer: Timer,
}

/// Each step consumes a branching decision even at the recursion limit.
/// Preserving this order makes all subsequent branches match the seeded page.
#[derive(Default)]
struct Tree {
    random: DeterministicRandom,
    positions: Vec<f32>,
    normals: Vec<f32>,
    colors: Vec<f32>,
    data: Vec<f32>,
}

impl Tree {
    fn jitter(&mut self) -> f64 {
        (self.random.next() - 0.5) * 2.
    }

    fn part(&mut self, angle: f64, start: Vector3, length: f64, depth: u32) {
        const STEPS: u32 = 5;
        const BOXES: u32 = 50;
        let level = f64::from(depth);
        if self.random.next() > (f64::from(STEPS) / level) * 0.25 || depth >= STEPS {
            return;
        }
        let spread = (level * level).min(3.2);
        let end = Vector3::new(
            start.x + angle.cos() * length,
            start.y + angle.sin() * length,
            start.z + (self.random.next() * spread - spread / 2.) * length,
        );
        let size = (30. - level * 8.).clamp(10., 25.) / 100.;
        let stage = level / f64::from(STEPS);
        for i in 0..BOXES {
            let t = f64::from(i) / f64::from(BOXES);
            let mut center = start;
            center.lerp(&end, t);
            let mut pos = center;
            pos.x += self.jitter() * size * 3.;
            pos.y += self.jitter() * size * 3.;
            pos.z += self.jitter() * size * 3.;
            self.positions
                .extend([pos.x as f32, pos.y as f32, pos.z as f32]);

            let scale = self.random.next() + 5.;
            let normal = pos.sub(&center).normalize();
            self.normals
                .extend([normal.x as f32, normal.y as f32, normal.z as f32]);
            let mut color = Color::default();
            color.set_hsl(
                stage * 0.5 + self.random.next() * 0.05,
                0.75,
                0.6 + self.random.next() * 0.1,
                ColorSpace::LinearSrgb,
            );
            self.colors
                .extend([color.r as f32, color.g as f32, color.b as f32]);
            self.data.extend([
                (size * scale) as f32,
                (stage + t * (1. / f64::from(STEPS))) as f32,
                self.random.next() as f32,
            ]);
        }
        for _ in 0..6 {
            let branch = angle + self.jitter();
            let next = length * 0.8 + self.jitter();
            self.part(branch, end, next, depth + 1);
        }
    }
}

fn tree_mesh(first: NodeRef, second: NodeRef) -> ObjectRef {
    let mut tree = Tree::default();
    tree.part(FRAC_PI_2, Vector3::default(), 16., 0);
    let count = tree.data.len() / 3;
    let attribute = |v| instanced_data_attribute(&Rc::new(v), 3, 0, Type::Vec3);
    let position = attribute(tree.positions);
    let normal = attribute(tree.normals);
    let color = attribute(tree.colors);
    let data = attribute(tree.data);

    let stage = data.y();
    let influence = |center, fallback| {
        let diff = to_const(None, stage.sub(center).abs());
        diff.less_than_equal(0.15).select(
            float(0.15)
                .sub(diff)
                .mul(float(1.7).sub(stage.clone()).mul(10.)),
            fallback,
        )
    };
    let effect1 = influence(first, float(0.));
    let effect2 = influence(second, effect1.clone());
    let direction = to_const(None, position_geometry().normalize());
    let sway = time().add(data.z().mul(2.)).sin().mul(1.5).abs();
    let moved = position_local()
        .add(position)
        .add(direction.mul(effect2.add(data.x())))
        .sub(direction.mul(effect2.clone()))
        .add(normal.mul(effect2.mul(1.)))
        .add(normal.mul(sway));
    let square = uv().sub(vec2(0.5, 0.5));
    let edge = square
        .x()
        .abs()
        .max(square.y().abs())
        .div(0.5)
        .clamp(0.85, 1.)
        .sub(0.5)
        .mul(2.);
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.position_node = Some(moved);
    material.color_node = Some(edge.sub(color.clone()));
    material.emissive_node = Some(
        vec3_join(vec![effect1, float(0.), effect2])
            .pow2()
            .mul(color),
    );

    let tree = Mesh::new(Rc::new(box_geometry(1., 1., 1., 1, 1, 1)), material);
    {
        let mut object = tree.borrow_mut();
        object.scale.set_scalar(0.05);
        object.payload.mesh_mut().unwrap().count = Some(count);
        object.frustum_culled = false;
        object.cast_shadow = true;
        object.receive_shadow = true;
    }
    tree
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 30.);
    camera.node.borrow_mut().position.set(4., 2., 4.);
    camera.look_at(&Vector3::new(0., 1., 0.));
    let mut scene = Scene::new();
    let teal = Color::from_hex(0x4195a4);
    scene.fog = Some(Fog::new(teal, 1., 20.).into());
    scene.background = Some(Background::Node(
        normal_world_geometry()
            .y()
            .mix(teal, Color::from_hex(0x0066ff)),
    ));

    let sun = DirectionalLight::new(Color::from_hex(0xffe499), 2.);
    {
        let mut object = sun.borrow_mut();
        object.position.set(7., 5., 7.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        if let ShadowCamera::Orthographic(camera) = &mut shadow.camera {
            camera.zoom = 1.5;
        }
        shadow.map_size.set(1024., 1024.);
        shadow.bias = -0.0001;
    }
    scene.add(&sun);
    let back = DirectionalLight::new(Color::from_hex(0x0487e2), 0.5);
    back.borrow_mut().position.set(7., -5., 7.);
    scene.add(&back);

    let textures = three_rs::testing::three_js_dir().join("examples/textures/floors");
    let loader = TextureLoader::new();
    let diffuse = loader
        .load(textures.join("FloorsCheckerboard_S_Diffuse.jpg"))
        .unwrap();
    diffuse.set_color_space(ColorSpace::Srgb);
    let normal = loader
        .load(textures.join("FloorsCheckerboard_S_Normal.jpg"))
        .unwrap();
    for map in [&diffuse, &normal] {
        map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
        map.set_repeat(15., 15.);
    }
    let (first, effector1) = uniform_settable(Type::F32, vec![-0.2]);
    let (second, effector2) = uniform_settable(Type::F32, vec![-0.2]);
    let tree = tree_mesh(first, second);
    scene.add(&tree);

    let floor_uv = uv().mul(15.);
    let normal_offset = texture_uv(&normal, floor_uv.clone())
        .xy()
        .mul(2.)
        .sub(1.)
        .mul(0.02);
    let mut options = ReflectorParameters::default();
    options.resolution_scale = 0.2;
    let mut reflection = reflector(options);
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    reflection.uv_node = reflection.uv_node.add(normal_offset);
    scene.add(&reflection.target());
    let mut floor = MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
    floor.color_node = Some(texture_uv(&diffuse, floor_uv));
    floor.emissive_node = Some(reflection.node().mul(0.25));
    floor.normal_map = Some(normal);
    floor.normal_scale.set(0.2, -0.2);
    let floor = Mesh::new(Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)), floor);
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::AcesFilmic;

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 10.;
    controls.max_polar_angle = FRAC_PI_2;
    controls.enable_damping = true;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = 1.;
    controls.target.set(0., 1., 0.);
    controls.update(&mut camera, None);

    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    scene_pass.texture_node("output");
    let direction = scene_pass
        .linear_depth_node("depth")
        .remap_clamp(0.3, 0.7, 0., 1.);
    let blur_pass = gaussian_blur(
        &scene_pass.texture(),
        Some(direction),
        4,
        GaussianBlurOptions::default(),
    );
    let vignette = distance(screen_uv(), float(0.5))
        .mul(1.25)
        .saturate()
        .one_minus()
        .sub(0.2);
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node = Some(blend_overlay(blur_pass.node(), vignette));
    App {
        renderer,
        scene,
        camera,
        controls,
        reflection,
        tree,
        effectors: [effector1, effector2],
        scene_pass,
        blur_pass,
        render_pipeline,
        timer: Timer::new(),
    }
}

/// TWEEN.Sinusoidal.InOut. A repeated tween holds the end value during
/// its delay and restarts from the original value on the next cycle.
fn tween(elapsed: f64, delay: f64) -> f64 {
    if elapsed < delay {
        return -0.2;
    }
    let phase = (elapsed - delay) % (3. + delay);
    let t = if phase == 0. && elapsed > delay {
        1.
    } else {
        (phase / 3.).min(1.)
    };
    -0.2 + 1.4 * (1. - (PI * t).cos()) * 0.5
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera.borrow_mut(), None);
    let elapsed = app.timer.update().get_elapsed();
    app.effectors[0].set(vec![tween(elapsed, 0.8)]);
    app.effectors[1].set(vec![tween(elapsed, 0.)]);
    app.blur_pass.render(&mut app.renderer);
    app.render_pipeline.render(&mut app.renderer);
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
        .unwrap_or_else(|| "target/webgpu_reflection.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
