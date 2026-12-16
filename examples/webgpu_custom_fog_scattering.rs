//! Port of `webgpu_custom_fog_scattering.html`: ten seeded tree geometries,
//! distance fog and a half-resolution blur composited with per-pixel depth.
use std::{
    cell::RefCell,
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::math::math_utils::SeededRandom;
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::materialx::mx_fractal_noise_float;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    color, density_fog_factor_with_view_z, mix, position_local, smoothstep, uniform_settable,
    vec2_join, vec3,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    pass, plane_geometry, Background, Color, DirectionalLight, FogExp2, HemisphereLight,
    InstancedMesh, Mesh, MeshBasicNodeMaterial, Object3D, PassNode, PerspectiveCamera,
    RenderPipeline, Renderer, RendererParameters, Scene, Timer, Vector3,
};

#[path = "webgpu_custom_fog_scattering/tree.rs"]
pub mod tree;

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const HAZE: u32 = 0xc6cace;

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene: Rc<RefCell<Scene>>,
    pub controls: FirstPersonControls,
    pub scene_pass: PassNode,
    pub render_pipeline: RenderPipeline,
    pub scattering: SettableValue,
    density: SettableValue,
    blurred: GaussianBlurNode,
    composite: NodeRef,
    enabled: bool,
    timer: Timer,
}

fn forest(scene: &Scene) {
    let mut bark = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 0.95, 0.);
    let grain =
        mx_fractal_noise_float(position_local().mul(vec3(35., 2., 35.)), 3, 2., 0.5, 1.).mul(0.18);
    bark.color_node = Some(color(0x302c28).mul(grain.add(0.9)).mul(smoothstep(
        0.,
        0.5,
        position_local().y(),
    )));
    let variants: Vec<_> = (0..10).map(|i| Rc::new(tree::variant(i))).collect();
    let mut placements = vec![Vec::new(); variants.len()];
    let mut random = SeededRandom::new(25);
    random.draw(); // MathUtils.seededRandom(25) resets and advances the stream.
    let mut dummy = Object3D::default();
    let spacing = 1.9;
    for i in 0..13 {
        for j in 0..12 {
            let variant = (random.draw() * variants.len() as f64) as usize;
            let x = (i as f64 - 6.5) * spacing + (random.draw() - 0.5) * spacing * 1.4;
            let z =
                j as f64 * spacing - 12. * spacing + 4.2 + (random.draw() - 0.5) * spacing * 1.4;
            dummy.position.set(x, 0., z);
            let scale = 0.7 + random.draw() * 0.65;
            dummy.set_rotation(
                (random.draw() - 0.5) * 0.08,
                random.draw() * TAU,
                (random.draw() - 0.5) * 0.08,
            );
            dummy
                .scale
                .set(scale, scale * (0.85 + random.draw() * 0.3), scale);
            dummy.update_matrix();
            placements[variant].push(dummy.matrix);
        }
    }
    for (geometry, matrices) in variants.iter().zip(placements) {
        let mesh = InstancedMesh::new(geometry.clone(), bark.clone(), matrices.len());
        for (i, matrix) in matrices.iter().enumerate() {
            mesh.borrow_mut().set_matrix_at(i, matrix);
        }
        scene.add(&mesh);
    }
    for (x, z, scale, angle, index) in [(-1.1, 4.9, 1.25, 1.1, 8), (1.5, 4., 1.1, 0.3, 5)] {
        let hero = Mesh::new(variants[index].clone(), bark.clone());
        hero.borrow_mut().position.set(x, 0., z);
        hero.borrow_mut().set_rotation(0., angle, 0.);
        hero.borrow_mut().scale.set_scalar(scale);
        scene.add(&hero);
    }
    let mut geometry = plane_geometry(600., 600., 1, 1);
    geometry.rotate_x(-FRAC_PI_2);
    let mut ground = MeshBasicNodeMaterial::new();
    ground.color = Color::from_hex(0);
    scene.add(&Mesh::new(Rc::new(geometry), ground));
}

pub fn init() -> App {
    let camera = PerspectiveCamera::new(55., INNER_WIDTH / INNER_HEIGHT, 0.1, 120.);
    camera.node.borrow_mut().position.set(0.4, 1.7, 9.);
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(HAZE)));
    scene.add(&HemisphereLight::new(
        Color::from_hex(0xdce6ed),
        Color::from_hex(0x292521),
        1.5,
    ));
    let sky = DirectionalLight::new(Color::from_hex(0xdce6ed), 2.);
    sky.borrow_mut().position.set(-3., 8., 5.);
    scene.add(&sky);
    forest(&scene);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 2.;
    controls.look_speed = 0.2;
    controls.look_at(&camera.node, &Vector3::new(-0.2, 1.7, -8.));
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let (density_node, density) = uniform_settable(Type::F32, vec![0.11]);
    let (strength, scattering) = uniform_settable(Type::F32, vec![2.]);
    let mut options = GaussianBlurOptions::default();
    options.resolution_scale = 0.5;
    let blurred = gaussian_blur(
        &scene_pass.texture(),
        Some(vec2_join(vec![strength.clone(), strength])),
        4,
        options,
    );
    let factor = density_fog_factor_with_view_z(density_node, scene_pass.view_z_node("depth"));
    let composite = mix(scene_pass.texture_node("output"), blurred.node(), factor);
    let mut app = App {
        renderer,
        camera,
        scene,
        controls,
        scene_pass,
        render_pipeline: RenderPipeline::new(),
        scattering,
        density,
        blurred,
        composite,
        enabled: true,
        timer: Timer::new(),
    };
    app.set_density(0.11);
    app.set_enabled(true);
    app
}

impl App {
    pub fn set_density(&mut self, density: f64) {
        self.scene.borrow_mut().fog = Some(FogExp2::new(Color::from_hex(HAZE), density).into());
        self.density.set(vec![density]);
        let mut camera = self.camera.borrow_mut();
        camera.far = 120_f64.min((-0.001_f64.ln()).sqrt() / density);
        camera.update_projection_matrix();
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.render_pipeline.output_node = Some(if enabled {
            self.composite.clone()
        } else {
            self.scene_pass.texture_node("output")
        });
    }
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.borrow().node, delta);
    if app.enabled {
        app.blurred.render(&mut app.renderer);
    }
    app.render_pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}
pub fn controls(_: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_custom_fog_scattering.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
