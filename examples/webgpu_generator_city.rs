//! Port of webgpu_generator_city.html. Probes bake one row per frame:
//! first the direct light on the tower proxies, then one indirect bounce.
use std::{cell::RefCell, f64::consts::FRAC_PI_2, rc::Rc};
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::addons::light_probe_grid::LightProbeGrid;
use three_rs::addons::objects::SkyMesh;
use three_rs::core::BufferAttribute;
use three_rs::math::Box3;
use three_rs::nodes::display::{bloom, BloomNode};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::to_varying;
use three_rs::{
    box_geometry, pass, plane_geometry, Color, DirectionalLight, Group, Matrix4, Mesh,
    MeshStandardNodeMaterial, ObjectRef, PassNode, PerspectiveCamera, Quaternion, RenderPipeline,
    Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};
#[path = "generator_city/cars.rs"]
mod cars;
mod facade {
    include!("generator_city/facade.rs");
}
#[path = "generator_city/finishes.rs"]
mod finishes;
#[path = "generator_city/layout.rs"]
mod layout;
#[path = "generator_city/parts.rs"]
mod parts;
#[path = "generator_city/people.rs"]
mod people;
#[path = "generator_city/props.rs"]
mod props;
pub mod skyscraper {
    include!("generator_city/skyscraper.rs");
}
#[path = "generator_city/street.rs"]
mod street;
use layout::{Layout, CITY_D, CITY_W, STREET};
use parts::instances;

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const FLOOR_W: f64 = CITY_W + 2. * STREET;
const FLOOR_D: f64 = CITY_D + 2. * STREET;
const GRID: [u32; 3] = [10, 7, 8];

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: FirstPersonControls,
    pub scene: Rc<RefCell<Scene>>,
    pub scene_pass: PassNode,
    pub bloom_pass: BloomNode,
    pub render_pipeline: RenderPipeline,
    pub city: ObjectRef,
    pub proxy: ObjectRef,
    pub sky: SkyMesh,
    pub sun_light: ObjectRef,
    pub probes: LightProbeGrid,
    pub next_probe: u32,
    pub bounce: u32,
    helper: Option<ObjectRef>,
    previous: Option<LightProbeGrid>,
    environment: Option<PmremEnvironment>,
    timer: Timer,
}

fn furniture(l: &Layout) -> ObjectRef {
    let group = Group::new();
    let lamps = instances(props::streetlight(), finishes::streetlight(), &l.lights);
    lamps.borrow_mut().receive_shadow = false;
    group.add(&lamps);
    group.add(&instances(
        props::trafficlight(),
        finishes::trafficlight(),
        &l.signals,
    ));
    group.add(&instances(props::trashcan(), finishes::trashcan(), &l.cans));
    group.add(&instances(props::bench(), finishes::bench(), &l.benches));
    group.add(&instances(
        props::hydrant(),
        finishes::hydrant(),
        &l.hydrants,
    ));
    group.add(&instances(
        props::street_tree(),
        finishes::street_tree(),
        &l.trees,
    ));
    let material = finishes::person();
    for (walk, pose) in [true, false].into_iter().zip(people::buckets(&l.people)) {
        let mut g = people::geometry(walk);
        g.set_attribute("personSeed", BufferAttribute::new_instanced(pose.seeds, 1));
        group.add(&instances(g, material.clone(), &pose.matrices));
    }
    for bucket in cars::buckets(&l.cars) {
        let mut g = cars::geometry(bucket.model);
        g.set_attribute(
            "paintColor",
            BufferAttribute::new_instanced(bucket.colors, 3),
        );
        group.add(&instances(
            g,
            finishes::car(bucket.model == cars::Model::Suv),
            &bucket.poses,
        ));
    }
    group
}

fn build_city(seed: u32) -> (ObjectRef, ObjectRef) {
    let layout = Layout::new(seed);
    let group = Group::new();
    let base = street::building_color(seed);
    let material = facade::material(to_varying(None, base.clone()));
    let mut proxies = Vec::with_capacity(layout.towers.len());
    for &(tower, p) in &layout.towers {
        let mesh = Mesh::new(Rc::new(tower.geometry()), material.clone());
        {
            let mut object = mesh.borrow_mut();
            object.position = p;
            object.cast_shadow = true;
            object.receive_shadow = true;
        }
        group.add(&mesh);
        let mut m = Matrix4::default();
        m.make_scale(tower.width, tower.height, tower.depth)
            .set_position(p.x, p.y + tower.height / 2., p.z);
        proxies.push(m);
    }
    for curb in [false, true] {
        let paving = instances(street::sidewalk(curb), street::paving(curb), &layout.slabs);
        paving.borrow_mut().cast_shadow = false;
        group.add(&paving);
    }
    group.add(&furniture(&layout));
    let mut proxy_material =
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0.4, 0.4);
    proxy_material.color_node = Some(base);
    let proxy = instances(box_geometry(1., 1., 1., 1, 1, 1), proxy_material, &proxies);
    proxy.borrow_mut().visible = false;
    (group, proxy)
}

pub fn init() -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.13;
    renderer.shadow_map_enabled = true;
    let mut scene = Scene::new();
    scene.environment_intensity = 0.05;
    let sky = SkyMesh::new();
    sky.mesh.borrow_mut().scale.set_scalar(10000.);
    sky.turbidity.set(vec![8.]);
    sky.rayleigh.set(vec![3.]);
    sky.mie_coefficient.set(vec![0.008]);
    sky.mie_directional_g.set(vec![0.88]);
    let camera = PerspectiveCamera::new(55., INNER_WIDTH / INNER_HEIGHT, 1., 20000.);
    camera.node.borrow_mut().position.set(-35., 55., -100.);
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 15.;
    controls.look_speed = 0.2;
    controls.look_at(&camera.node, &Vector3::new(35., 55., 0.));
    let mut floor = plane_geometry(FLOOR_W, FLOOR_D, 1, 1);
    floor.rotate_x(-FRAC_PI_2);
    let ground = Mesh::new(Rc::new(floor), street::road());
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);
    let sun_light = DirectionalLight::new(Color::from_hex(0xffffff), 1.);
    {
        let mut light = sun_light.borrow_mut();
        light.cast_shadow = true;
        let shadow = light.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(4096., 4096.);
        shadow.normal_bias = 0.05;
    }
    scene.add(&sun_light);
    scene.add(&sky.mesh);
    let (city, proxy) = build_city(94);
    scene.add(&city);
    scene.add(&proxy);
    let probes = LightProbeGrid::new(
        Vector3::new(0., 61., 0.),
        Vector3::new(240., 120., 170.),
        GRID,
        0.,
    );
    scene.add(&probes.light);
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let color = scene_pass.texture_node("output");
    let mut glow = bloom(color.clone());
    glow.strength.set(vec![0.05]);
    glow.set_resolution_scale(0.25);
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node = Some(color.add(glow.node()));
    let mut app = App {
        renderer,
        camera,
        scene,
        controls,
        scene_pass,
        bloom_pass: glow,
        render_pipeline,
        city,
        proxy,
        probes,
        sun_light,
        sky,
        next_probe: 0,
        bounce: 0,
        helper: None,
        previous: None,
        environment: None,
        timer: Timer::new(),
    };
    app.update_sun(6.4);
    app
}

impl App {
    fn reset_probes(&mut self) {
        self.next_probe = 0;
        self.bounce = 0;
        self.previous = None;
    }
    pub fn set_gi(&mut self, visible: bool) {
        self.probes.light.borrow_mut().visible = visible;
    }
    pub fn show_probes(&mut self, visible: bool) {
        if self.helper.is_none() {
            let helper = self.probes.helper(3.);
            self.scene.borrow().add(&helper);
            self.helper = Some(helper);
        }
        self.helper.as_ref().unwrap().borrow_mut().visible = visible;
    }
    pub fn generate(&mut self, seed: u32) {
        let (city, proxy) = build_city(seed);
        {
            let scene = self.scene.borrow();
            scene.remove(&self.city);
            scene.remove(&self.proxy);
            scene.add(&city);
            scene.add(&proxy);
        }
        self.city = city;
        self.proxy = proxy;
        self.reset_probes();
    }
    pub fn update_sun(&mut self, hour: f64) {
        let u = (hour - 12.) / 6.;
        let elevation = (1. - u * u).max(0.) * 72.;
        let azimuth = 90. - u * 55.;
        let mut sun = Vector3::default();
        sun.set_from_spherical_coords(1., (90. - elevation).to_radians(), azimuth.to_radians());
        self.sky.sun_position.set(sun.to_array().to_vec());
        let transmission = elevation.to_radians().sin().max(0.).sqrt();
        let mut position = sun;
        position.multiply_scalar(600.);
        let mut transform = Matrix4::identity();
        transform.look_at(&position, &Vector3::default(), &Vector3::new(0., 1., 0.));
        let mut inverse = Quaternion::default();
        inverse.set_from_rotation_matrix(&transform).invert();
        let mut fit = Box3::default();
        for x in [-FLOOR_W / 2., FLOOR_W / 2.] {
            for y in [0., 160.] {
                for z in [-FLOOR_D / 2., FLOOR_D / 2.] {
                    fit.expand_by_point(
                        Vector3::new(x, y, z)
                            .sub(&position)
                            .apply_quaternion(&inverse),
                    );
                }
            }
        }
        {
            let mut object = self.sun_light.borrow_mut();
            object.position = position;
            let light = object.light_mut().unwrap();
            light.light.color = Color::from_hex(0xffb072);
            light
                .light
                .color
                .lerp(&Color::from_hex(0xfff4e8), transmission);
            light.light.intensity = 100. * transmission;
            let shadow = &mut light.shadow.as_mut().unwrap().camera;
            shadow.set_bounds(
                fit.min.x - 2.,
                fit.max.x + 2.,
                fit.max.y + 2.,
                fit.min.y - 2.,
            );
            shadow.set_near(-fit.max.z - 2.);
            shadow.set_far(-fit.min.z + 2.);
            shadow.update_projection_matrix();
        }
        self.sky.show_sun_disc.set(vec![0.]);
        let mut sky_scene = Scene::new();
        sky_scene.add(&self.sky.mesh);
        let environment =
            PmremEnvironment::from_scene(&mut self.renderer, &mut sky_scene, 0.).unwrap();
        self.scene.borrow_mut().environment = Some(environment.handle());
        self.environment = Some(environment);
        self.sky.show_sun_disc.set(vec![1.]);
        self.scene.borrow().add(&self.sky.mesh);
        self.reset_probes();
    }
    fn update_probes(&mut self) {
        let total = GRID.iter().product::<u32>();
        if self.next_probe == total {
            return;
        }
        if self.bounce == 1 && self.next_probe == 0 {
            self.previous = Some(self.probes.snapshot(&mut self.renderer).unwrap());
        }
        let mut scene = self.scene.borrow_mut();
        if let Some(grid) = &self.previous {
            scene.add(&grid.light);
        }
        let helper = self.helper.as_ref().filter(|node| node.borrow().visible);
        if let Some(node) = helper {
            node.borrow_mut().visible = false;
        }
        self.city.borrow_mut().visible = false;
        self.proxy.borrow_mut().visible = true;
        self.sky.show_sun_disc.set(vec![0.]);
        let end = self.next_probe + GRID[0];
        let result = self.probes.bake_range(
            &mut self.renderer,
            &mut scene,
            16,
            0.1,
            20000.,
            self.next_probe..end,
        );
        self.sky.show_sun_disc.set(vec![1.]);
        self.proxy.borrow_mut().visible = false;
        self.city.borrow_mut().visible = true;
        if let Some(node) = helper {
            node.borrow_mut().visible = true;
        }
        if let Some(grid) = &self.previous {
            scene.remove(&grid.light);
        }
        result.unwrap();
        self.next_probe = end;
        if end == total && self.bounce == 0 {
            self.next_probe = 0;
            self.bounce = 1;
        }
    }
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.borrow().node, delta);
    app.update_probes();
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
        .unwrap_or_else(|| "target/webgpu_generator_city.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
