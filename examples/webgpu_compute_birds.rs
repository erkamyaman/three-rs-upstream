//! Three.js `webgpu_compute_birds`. The two compute passes update 8192
//! interacting birds, then an instanced vertex shader bends each pair of wings.
use std::f64::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::geometries::icosahedron_geometry;
use three_rs::materials::Side;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, camera_projection_matrix, camera_projection_matrix_inverse, camera_view_matrix,
    clip_space, continue_loop, float, if_else, if_then, instance_index, instanced_array, join,
    length, loop_options, model_world_matrix, position_local, smoothstep, storage_f32, to_const,
    to_var, to_varying, uint, uniform_settable, vec3_join, vec4_join, vertex_index, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::utils::now_ms;
use three_rs::{
    BufferGeometry, Color, Fog, InstancedMesh, Mesh, MeshBasicNodeMaterial, PerspectiveCamera,
    Raycaster, Renderer, RendererParameters, Scene, ToneMapping, Vector2,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const BIRDS: usize = 8192;

pub struct Flock {
    pub separation: SettableValue,
    pub alignment: SettableValue,
    pub cohesion: SettableValue,
    pub positions: StorageArray,
    pub velocities: StorageArray,
    pub phases: StorageArray,
    delta: SettableValue,
    origin: SettableValue,
    direction: SettableValue,
    velocity_pass: ComputeFlow,
    position_pass: ComputeFlow,
}

impl Flock {
    pub fn new(positions: &[f32], velocities: &[f32]) -> Self {
        let count = positions.len() / 3;
        assert!(count > 0 && count * 3 == positions.len() && positions.len() == velocities.len());
        let positions = storage_f32(positions, Type::Vec3);
        let velocities = storage_f32(velocities, Type::Vec3);
        let phases = storage_f32(&vec![1.; count], Type::F32);
        // Reading neighbours while overwriting the same buffer makes the
        // answer depend on workgroup scheduling. Publish all new velocities
        // together at the start of the integration pass.
        let next = instanced_array(count, Type::Vec3);

        let (sep, separation) = uniform_settable(Type::F32, vec![15.]);
        let (align, alignment) = uniform_settable(Type::F32, vec![20.]);
        let (cohere, cohesion) = uniform_settable(Type::F32, vec![20.]);
        let (dt, delta) = uniform_settable(Type::F32, vec![0.]);
        let (ray_origin, origin) = uniform_settable(Type::Vec3, vec![0.; 3]);
        let (ray_direction, direction) = uniform_settable(Type::Vec3, vec![0.; 3]);
        let zone = to_const(None, sep.add(align.clone()).add(cohere));
        let separate = to_const(None, sep.div(zone.clone()));
        let align_end = to_const(None, sep.add(align).div(zone.clone()));
        let zone_sq = to_const(None, zone.mul(zone.clone()));
        let id = instance_index();
        let pos = to_var(None, positions.element(id.clone()));
        let vel = to_var(None, velocities.element(id.clone()));
        let limit = to_var(None, float(9.));
        let projection = ray_origin.sub(pos.clone()).dot(ray_direction.clone());
        let closest = ray_origin.sub(ray_direction.mul(projection));
        let to_ray = to_const(None, closest.sub(pos.clone()));
        let distance = length(to_ray.clone());
        let ray_distance_sq = distance.mul(distance.clone());
        let push = ray_distance_sq
            .div(22500.)
            .sub(1.)
            .mul(dt.clone())
            .mul(100.);
        let center = to_var(None, pos.clone());
        let neighbors = loop_options("i", Type::U32, uint(0), uint(count as u32), "<", |i| {
            let to_bird = to_const(None, positions.element(i.clone()).sub(pos.clone()));
            let distance = to_const(None, length(to_bird.clone()));
            let distance_sq = distance.mul(distance.clone());
            let percent = to_const(None, distance_sq.div(zone_sq.clone()));
            let repel = separate.div(percent.clone()).sub(1.).mul(dt.clone());
            let f = percent
                .sub(separate.clone())
                .div(align_end.sub(separate.clone()));
            let follow = float(0.5)
                .sub(f.mul(TAU).cos().mul(0.5))
                .add(0.5)
                .mul(dt.clone());
            let tail = align_end.one_minus();
            let f = tail
                .equal(0.)
                .select(float(1.), percent.sub(align_end.clone()).div(tail));
            let attract = float(0.5)
                .sub(f.mul(TAU).cos().mul(-0.5).add(0.5))
                .mul(dt.clone());
            vec![
                if_then(i.equal(id.clone()), vec![continue_loop()]),
                if_then(distance.less_than(0.0001), vec![continue_loop()]),
                if_then(distance_sq.greater_than(zone_sq), vec![continue_loop()]),
                if_else(
                    percent.less_than(separate),
                    vec![vel.sub_assign(to_bird.normalize().mul(repel))],
                    vec![if_else(
                        percent.less_than(align_end),
                        vec![vel.add_assign(velocities.element(i.clone()).normalize().mul(follow))],
                        vec![vel.add_assign(to_bird.normalize().mul(attract))],
                    )],
                ),
            ]
        });
        let mut velocity_pass = ComputeFlow::new(
            vec![
                limit.clone(),
                pos,
                vel.clone(),
                if_then(
                    ray_distance_sq.less_than(22500.),
                    vec![
                        vel.add_assign(to_ray.normalize().mul(push)),
                        limit.add_assign(5.),
                    ],
                ),
                center.clone(),
                center.y().mul_assign(2.5),
                vel.sub_assign(center.normalize().mul(dt.clone()).mul(5.)),
                neighbors,
                if_then(
                    length(vel.clone()).greater_than(limit.clone()),
                    vec![vel.assign(vel.normalize().mul(limit))],
                ),
                next.element(id.clone()).assign(vel),
            ],
            count,
        );
        velocity_pass.name = Some("Birds Velocity".into());
        let next_velocity = next.element(id.clone());
        let phase = phases.element(id.clone());
        let advance = phase
            .add(dt.clone())
            .add(length(next_velocity.xz()).mul(dt.clone()).mul(3.))
            .add(next_velocity.y().max(0.).mul(dt.clone()).mul(6.));
        let mut position_pass = ComputeFlow::new(
            vec![
                velocities.element(id.clone()).assign(next_velocity.clone()),
                positions
                    .element(id)
                    .add_assign(next_velocity.mul(dt).mul(15.)),
                phase.assign(advance.modulo(62.83)),
            ],
            count,
        );
        position_pass.name = Some("Birds Position".into());
        Self {
            separation,
            alignment,
            cohesion,
            positions,
            velocities,
            phases,
            delta,
            origin,
            direction,
            velocity_pass,
            position_pass,
        }
    }

    pub fn advance(&self, renderer: &mut Renderer, dt: f64, ray: &Raycaster) {
        self.delta.set(vec![dt.clamp(0., 1.)]);
        self.origin.set(ray.ray.origin.to_array().to_vec());
        self.direction.set(ray.ray.direction.to_array().to_vec());
        renderer.compute(&self.velocity_pass).unwrap();
        renderer.compute(&self.position_pass).unwrap();
    }

    fn vertex(&self) -> NodeRef {
        let id = instance_index();
        let local = to_var(None, position_local());
        let phase = self.phases.element(id.clone());
        let v = to_var(None, self.velocities.element(id.clone()).normalize());
        let xz = length(v.xz());
        let cy = to_const(None, v.x().div(xz.clone()));
        let sy = to_const(None, v.z().div(xz));
        let cz = to_const(None, v.y().mul(v.y()).one_minus().sqrt());
        let sz = v.y();
        let yaw = join(
            Type::Mat3,
            vec![
                cy.clone(),
                float(0.),
                sy.negate(),
                float(0.),
                float(1.),
                float(0.),
                sy,
                float(0.),
                cy,
            ],
        );
        let roll = join(
            Type::Mat3,
            vec![
                cz.clone(),
                sz.clone(),
                float(0.),
                sz.negate(),
                cz,
                float(0.),
                float(0.),
                float(0.),
                float(1.),
            ],
        );
        let point = model_world_matrix()
            .mul(vec4_join(vec![local.clone(), float(1.)]))
            .xyz();
        let world = yaw.mul(roll).mul(point).add(self.positions.element(id));
        block(
            vec![
                local.clone(),
                v.clone(),
                if_then(
                    vertex_index()
                        .equal(uint(4))
                        .or(vertex_index().equal(uint(7))),
                    vec![local.y().assign(phase.sin().mul(5.))],
                ),
                v.z().mul_assign(-1.),
            ],
            camera_projection_matrix()
                .mul(camera_view_matrix())
                .mul(vec4_join(vec![world, float(1.)])),
        )
    }
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub flock: Flock,
    pointer: Vector2,
    ray: Raycaster,
    last_ms: f64,
}

pub fn init() -> App {
    let last_ms = now_ms();
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 1., 5000.);
    camera.node.borrow_mut().position.z = 1000.;
    let mut scene = Scene::new();
    scene.fog = Some(Fog::new(Color::from_hex(0xffffff), 700., 3000.).into());
    let mut sky = MeshBasicNodeMaterial::new();
    let y = position_local().y();
    sky.color_node = Some(to_varying(
        None,
        vec4_join(vec![
            float(0.25).sub(y.clone()),
            float(-0.25).sub(y.clone()),
            y.add(1.5),
            float(1.),
        ]),
    ));
    sky.side = Side::Back;
    let dome = Mesh::new(Rc::new(icosahedron_geometry(1., 6)), sky);
    dome.borrow_mut().set_rotation(0., 0., 0.75);
    dome.borrow_mut().scale.set_scalar(1200.);
    scene.add(&dome);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);

    let mut random = DeterministicRandom::new();
    random.skip(5); // Inspector list IDs.
    let mut positions = Vec::with_capacity(BIRDS * 3);
    let mut velocities = Vec::with_capacity(BIRDS * 3);
    for _ in 0..BIRDS {
        for _ in 0..3 {
            positions.push((random.next() * 800. - 400.) as f32);
        }
        for _ in 0..3 {
            velocities.push(((random.next() - 0.5) * 10.) as f32);
        }
    }
    let flock = Flock::new(&positions, &velocities);
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute(
        "position",
        BufferAttribute::new(
            vec![
                0., 0., -20., 0., -8., 10., 0., 0., 30., 0., 0., -15., -20., 0., 5., 0., 0., 15.,
                0., 0., 15., 20., 0., 5., 0., 0., -15.,
            ],
            3,
        ),
    );
    geometry.scale(0.2, 0.2, 0.2);
    // Supply the normal input consumed by the instanced mesh transform.
    geometry.compute_vertex_normals();
    let mut material = MeshBasicNodeMaterial::new();
    material.side = Side::Double;
    material.vertex_node = Some(flock.vertex());
    // The page's custom vertex path reconstructs positionView from the
    // interpolated clip coordinate before applying linear white fog.
    material.fog = false;
    let view = camera_projection_matrix_inverse().mul(clip_space());
    let fog = smoothstep(float(700.), float(3000.), view.z().div(view.w()).negate());
    material.fragment_node = Some(vec4_join(vec![
        vec3_join(vec![fog.clone(), fog.clone(), fog]),
        float(1.),
    ]));
    let birds = InstancedMesh::new(Rc::new(geometry), material, BIRDS);
    {
        let mut mesh = birds.borrow_mut();
        mesh.set_rotation(0., FRAC_PI_2, 0.);
        mesh.matrix_auto_update = false;
        mesh.frustum_culled = false;
        mesh.update_matrix();
    }
    scene.add(&birds);
    App {
        renderer,
        scene,
        camera,
        controls,
        flock,
        pointer: Vector2::ZERO,
        ray: Raycaster::default(),
        last_ms,
    }
}

pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let (w, h) = app.renderer.size();
    app.pointer.set(x / w * 2. - 1., 1. - y / h * 2.);
}

pub fn animate(app: &mut App) {
    let now = now_ms();
    let delta = (now - app.last_ms) / 1000.;
    app.last_ms = now;
    app.camera.update_matrix_world();
    app.ray.set_from_camera(&app.pointer, &app.camera);
    app.flock.advance(&mut app.renderer, delta, &app.ray);
    app.renderer.render(&app.scene, &mut app.camera);
    app.pointer.y = 10.;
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
        .unwrap_or_else(|| "target/webgpu_compute_birds.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
