//! Three's webgpu_compute_particles_fluid.html. Fixed-point mass and momentum
//! accumulate on a 64³ grid. The vertex shader reads the particles in place.
use std::collections::HashMap;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::geometries::icosahedron_geometry;
use three_rs::loaders::UltraHdrLoader;
use three_rs::math::Plane;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::attribute;
use three_rs::nodes::Type;
use three_rs::{
    Background, BufferGeometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef,
    PerspectiveCamera, Raycaster, Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector2,
    Vector3,
};
#[path = "shared/particle_fluid.rs"]
mod particle_fluid;
pub use particle_fluid::{Fluid, INITIAL_COUNT};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub controls: OrbitControls,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub environment: PmremEnvironment,
    pub fluid: Fluid,
    pub mesh: ObjectRef,
    timer: Timer,
    pointer: Vector3,
    previous: Vector3,
}

// mergeVertices on the untextured icosahedron. Weld coincident positions
// with the same smooth normal, retaining the first value and face order.
fn geometry() -> BufferGeometry {
    let source = icosahedron_geometry(0.008, 1);
    let mut mesh = BufferGeometry::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut vertices = HashMap::new();
    let p = source.position().unwrap().array();
    let n = source.normal().unwrap().array();
    for (xyz, normal) in p.as_chunks::<3>().0.iter().zip(n.as_chunks::<3>().0) {
        let key = [xyz[0], xyz[1], xyz[2], normal[0], normal[1], normal[2]]
            .map(|v| (f64::from(v) * 10000. + 0.5) as i32);
        let index = vertices.entry(key).or_insert_with(|| {
            positions.extend_from_slice(xyz);
            normals.extend_from_slice(normal);
            (positions.len() / 3 - 1) as u32
        });
        indices.push(*index);
    }
    mesh.set_attribute("position", BufferAttribute::new(positions, 3));
    mesh.set_attribute("normal", BufferAttribute::new(normals, 3));
    mesh.set_index(&indices);
    mesh
}

pub fn init() -> App {
    let timer = Timer::new();
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 1.35;
    let mut scene = Scene::new();
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.01, 10.);
    camera.node.borrow_mut().position.set(-1.3, 1.3, -1.3);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 3.;
    controls.max_polar_angle = std::f64::consts::PI * 0.35;
    let texture = UltraHdrLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures/equirectangular/royal_esplanade_2k.hdr.jpg"),
        )
        .unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&texture);
    environment.update(&mut renderer).unwrap();
    scene.background = Some(Background::Pmrem(environment.handle()));
    scene.background_blurriness = 0.5;
    scene.environment = Some(environment.handle());

    let fluid = Fluid::new();
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0x0066ff), 1., 0.);
    material.position_node = Some(attribute("position", Type::Vec3).add(fluid.position()));
    let mesh = Mesh::new(Rc::new(geometry()), material);
    mesh.borrow_mut().mesh_mut().unwrap().count = Some(INITIAL_COUNT);
    mesh.borrow_mut().position.set(-0.5, 0., -0.5);
    mesh.borrow_mut().frustum_culled = false;
    scene.add(&mesh);
    controls.update(&mut camera, None);
    App {
        renderer,
        controls,
        camera,
        scene,
        environment,
        fluid,
        mesh,
        timer,
        pointer: Vector3::ZERO,
        previous: Vector3::ZERO,
    }
}

pub fn set_particle_count(app: &mut App, count: usize) {
    app.fluid.set_count(count);
    app.mesh.borrow_mut().mesh_mut().unwrap().count = Some(app.fluid.count);
}

pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let (width, height) = app.renderer.size();
    if width <= 0. || height <= 0. || !x.is_finite() || !y.is_finite() {
        return;
    }
    app.camera.update_matrix_world();
    let mut caster = Raycaster::default();
    caster.set_from_camera(
        &Vector2::new(x / width * 2. - 1., 1. - y / height * 2.),
        &app.camera,
    );
    let ray = &mut caster.ray;
    ray.origin.x += 0.5;
    ray.origin.z += 0.5;
    app.fluid.set_pointer(ray.origin, ray.direction);
    let mut plane = Plane::default();
    plane.normal.set(0., 1., 0.);
    if let Some(point) = ray.intersect_plane(&plane) {
        app.pointer = point;
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let mut force = app.pointer;
    force
        .sub(&app.previous)
        .multiply_scalar(2.)
        .clamp_length(0., 0.3);
    app.previous = app.pointer;
    app.fluid
        .step(&mut app.renderer, app.timer.get_delta(), force);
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
        .unwrap_or_else(|| "target/webgpu_compute_particles_fluid.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
