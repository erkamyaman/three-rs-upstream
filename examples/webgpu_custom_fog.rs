//! Port of `webgpu_custom_fog.html`. A seeded, eroded height field, instanced
//! forest, altitude-dependent haze and the directional sun's baked sky fill.
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::addons::objects::SkyMesh;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    color, density_fog_factor, dpdx, dpdy, fog, mix, normal_view, normal_world, position_view,
    position_world, sign, time, to_const, tri_noise_3d, uniform_settable,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    Background, Color, DirectionalLight, MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera,
    Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};

#[path = "webgpu_custom_fog/forest.rs"]
mod forest;
#[path = "webgpu_custom_fog/terrain.rs"]
pub mod terrain;

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub terrain: ObjectRef,
    pub forest: ObjectRef,
    pub fog_base: SettableValue,
    pub fog_top: SettableValue,
    pub haze: SettableValue,
    pub cull_from: SettableValue,
    pub cull_to: SettableValue,
    pub sun_light: ObjectRef,
    pub sky: SkyMesh,
    forest_material: MeshStandardNodeMaterial,
    camera_position: SettableValue,
    sky_scene: Scene,
    environment: Option<PmremEnvironment>,
    timer: Timer,
}

fn bind(x: NodeRef) -> NodeRef {
    to_const(None, x)
}

fn bump(height: NodeRef, strength: NodeRef) -> NodeRef {
    let dx = bind(dpdx(position_view()));
    let dy = dpdy(position_view());
    let r1 = bind(dy.cross(normal_view()));
    let r2 = normal_view().cross(&dx);
    let det = bind(dx.dot(&r1));
    let gradient = sign(&det).mul(dpdx(&height).mul(r1).add(dpdy(height).mul(r2)));
    det.abs()
        .mul(normal_view())
        .sub(gradient.mul(strength))
        .normalize()
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.62;
    renderer.shadow_map_enabled = true;

    let camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 1., 20000.);
    camera.node.borrow_mut().position.set(-50., 88., 230.);
    let mut scene = Scene::new();
    scene.environment_intensity = 0.16;
    let sky = SkyMesh::new();
    sky.mesh.borrow_mut().scale.set_scalar(10000.);
    sky.turbidity.set(vec![12.]);
    sky.rayleigh.set(vec![2.]);
    sky.mie_coefficient.set(vec![0.005]);
    sky.mie_directional_g.set(vec![0.88]);
    sky.show_sun_disc.set(vec![0.]);
    let sky_scene = Scene::new();
    sky_scene.add(&sky.mesh);
    let scalar = |x| uniform_settable(Type::F32, vec![x]);
    let (base, fog_base) = scalar(-20.);
    let (top, fog_top) = scalar(55.);
    let (density, haze) = scalar(0.0012);
    let noise_a = tri_noise_3d(position_world().mul(0.005), 0.2, time());
    let noise_b = tri_noise_3d(position_world().mul(0.01), 0.2, time().mul(1.2));
    let top = bind(top.add(noise_a.add(noise_b).sub(0.7).mul(22.)));
    let ground = top
        .sub(position_world().y())
        .div(top.sub(base))
        .clamp(0., 1.)
        .mul(0.98);
    let fog_area = ground
        .one_minus()
        .mul(density_fog_factor(density).one_minus())
        .one_minus();
    scene.fog_node = Some(fog(color(0xd0dee7), fog_area));
    scene.background = Some(Background::Node(mix(
        color(0xd0dee7),
        color(0xf0f5f5),
        normal_world().y().max(0.),
    )));

    let (from, cull_from) = scalar(300.);
    let (to, cull_to) = scalar(620.);
    let (position, camera_position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let forest_material = forest::material(from, to, position);
    let field = terrain::Terrain::new(1, 0.7, 1.2);
    let terrain = field.mesh();
    let forest = forest::mesh(&field, forest_material.clone());
    scene.add(&terrain);
    scene.add(&forest);

    let sun_light = DirectionalLight::new(Color::from_hex(0xffffff), 1.);
    {
        let mut light = sun_light.borrow_mut();
        light.cast_shadow = true;
        let shadow = light.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.camera.set_bounds(-420., 420., 420., -420.);
        shadow.camera.set_near(200.);
        shadow.camera.set_far(1800.);
        shadow.map_size.set(4096., 4096.);
        shadow.bias = -0.0004;
        shadow.normal_bias = 0.15;
    }
    scene.add(&sun_light);
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 20.;
    controls.look_speed = 0.2;
    controls.look_at(&camera.node, &Vector3::new(0., 5., -120.));
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        terrain,
        forest,
        fog_base,
        fog_top,
        haze,
        cull_from,
        cull_to,
        sun_light,
        sky,
        forest_material,
        camera_position,
        sky_scene,
        environment: None,
        timer: Timer::new(),
    };
    app.update_sun(11., 150.);
    app
}

impl App {
    pub fn update_sun(&mut self, elevation: f64, azimuth: f64) {
        let mut sun = Vector3::default();
        sun.set_from_spherical_coords(1., (90. - elevation).to_radians(), azimuth.to_radians());
        self.sky.sun_position.set(sun.to_array().to_vec());
        let transmission = elevation.to_radians().sin().max(0.).sqrt();
        let mut color = Color::from_hex(0xff7a2f);
        color.lerp(&Color::from_hex(0xfff2e0), transmission);
        let mut object = self.sun_light.borrow_mut();
        let light = &mut object.light_mut().unwrap().light;
        light.color = color;
        light.intensity = 11. * transmission + 0.3;
        object.position = *sun.multiply_scalar(900.);
        drop(object);
        let environment =
            PmremEnvironment::from_scene(&mut self.renderer, &mut self.sky_scene, 0.).unwrap();
        self.scene.environment = Some(environment.handle());
        self.environment = Some(environment);
    }

    pub fn regenerate(&mut self, seed: u32, erosion: f64, valley_bias: f64) {
        self.scene.remove(&self.terrain);
        self.scene.remove(&self.forest);
        let field = terrain::Terrain::new(seed, erosion, valley_bias);
        self.terrain = field.mesh();
        self.forest = forest::mesh(&field, self.forest_material.clone());
        self.scene.add(&self.terrain);
        self.scene.add(&self.forest);
    }
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.node, delta);
    app.camera_position
        .set(app.camera.node.borrow().position.to_array().to_vec());
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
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
        .unwrap_or_else(|| "target/webgpu_custom_fog.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
