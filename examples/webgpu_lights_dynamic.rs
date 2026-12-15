//! Three.js `webgpu_lights_dynamic`. Add and remove moving point lights
//! without recompiling the 100 Standard meshes when the light count changes.
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::dynamic_lighting::DynamicPointLights;
use three_rs::geometries::{
    box_geometry, cone_geometry, cylinder_geometry_full, plane_geometry, sphere_geometry,
    torus_geometry,
};
use three_rs::testing::DeterministicRandom;
use three_rs::{
    AmbientLight, Color, ColorSpace, Mesh, MeshBasicNodeMaterial, MeshStandardNodeMaterial,
    ObjectRef, PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene, Timer,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

struct Orbit {
    light: ObjectRef,
    angle: f64,
    radius: f64,
    speed: f64,
    base_y: f64,
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub auto_add: bool,
    next_add: f64,
    timer: Timer,
    random: DeterministicRandom,
    lights: Vec<Orbit>,
}

fn hsl(h: f64, s: f64, l: f64) -> Color {
    let mut color = Color::default();
    color.set_hsl(h, s, l, ColorSpace::LinearSrgb);
    color
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 200.);
    camera.node.borrow_mut().position.set(0., 15., 30.);
    let scene = Scene::new();
    let timer = Timer::new();
    let floor = Mesh::new(
        Rc::new(plane_geometry(120., 120., 1, 1)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0x444444), 0.8, 0.),
    );
    floor.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    scene.add(&floor);

    let shapes = [
        sphere_geometry(0.8, 128, 128),
        box_geometry(1.2, 1.2, 1.2, 64, 64, 64),
        torus_geometry(0.6, 0.25, 128, 128),
        cylinder_geometry_full(0.5, 0.5, 1.4, 128, 64, false, 0., TAU),
        cone_geometry(0.6, 1.4, 128, 64),
    ]
    .map(Rc::new);
    let mut random = DeterministicRandom::new();
    let materials: Vec<_> = (0..50)
        .map(|i| {
            let color = hsl(
                i as f64 / 50.,
                0.6 + random.next() * 0.4,
                0.35 + random.next() * 0.3,
            );
            MeshStandardNodeMaterial::standard(color, random.next(), random.next())
        })
        .collect();
    for i in 0..100 {
        let mesh = Mesh::new(shapes[i % 5].clone(), materials[i % 50].clone());
        let ring = (i / 10) as f64;
        let angle = (i % 10) as f64 / 10. * TAU + ring * 0.3;
        let radius = 6. + ring * 4.;
        mesh.borrow_mut().position.set(
            angle.cos() * radius,
            0.7 + random.next() * 2.,
            angle.sin() * radius,
        );
        mesh.borrow_mut()
            .set_rotation(random.next() * PI, random.next() * PI, 0.);
        scene.add(&mesh);
    }
    let center = Mesh::new(
        Rc::new(sphere_geometry(2., 128, 128)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0.1, 0.9),
    );
    center.borrow_mut().position.y = 2.;
    scene.add(&center);
    scene.add(&AmbientLight::new(Color::from_hex(0x404040), 0.5));

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.dynamic_point_lights = Some(DynamicPointLights::default());
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.target.set(0., 2., 0.);
    controls.update(&mut camera, None);
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        timer,
        random,
        auto_add: false,
        next_add: 0.5,
        lights: Vec::new(),
    };
    app.add_light();
    app.add_light();
    app.random.skip(5); // Inspector list IDs after the two initial lights.
    app
}

impl App {
    pub fn set_dynamic(&mut self, enabled: bool) {
        self.renderer.dynamic_point_lights = enabled.then(DynamicPointLights::default);
        self.auto_add = false;
    }

    pub fn light_count(&self) -> usize {
        self.lights.len()
    }

    pub fn add_light(&mut self) {
        let color = hsl(self.random.next(), 0.8, 0.5);
        let light = PointLight::new(color, 1000., 0.);
        let angle = self.random.next() * TAU;
        let radius = 5. + self.random.next() * 20.;
        let base_y = 1. + self.random.next() * 6.;
        let speed = 0.2 + self.random.next() * 0.8;
        light
            .borrow_mut()
            .position
            .set(angle.cos() * radius, base_y, angle.sin() * radius);
        let mut marker = MeshBasicNodeMaterial::new();
        marker.color = color;
        light.add(&Mesh::new(Rc::new(sphere_geometry(0.15, 8, 8)), marker));
        self.scene.add(&light);
        self.lights.push(Orbit {
            light,
            angle,
            radius,
            speed,
            base_y,
        });
    }

    pub fn remove_light(&mut self) {
        if let Some(orbit) = self.lights.pop() {
            self.scene.remove(&orbit.light);
        }
    }

    pub fn remove_all(&mut self) {
        for orbit in self.lights.drain(..) {
            self.scene.remove(&orbit.light);
        }
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let time = app.timer.get_elapsed();
    app.controls.update(&mut app.camera, None);
    if app.auto_add {
        while time >= app.next_add {
            app.add_light();
            app.next_add += 0.5;
        }
    } else {
        app.next_add = time + 0.5;
    }
    for orbit in &app.lights {
        let t = time * orbit.speed + orbit.angle;
        orbit.light.borrow_mut().position.set(
            t.cos() * orbit.radius,
            orbit.base_y + (t * 2.).sin() * 0.5,
            t.sin() * orbit.radius,
        );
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
        .unwrap_or_else(|| "target/webgpu_lights_dynamic.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
