//! Three's webgpu_compute_water.html. Two 128² GPU height fields swap after
//! each wave step. The rendered normals and 100 ducks sample the same field.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::simplex_noise::SimplexNoise;
use three_rs::core::IndirectStorageBufferAttribute;
use three_rs::geometries::torus_geometry;
use three_rs::loaders::{GltfLoader, HdrLoader};
use three_rs::materials::Side;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    float, if_then, instance_index, normal_world_geometry, position_local, storage_f32, to_var,
    to_varying, transform_normal_to_view, uint, uniform_settable, uniform_value, vec2_join,
    vec3_join, vec4_join, vertex_index, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::testing::{three_js_dir, DeterministicRandom};
use three_rs::{
    plane_geometry, Background, Color, DirectionalLight, InstancedMesh, Mesh,
    MeshBasicNodeMaterial, MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Raycaster,
    Renderer, RendererParameters, Scene, ToneMapping, Vector2, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const WIDTH: u32 = 128;
const SIZE: usize = (WIDTH * WIDTH) as usize;
const BOUNDS: f64 = 6.;
const LIMIT: f64 = BOUNDS / 2. - 0.2;
pub const DUCKS: usize = 100;

pub struct App {
    pub renderer: Renderer,
    pub controls: OrbitControls,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub water: ObjectRef,
    pub border: ObjectRef,
    pub ducks: ObjectRef,
    pub pool: Pool,
    pub speed: u32,
    pub ducks_enabled: bool,
    frame: u32,
    plane: ObjectRef,
    pointer: Vector2,
    pressed: bool,
    first: bool,
    origin: Option<Vector2>,
}

pub struct Pool {
    pub heights: [StorageArray; 2],
    pub previous: StorageArray,
    pub instances: StorageArray,
    pub viscosity: SettableValue,
    pub mouse_size: SettableValue,
    pub mouse_depth: SettableValue,
    pub mouse_position: SettableValue,
    pub mouse_speed: SettableValue,
    current: usize,
    a_active: SettableValue,
    selector: NodeRef,
    update: [ComputeFlow; 2],
    move_ducks: ComputeFlow,
}

fn noise(simplex: &SimplexNoise, x: f64, y: f64) -> f32 {
    let mut amplitude = 0.1;
    let mut frequency = 0.025;
    let mut value = 0.;
    for i in 0..15 {
        value += amplitude * simplex.noise(x * frequency, y * frequency);
        amplitude *= 0.53 + 0.025 * i as f64;
        frequency *= 1.25;
    }
    value as f32
}

// Clamp each neighbor to the nearest cell on that row or column. Subtract
// only after bounding the unsigned coordinate to avoid wrapping at zero.
fn neighbors(index: NodeRef) -> [NodeRef; 4] {
    let x = index.modulo(uint(WIDTH));
    let y = index.div(uint(WIDTH));
    let before = |i: &NodeRef| i.max(uint(1)).sub(uint(1));
    let after = |i: &NodeRef| i.add(uint(1)).min(uint(WIDTH - 1));
    [
        after(&y).mul(uint(WIDTH)).add(x.clone()),
        before(&y).mul(uint(WIDTH)).add(x.clone()),
        y.mul(uint(WIDTH)).add(after(&x)),
        y.mul(uint(WIDTH)).add(before(&x)),
    ]
}

fn sample(heights: &[StorageArray; 2], a: &NodeRef, index: NodeRef) -> NodeRef {
    a.select(heights[0].element(index.clone()), heights[1].element(index))
}

fn slope(heights: &[StorageArray; 2], a: &NodeRef, index: NodeRef) -> [NodeRef; 2] {
    let [n, s, e, w] = neighbors(index).map(|i| sample(heights, a, i));
    let k = WIDTH as f64 / BOUNDS;
    [w.sub(e).mul(k), s.sub(n).mul(k)]
}

fn duck_pass(heights: &[StorageArray; 2], a: &NodeRef, ducks: &StorageArray) -> ComputeFlow {
    // DuckStruct has a vec3 at offset 0 and a vec2 at offset 16. Access
    // its eight floats as two aligned vec4s in both render and compute.
    let i = instance_index().mul(uint(2));
    let p = to_var(None, ducks.element(i.clone()).xyz());
    let v = to_var(None, ducks.element(i.add(uint(1))).xy());
    let coord = |axis: NodeRef| {
        axis.div(BOUNDS)
            .add(0.5)
            .mul(WIDTH as f64)
            .floor()
            .clamp(0., (WIDTH - 1) as f64)
            .to_uint()
    };
    let cell = to_var(None, coord(p.z()).mul(uint(WIDTH)).add(coord(p.x())));
    let y = sample(heights, a, cell.clone()).sub(0.04);
    let [dx, dz] = slope(heights, a, cell.clone());
    let bounce = |axis: NodeRef, speed: NodeRef| {
        if_then(
            axis.abs().greater_than(LIMIT),
            vec![
                axis.assign(axis.clamp(-LIMIT, LIMIT)),
                speed.mul_assign(-0.4),
            ],
        )
    };
    let position = vec4_join(vec![p.clone(), float(0.)]);
    let velocity = vec4_join(vec![v.clone(), float(0.), float(0.)]);
    ComputeFlow::new(
        vec![
            p.clone(),
            v.clone(),
            cell,
            p.y().add_assign(y.sub(p.y()).mul(0.98)),
            v.mul_assign(0.92),
            v.add_assign(vec2_join(vec![dx, dz]).mul(0.015)),
            p.x().add_assign(v.x()),
            p.z().add_assign(v.y()),
            bounce(p.x(), v.x()),
            bounce(p.z(), v.y()),
            ducks.element(i.clone()).assign(position),
            ducks.element(i.add(uint(1))).assign(velocity),
        ],
        DUCKS,
    )
}

impl Pool {
    pub fn new(seed: &[f32], instances: &[f32]) -> Self {
        assert_eq!(seed.len(), SIZE);
        assert_eq!(instances.len(), DUCKS * 8);
        let heights = [storage_f32(seed, Type::F32), storage_f32(seed, Type::F32)];
        let previous = storage_f32(seed, Type::F32);
        let instances = storage_f32(instances, Type::Vec4);
        let (damping, viscosity) = uniform_settable(Type::F32, vec![0.96]);
        let (radius, mouse_size) = uniform_settable(Type::F32, vec![0.12]);
        let (depth, mouse_depth) = uniform_settable(Type::F32, vec![0.5]);
        let (position, mouse_position) = uniform_settable(Type::Vec2, vec![0.; 2]);
        let (speed, mouse_speed) = uniform_settable(Type::Vec2, vec![0.; 2]);
        let (read_a, a_active) = uniform_settable(Type::F32, vec![1.]);
        let selector = read_a.equal(1.);
        let move_ducks = duck_pass(&heights, &selector, &instances);

        let update = [0usize, 1].map(|src| {
            let index = instance_index();
            let read = &heights[src];
            let write = &heights[1 - src];
            let [north, south, east, west] = neighbors(index.clone()).map(|i| read.element(i));
            let prev = to_var(None, previous.element(index.clone()));
            let base = north
                .add(south)
                .add(east)
                .add(west)
                .mul(0.5)
                .sub(prev.clone())
                .mul(damping.clone());
            // The page dispatches an 8×8 grid and uses globalId.xy. Recover
            // that same cell from its row-major index for a direct dispatch.
            let point = vec2_join(vec![
                index.modulo(uint(WIDTH)).to(Type::F32),
                index.div(uint(WIDTH)).to(Type::F32),
            ])
            .div(WIDTH as f64)
            .sub(0.5)
            .mul(BOUNDS);
            let phase = point
                .sub(position.clone())
                .length()
                .mul(PI)
                .div(radius.clone())
                .clamp(0., PI);
            let impulse = phase.cos().add(1.).mul(depth.clone()).mul(speed.length());
            let mut pass = ComputeFlow::new(
                vec![
                    prev,
                    write.element(index.clone()).assign(base.add(impulse)),
                    previous.element(index.clone()).assign(read.element(index)),
                ],
                SIZE,
            );
            pass.workgroup_size = [16, 16, 1];
            pass
        });
        Self {
            heights,
            previous,
            instances,
            viscosity,
            mouse_size,
            mouse_depth,
            mouse_position,
            mouse_speed,
            current: 0,
            a_active,
            selector,
            update,
            move_ducks,
        }
    }

    pub fn active(&self) -> &StorageArray {
        &self.heights[self.current]
    }

    // At the default speed these three kernels first run on frames two
    // and four. Prepare their pipelines and bindings with zero workgroups
    // so neither the wave history nor the initial duck poses advance.
    fn prepare(&self, renderer: &mut Renderer) {
        let empty = IndirectStorageBufferAttribute::new(vec![0, 1, 1], 3);
        for kernel in [&self.update[0], &self.update[1], &self.move_ducks] {
            renderer.compute_indirect(kernel, &empty).unwrap();
        }
    }

    pub fn advance(&mut self, renderer: &mut Renderer, ducks_enabled: bool) {
        renderer.compute(&self.update[self.current]).unwrap();
        self.current = 1 - self.current;
        self.a_active.set(vec![(1 - self.current) as f64]);
        if ducks_enabled {
            renderer.compute(&self.move_ducks).unwrap();
        }
    }
}

fn flat(mesh: &ObjectRef) {
    let mut obj = mesh.borrow_mut();
    obj.set_rotation(-FRAC_PI_2, 0., 0.);
    obj.matrix_auto_update = false;
    obj.update_matrix();
}

fn water_mesh(pool: &Pool) -> ObjectRef {
    let segments = (WIDTH - 1) as usize;
    let geometry = Rc::new(plane_geometry(BOUNDS, BOUNDS, segments, segments));
    let mut mat = MeshStandardNodeMaterial::standard(Color::from_hex(0x9bd2ec), 0., 0.9);
    mat.transparent = true;
    mat.opacity = 0.8;
    mat.side = Side::Double;
    let [dx, dz] = slope(&pool.heights, &pool.selector, vertex_index());
    let n = vec3_join(vec![dx, dz.negate(), float(1.)]);
    mat.normal_node = Some(to_varying(None, transform_normal_to_view(n)));
    let h = sample(&pool.heights, &pool.selector, vertex_index());
    mat.position_node = Some(vec3_join(vec![position_local().xy(), h]));
    let water = Mesh::new(geometry, mat);
    flat(&water);
    water
}

pub fn init() -> App {
    let mut rng = DeterministicRandom::new();
    let simplex = SimplexNoise::new(|| rng.next());
    let seed = (0..SIZE as u32)
        .map(|i| noise(&simplex, (i % WIDTH) as f64, (i / WIDTH) as f64))
        .collect::<Vec<_>>();
    let mut ducks = vec![0f32; DUCKS * 8];
    for duck in ducks.as_chunks_mut::<8>().0 {
        duck[0] = ((rng.next() - 0.5) * BOUNDS * 0.7) as f32;
        duck[2] = ((rng.next() - 0.5) * BOUNDS * 0.7) as f32;
    }
    let pool = Pool::new(&seed, &ducks);

    let mut camera = PerspectiveCamera::new(75., INNER_WIDTH / INNER_HEIGHT, 1., 3000.);
    camera.node.borrow_mut().position.set(0., 2., 4.);
    camera.look_at(&Vector3::ZERO);
    let mut scene = Scene::new();
    let sun = DirectionalLight::new(Color::from_hex(0xffffff), 4.);
    sun.borrow_mut().position.set(-1., 2.6, 1.4);
    scene.add(&sun);
    let water = water_mesh(&pool);
    scene.add(&water);

    let mut geometry = torus_geometry(4.2, 0.1, 12, 4);
    geometry.rotate_x(FRAC_PI_2).rotate_y(FRAC_PI_4);
    let border = Mesh::new(
        Rc::new(geometry),
        MeshStandardNodeMaterial::standard(Color::from_hex(0x908877), 0.2, 0.),
    );
    scene.add(&border);

    let mut hidden = MeshBasicNodeMaterial::new();
    hidden.visible = false;
    let plane = Mesh::new(Rc::new(plane_geometry(BOUNDS, BOUNDS, 1, 1)), hidden);
    flat(&plane);
    scene.add(&plane);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.5;
    pool.prepare(&mut renderer);
    let root = three_js_dir().join("examples");
    let map = HdrLoader::new()
        .load(root.join("textures/equirectangular/blouberg_sunrise_2_1k.hdr"))
        .unwrap();
    let mut env = PmremEnvironment::from_equirectangular(&map);
    env.update(&mut renderer).unwrap();
    scene.environment = Some(env.handle());
    scene.environment_intensity = 1.25;
    scene.background = Some(Background::Node(
        env.sample(normal_world_geometry(), uniform_value(Type::F32, vec![0.3])),
    ));
    let gltf = GltfLoader::load(root.join("models/gltf/duck.glb")).unwrap();
    let model = gltf.scene.borrow().children[0].clone();
    let object = model.borrow();
    let src = object.mesh().unwrap();
    let mut material = src.material.clone().unwrap();
    material.position_node =
        Some(position_local().add(pool.instances.element(instance_index().mul(uint(2))).xyz()));
    let ducks = InstancedMesh::new(src.geometry.clone(), material, DUCKS);
    scene.add(&ducks);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        controls,
        camera,
        scene,
        water,
        border,
        ducks,
        pool,
        speed: 5,
        ducks_enabled: true,
        frame: 0,
        plane,
        pointer: Vector2::ZERO,
        pressed: false,
        first: false,
        origin: None,
    }
}

pub fn pointer_down(app: &mut App) {
    app.pressed = true;
    app.first = true;
    app.origin = None;
}
pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let (w, h) = app.renderer.size();
    app.pointer.set(x / w * 2. - 1., 1. - y / h * 2.);
}
pub fn pointer_up(app: &mut App) {
    app.pressed = false;
    app.first = false;
    app.controls.enabled = true;
    app.origin = None;
}

fn raycast(app: &mut App) {
    let mut speed = Vector2::ZERO;
    let mut current = None;
    if app.pressed && (app.first || !app.controls.enabled) {
        let mut ray = Raycaster::default();
        ray.set_from_camera(&app.pointer, &app.camera);
        if let Some(hit) = ray.intersect_object(&app.plane, false).first() {
            let p = Vector2::new(hit.point.x, hit.point.z);
            if let Some(prev) = app.origin {
                speed.set(p.x - prev.x, p.y - prev.y);
            }
            app.pool.mouse_position.set(vec![p.x, p.y]);
            current = Some(p);
            app.controls.enabled = false;
        }
    }
    app.origin = current;
    app.first = false;
    app.pool.mouse_speed.set(vec![speed.x, speed.y]);
}

pub fn set_wireframe(app: &mut App, enabled: bool) {
    for obj in [&app.water, &app.border, &app.ducks] {
        let mut node = obj.borrow_mut();
        let mat = node.mesh_mut().unwrap().material.as_mut().unwrap();
        mat.wireframe = enabled;
        mat.set_needs_update();
    }
}

pub fn animate(app: &mut App) {
    raycast(app);
    app.ducks.borrow_mut().visible = app.ducks_enabled;
    app.frame += 1;
    if app.frame >= 7 - app.speed.clamp(1, 6) {
        app.pool.advance(&mut app.renderer, app.ducks_enabled);
        app.frame = 0;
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
        .unwrap_or_else(|| "target/webgpu_compute_water.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
