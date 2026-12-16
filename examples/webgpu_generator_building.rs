//! Port of webgpu_generator_building.html. Rebuilds the whole stepped
//! tower for a new seed and refits the shadow frustum as the sun moves.
use std::{
    f64::consts::{FRAC_PI_2, PI},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::objects::SkyMesh;
use three_rs::materials::ShadowNodeMaterial;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::uniform_settable;
use three_rs::nodes::Type;
use three_rs::{
    plane_geometry, Color, DirectionalLight, Mesh, ObjectRef, PerspectiveCamera, Renderer,
    RendererParameters, Scene, ToneMapping, Vector3,
};
#[path = "generator_city/facade.rs"]
mod facade;
#[path = "generator_city/skyscraper.rs"]
pub mod skyscraper;
use skyscraper::{pick_color, Building};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub building: ObjectRef,
    pub parameters: Building,
    pub sun_light: ObjectRef,
    pub sky: SkyMesh,
    base_color: SettableValue,
    sun: Vector3,
    sky_scene: Scene,
    environment: Option<PmremEnvironment>,
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.25;
    renderer.shadow_map_enabled = true;
    let mut scene = Scene::new();
    scene.environment_intensity = 0.25;
    let sky = SkyMesh::new();
    sky.mesh.borrow_mut().scale.set_scalar(10000.);
    sky.turbidity.set(vec![8.]);
    sky.rayleigh.set(vec![3.]);
    sky.mie_coefficient.set(vec![0.008]);
    sky.mie_directional_g.set(vec![0.88]);
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 1., 20000.);
    camera.node.borrow_mut().position.set(120., 95., 155.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.target.set(0., 58., 0.);
    controls.max_polar_angle = PI * 0.495;
    controls.min_distance = 30.;
    controls.max_distance = 600.;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = 0.3;
    controls.update(&mut camera, None);

    let sun_light = DirectionalLight::new(Color::from_hex(0xffffff), 1.);
    {
        let mut light = sun_light.borrow_mut();
        light.cast_shadow = true;
        let shadow = light.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(2048., 2048.);
        shadow.bias = -0.0004;
    }
    scene.add(&sun_light);
    scene.add(sun_light.borrow().light().unwrap().target.as_ref().unwrap());
    let mut plane = plane_geometry(2000., 2000., 1, 1);
    plane.rotate_x(-FRAC_PI_2);
    let ground = Mesh::new(
        Rc::new(plane),
        ShadowNodeMaterial::shadow(Color::from_hex(0), 0.35),
    );
    ground.borrow_mut().receive_shadow = true;
    let parameters = Building::default();
    let (base, base_color) = uniform_settable(
        Type::Vec3,
        Color::from_hex(pick_color(parameters.seed))
            .to_array()
            .to_vec(),
    );
    let building = Mesh::new(Rc::new(parameters.geometry()), facade::material(base));
    building.borrow_mut().cast_shadow = true;
    building.borrow_mut().receive_shadow = true;
    let mut app = App {
        renderer,
        camera,
        scene,
        controls,
        building,
        parameters,
        sun_light,
        sky,
        base_color,
        sun: Vector3::default(),
        sky_scene: Scene::new(),
        environment: None,
    };
    app.update_sun(17.);
    app.scene.add(&ground);
    app.scene.add(&app.building);
    app
}

impl App {
    pub fn generate(&mut self, parameters: Building) {
        self.parameters = parameters;
        self.base_color.set(
            Color::from_hex(pick_color(parameters.seed))
                .to_array()
                .to_vec(),
        );
        self.building.borrow_mut().mesh_mut().unwrap().geometry = Rc::new(parameters.geometry());
        self.fit_shadow_camera();
    }
    pub fn update_sun(&mut self, hour: f64) {
        let u = (hour - 12.) / 6.;
        let elevation = (1. - u * u).max(0.) * 72.;
        let azimuth = 90. - u * 55.;
        self.sun.set_from_spherical_coords(
            1.,
            (90. - elevation).to_radians(),
            azimuth.to_radians(),
        );
        self.sky.sun_position.set(self.sun.to_array().to_vec());
        let transmission = elevation.to_radians().sin().max(0.).sqrt();
        {
            let mut light = self.sun_light.borrow_mut();
            let source = &mut light.light_mut().unwrap().light;
            source.color = Color::from_hex(0xffb072);
            source.color.lerp(&Color::from_hex(0xfff4e8), transmission);
            source.intensity = 6. * transmission;
        }
        self.sky.show_sun_disc.set(vec![0.]);
        self.sky_scene.add(&self.sky.mesh);
        let environment =
            PmremEnvironment::from_scene(&mut self.renderer, &mut self.sky_scene, 0.).unwrap();
        self.scene.environment = Some(environment.handle());
        self.environment = Some(environment);
        self.sky.show_sun_disc.set(vec![1.]);
        self.scene.add(&self.sky.mesh);
        self.fit_shadow_camera();
    }
    fn fit_shadow_camera(&mut self) {
        let p = self.parameters;
        let tip = p.height / self.sun.y.max(0.05);
        let x = -self.sun.x * tip * 0.5;
        let z = -self.sun.z * tip * 0.5;
        let half = x.hypot(z) + p.width.hypot(p.depth) * 0.5 + 20.;
        let distance = half + p.height;
        let mut source = self.sun_light.borrow_mut();
        source.position.set(
            x + self.sun.x * distance,
            self.sun.y * distance,
            z + self.sun.z * distance,
        );
        let light = source.light_mut().unwrap();
        let target = light.target.as_ref().unwrap();
        target.borrow_mut().position.set(x, 0., z);
        target.update_matrix_world(true);
        let camera = &mut light.shadow.as_mut().unwrap().camera;
        camera.set_bounds(-half, half, half, -half);
        camera.set_near(1.);
        camera.set_far(distance * 2.);
        camera.update_projection_matrix();
    }
}
pub fn animate(app: &mut App) {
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_generator_building.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
