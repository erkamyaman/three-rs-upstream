//! Three's webgpu_compute_cloth.html. One GPU pass computes spring forces.
//! The second sums incident springs, gravity, wind and a moving collider
//! before advancing the free vertices. Both mesh views use that same buffer.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::{BufferAttribute, TypedArray};
use three_rs::geometries::icosahedron_geometry;
use three_rs::loaders::UltraHdrLoader;
use three_rs::materials::Side;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    attribute, float, if_then, instance_index, instanced_array, loop_options,
    normal_world_geometry, storage_data, storage_f32, time, to_var, to_varying,
    transform_normal_to_view, tri_noise_3d, uint, uniform_settable, uniform_value, StorageArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{
    plane_geometry, Background, BufferGeometry, Color, Line, LineBasicNodeMaterial, Mesh,
    MeshBasicNodeMaterial, MeshPhysicalNodeMaterial, MeshStandardNodeMaterial, ObjectRef,
    PerspectiveCamera, Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const N: u32 = 30;
const RADIUS: f64 = 0.15;
pub const STEP: f64 = 1. / 360.;

pub struct App {
    pub renderer: Renderer,
    pub controls: OrbitControls,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub cloth: ObjectRef,
    pub sphere: ObjectRef,
    pub wire: [ObjectRef; 2],
    pub wireframe: bool,
    pub show_sphere: bool,
    pub simulation: Simulation,
    pub timestamp: f64,
    timer: Timer,
    remainder: f64,
}

pub struct Simulation {
    pub positions: StorageArray,
    pub springs: StorageArray,
    pub stiffness: SettableValue,
    pub wind: SettableValue,
    sphere_position: SettableValue,
    sphere_enabled: SettableValue,
    forces: ComputeFlow,
    advance: ComputeFlow,
}

fn id(x: u32, y: u32) -> u32 {
    x * (N + 1) + y
}

/// Vertex -> incident spring lists are contiguous in one storage buffer.
/// Top-row pins have no list, but still anchor their neighbors' springs.
fn setup() -> Simulation {
    let n = (N + 1).pow(2) as usize;
    let mut positions = Vec::with_capacity(n * 3);
    let mut neighbors = vec![Vec::<u32>::new(); n];
    let mut endpoints = Vec::new();
    let mut lengths = Vec::new();
    let step = 1. / N as f64;
    for x in 0..=N {
        for y in 0..=N {
            positions.extend([
                (x as f64 * step - 0.5) as f32,
                0.5,
                (y as f64 * step) as f32,
            ]);
            let a = id(x, y);
            let mut connect = |xx, yy| {
                let b = id(xx, yy);
                let spring = lengths.len() as u32;
                neighbors[a as usize].push(spring);
                neighbors[b as usize].push(spring);
                endpoints.extend([a, b]);
                lengths.push((step * (x.abs_diff(xx) as f64).hypot(y.abs_diff(yy) as f64)) as f32);
            };
            if x > 0 {
                connect(x - 1, y);
            }
            if y > 0 {
                connect(x, y - 1);
            }
            if x > 0 && y > 0 {
                connect(x - 1, y - 1);
            }
            if x > 0 && y < N {
                connect(x - 1, y + 1);
            }
        }
    }
    let mut params = Vec::with_capacity(n * 3);
    let mut lists = Vec::new();
    for (v, mut incident) in neighbors.into_iter().enumerate() {
        let fixed = (v as u32).is_multiple_of(5 * (N + 1));
        if fixed {
            params.extend([1, 0, 0]);
        } else {
            params.extend([0, incident.len() as u32, lists.len() as u32]);
            lists.append(&mut incident);
        }
    }
    let positions = storage_f32(&positions, Type::Vec3);
    let velocities = instanced_array(n, Type::Vec3);
    let springs = storage_data(&endpoints, Type::UVec2);
    let rest = storage_f32(&lengths, Type::F32);
    let forces = instanced_array(lengths.len(), Type::Vec3);
    let params = storage_data(&params, Type::UVec3);
    let lists = storage_data(&lists, Type::U32);
    let (k, stiffness) = uniform_settable(Type::F32, vec![0.2]);
    let (wind_speed, wind) = uniform_settable(Type::F32, vec![1.]);
    let (center, sphere_position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let (collide, sphere_enabled) = uniform_settable(Type::F32, vec![1.]);

    let i = instance_index();
    let edge = springs.element(i.clone());
    let delta = to_var(
        None,
        positions.element(edge.y()).sub(positions.element(edge.x())),
    );
    let distance = to_var(None, delta.length().max(1e-6));
    let force = distance
        .sub(rest.element(i.clone()))
        .mul(k)
        .mul(delta.clone())
        .mul(0.5)
        .div(distance.clone());
    let spring_pass = ComputeFlow::new(
        vec![delta, distance, forces.element(i.clone()).assign(force)],
        lengths.len(),
    );

    let info = to_var(None, params.element(i.clone()));
    let p = to_var(None, positions.element(i.clone()));
    let f = to_var(None, velocities.element(i.clone()));
    let each = loop_options(
        "ptr",
        Type::U32,
        info.z(),
        info.z().add(info.y()),
        "<",
        |ptr| {
            let index = to_var(None, lists.element(ptr));
            let sign = springs
                .element(index.clone())
                .x()
                .equal(i.clone())
                .select(float(1.), float(-1.));
            let update = f.add_assign(forces.element(index.clone()).mul(sign));
            vec![index, update]
        },
    );
    let gust = tri_noise_3d(p.clone(), float(1.), time())
        .sub(0.2)
        .mul(0.0001)
        .mul(wind_speed);
    let relative = to_var(None, p.add(f.clone()).sub(center));
    let d = to_var(None, relative.length());
    // A point at the exact center has no radial direction. Keep even
    // that degenerate case finite, including when collisions are off.
    let push = float(RADIUS)
        .sub(d.clone())
        .max(0.)
        .mul(relative.clone())
        .div(d.max(1e-8))
        .mul(collide);
    let free = if_then(
        info.x().equal(uint(0)),
        vec![
            p,
            f.clone(),
            f.mul_assign(0.99),
            each,
            f.y().sub_assign(0.00005),
            f.z().sub_assign(gust),
            relative,
            d,
            f.add_assign(push),
            velocities.element(i.clone()).assign(f.clone()),
            positions.element(i).add_assign(f),
        ],
    );
    let advance = ComputeFlow::new(vec![info, free], n);
    Simulation {
        positions,
        springs,
        stiffness,
        wind,
        sphere_position,
        sphere_enabled,
        forces: spring_pass,
        advance,
    }
}

impl Simulation {
    pub fn step(&self, renderer: &mut Renderer, center: Vector3, enabled: bool) {
        self.sphere_position.set(center.to_array().to_vec());
        self.sphere_enabled.set(vec![if enabled { 1. } else { 0. }]);
        renderer.compute(&self.forces).unwrap();
        renderer.compute(&self.advance).unwrap();
    }
}

fn wireframe(sim: &Simulation) -> [ObjectRef; 2] {
    let mut marker = MeshBasicNodeMaterial::sprite();
    marker.position_node = Some(sim.positions.element(instance_index()));
    let vertices = Mesh::new(Rc::new(plane_geometry(0.01, 0.01, 1, 1)), marker);
    vertices.borrow_mut().mesh_mut().unwrap().count = Some(sim.positions.count());
    vertices.borrow_mut().frustum_culled = false;
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vec![0.; 6], 3));
    geometry.set_attribute(
        "vertexIndex",
        BufferAttribute::from_typed(TypedArray::U32(vec![0, 1]), 1, false),
    );
    geometry.instance_count = Some(sim.springs.count());
    let mut line = LineBasicNodeMaterial::line(Color::from_hex(0xffffff));
    let edge = sim.springs.element(instance_index());
    let vertex = attribute("vertexIndex", Type::U32)
        .equal(uint(0))
        .select(edge.x(), edge.y());
    line.position_node = Some(sim.positions.element(vertex));
    let links = Line::new(Rc::new(geometry), line);
    links.borrow_mut().frustum_culled = false;
    [vertices, links]
}

fn surface(sim: &Simulation) -> ObjectRef {
    // Rendering uses one vertex per cell (the center of four simulation
    // vertices). Finite differences give a new normal on every frame.
    let count = (N * N) as usize;
    let mut ids = vec![0u32; count * 4];
    let mut indices = Vec::new();
    for x in 0..N {
        for y in 0..N {
            let index = y * N + x;
            let a = id(x, y);
            let offset = 4 * index as usize;
            ids[offset..offset + 4].copy_from_slice(&[a, a + N + 1, a + 1, a + N + 2]);
            if x > 0 && y > 0 {
                indices.extend([
                    index,
                    index - 1,
                    index - N - 1,
                    index,
                    index - N - 1,
                    index - N,
                ]);
            }
        }
    }
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vec![0.; count * 3], 3));
    geometry.set_attribute(
        "vertexIds",
        BufferAttribute::from_typed(TypedArray::U32(ids), 4, false),
    );
    geometry.set_index(&indices);
    let mut mat = MeshPhysicalNodeMaterial::physical(Color::from_hex(0x204080), 1., 0.);
    mat.transparent = true;
    mat.opacity = 0.85;
    mat.side = Side::Double;
    mat.sheen = 1.;
    mat.sheen_roughness = 0.5;
    mat.sheen_color = Color::from_hex(0xffffff);
    let vertices = attribute("vertexIds", Type::UVec4);
    let [a, b, c, d] = [vertices.x(), vertices.y(), vertices.z(), vertices.w()]
        .map(|index| to_var(None, sim.positions.element(index)));
    let tangent = b.add(d.clone()).sub(a.add(c.clone())).normalize();
    let bitangent = c.add(d.clone()).sub(a.add(b.clone())).normalize();
    mat.normal_node = Some(to_varying(
        None,
        transform_normal_to_view(tangent.cross(bitangent)),
    ));
    mat.position_node = Some(a.add(b).add(c).add(d).mul(0.25));
    let mesh = Mesh::new(Rc::new(geometry), mat);
    mesh.borrow_mut().frustum_culled = false;
    mesh
}

pub fn init() -> App {
    let timer = Timer::new();
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.01, 10.);
    camera.node.borrow_mut().position.set(-1.6, -0.1, -1.6);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 3.;
    controls.target.set(0., -0.1, 0.);
    controls.update(&mut camera, None);
    let mut scene = Scene::new();
    let map = UltraHdrLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures/equirectangular/royal_esplanade_2k.hdr.jpg"),
        )
        .unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&map);
    environment.update(&mut renderer).unwrap();
    scene.background = Some(Background::Node(
        environment.sample(normal_world_geometry(), uniform_value(Type::F32, vec![0.5])),
    ));
    scene.environment = Some(environment.handle());

    let simulation = setup();
    let wire = wireframe(&simulation);
    for object in &wire {
        scene.add(object);
    }
    let sphere = Mesh::new(
        Rc::new(icosahedron_geometry(RADIUS * 0.95, 4)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.),
    );
    scene.add(&sphere);
    let cloth = surface(&simulation);
    scene.add(&cloth);
    App {
        renderer,
        camera,
        controls,
        scene,
        simulation,
        wire,
        sphere,
        cloth,
        show_sphere: true,
        wireframe: false,
        timer,
        timestamp: 0.,
        remainder: 0.,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.sphere.borrow_mut().visible = app.show_sphere;
    app.cloth.borrow_mut().visible = !app.wireframe;
    for object in &app.wire {
        object.borrow_mut().visible = app.wireframe;
    }
    app.remainder += app.timer.get_delta().min(1. / 60.);
    while app.remainder >= STEP {
        app.timestamp += STEP;
        app.remainder -= STEP;
        let center = Vector3::new(
            (app.timestamp * 2.1).sin() * 0.1,
            0.,
            (app.timestamp * 0.8).sin(),
        );
        app.sphere.borrow_mut().position = center;
        app.simulation
            .step(&mut app.renderer, center, app.show_sphere);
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
        .unwrap_or_else(|| "target/webgpu_compute_cloth.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
