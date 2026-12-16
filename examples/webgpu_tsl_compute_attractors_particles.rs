//! Port of `examples/webgpu_tsl_compute_attractors_particles.html`.
//! Each fixed step reads three live attractors, applies gravity and spin,
//! then wraps 262,144 particles around the simulation box.

use std::{
    f64::consts::{FRAC_PI_2, PI},
    rc::Rc,
};
use three_rs::addons::controls::{Mode, OrbitControls, TransformControls, TransformPointerEvent};
use three_rs::geometries::{cone_geometry, ring_geometry_full};
use three_rs::materials::{Blending, Side};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    float, hash, if_then, instance_index, instanced_array, length, loop_n, mix, mod_, smoothstep,
    to_const, to_var, uniform_array_live, uniform_settable, uniform_value, vec3, vec3_join,
    vec4_join, StorageArray, UniformArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::{
    plane_geometry, AmbientLight, Color, DirectionalLight, Group, InstancedMesh, Mesh,
    MeshBasicNodeMaterial, Object3D, ObjectRef, PerspectiveCamera, Quaternion, Renderer,
    RendererParameters, Scene, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const PARTICLE_COUNT: usize = 1 << 18;
const UP: Vector3 = Vector3::new(0., 1., 0.);

pub struct Attractor {
    pub reference: ObjectRef,
    pub helper: ObjectRef,
    pub controls: TransformControls,
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub attractors: [Attractor; 3],
    pub positions: StorageArray,
    pub velocities: StorageArray,
    pub attractor_mass: SettableValue,
    pub particle_global_mass: SettableValue,
    pub time_scale: SettableValue,
    pub spinning_strength: SettableValue,
    pub max_speed: SettableValue,
    pub velocity_damping: SettableValue,
    pub scale: SettableValue,
    pub bound_half_extent: SettableValue,
    pub color_a: SettableValue,
    pub color_b: SettableValue,
    init: ComputeFlow,
    update: ComputeFlow,
}

fn helpers(scene: &Scene) -> [Attractor; 3] {
    let ring_geometry = Rc::new(ring_geometry_full(1., 1.02, 32, 1, 0., PI * 1.5));
    let cone = Rc::new(cone_geometry(0.1, 0.4, 12, 1));
    let mut material = MeshBasicNodeMaterial::new();
    material.side = Side::Double;
    [
        (Vector3::new(-1., 0., 0.), UP),
        (Vector3::new(1., 0., -0.5), UP),
        (Vector3::new(0., 0.5, 1.), Vector3::new(1., 0., -0.5)),
    ]
    .map(|(position, mut axis)| {
        let reference = Object3D::new_node();
        reference.borrow_mut().position = position;
        let mut rotation = Quaternion::default();
        rotation.set_from_unit_vectors(&UP, axis.normalize());
        reference
            .borrow_mut()
            .set_rotation_from_quaternion(&rotation);
        scene.add(&reference);
        let helper = Group::new();
        helper.borrow_mut().scale.set_scalar(0.325);
        reference.add(&helper);
        let ring = Mesh::new(ring_geometry.clone(), material.clone());
        ring.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
        helper.add(&ring);
        let arrow = Mesh::new(cone.clone(), material.clone());
        arrow.borrow_mut().position.set(1., 0., 0.2);
        arrow.borrow_mut().set_rotation(FRAC_PI_2, 0., 0.);
        helper.add(&arrow);

        let mut controls = TransformControls::new();
        controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
        controls.set_mode(Mode::Rotate);
        controls.set_size(0.5);
        controls.attach(&reference);
        scene.add(controls.get_helper());
        Attractor {
            reference,
            helper,
            controls,
        }
    })
}

// Read the objects on each dispatch, so dragging a gizmo updates the same
// uniform buffers without rebuilding the kernel.
fn attractor_array(attractors: &[Attractor], get: fn(&Object3D) -> Vector3) -> UniformArray {
    let objects: Vec<_> = attractors.iter().map(|a| a.reference.clone()).collect();
    uniform_array_live(objects.len(), move || {
        objects
            .iter()
            .flat_map(|o| {
                let v = get(&o.borrow());
                [v.x, v.y, v.z, 0.]
            })
            .collect()
    })
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(25., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(3., 5., 8.);
    let scene = Scene::new();
    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 0.5));
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 1.5);
    light.borrow_mut().position.set(4., 2., 0.);
    scene.add(&light);

    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_clear_color(Color::from_hex(0), 1.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.min_distance = 0.1;
    controls.max_distance = 50.;

    let attractors = helpers(&scene);
    let sources = attractor_array(&attractors, |o| o.position);
    let axes = attractor_array(&attractors, |o| {
        let mut axis = UP;
        axis.apply_quaternion(&o.quaternion);
        axis
    });
    let count = uniform_value(Type::U32, vec![attractors.len() as f64]);
    let scalar = |v| uniform_settable(Type::F32, vec![v]);
    let (source_mass, attractor_mass) = scalar(1e7);
    let (global_mass, particle_global_mass) = scalar(1e4);
    let (speed, time_scale) = scalar(1.);
    let (spin, spinning_strength) = scalar(2.75);
    let (limit, max_speed) = scalar(8.);
    let (damping, velocity_damping) = scalar(0.1);
    let (size, scale) = scalar(0.008);
    let (extent, bound_half_extent) = scalar(8.);
    let color = |hex| uniform_settable(Type::Vec3, Color::from_hex(hex).to_array().to_vec());
    let (slow, color_a) = color(0x5900ff);
    let (fast, color_b) = color(0xffa575);

    let positions = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let velocities = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let position = positions.element(instance_index());
    let velocity = velocities.element(instance_index());
    let mut rng = DeterministicRandom::new();
    // The inspector consumes five draws before TSL builds the init kernel.
    rng.skip(5);
    // NodeBuilder.generateConst rounds uint literals with Math.round. The
    // sixth draw is 975640.512..., so truncation would change every mass.
    let mut random = || hash(instance_index().add((rng.next() * 0xff_ffff as f64).round() as u32));
    let base_position = vec3_join(vec![random(), random(), random()])
        .sub(0.5)
        .mul(vec3(5., 0.2, 5.));
    let phi = random().mul(PI).mul(2.);
    let theta = random().mul(PI);
    let base_velocity = vec3_join(vec![
        phi.sin().mul(theta.sin()),
        phi.cos(),
        phi.sin().mul(theta.cos()),
    ])
    .mul(0.05);
    let init = ComputeFlow::new(
        vec![
            position.assign(base_position),
            velocity.assign(base_velocity),
        ],
        PARTICLE_COUNT,
    );
    renderer.compute(&init).unwrap();

    // remap(0.25,1) is deliberately unclamped, including negative masses.
    let multiplier = to_var(None, random().remap(0.25, 1., 0., 1.));
    let mass = to_var(None, multiplier.mul(global_mass));
    let delta = to_var(None, float(1. / 60.).mul(speed));
    let force = to_var(None, vec3(0., 0., 0.));
    let gravity = loop_n("i", count, |i| {
        let to_source = to_const(None, sources.element_xyz(i.clone()).sub(&position));
        let axis = axes.element_xyz(i.clone());
        let strength = to_var(
            None,
            source_mass
                .mul(mass)
                .mul(6.67e-11)
                .div(length(&to_source).pow(2.)),
        );
        vec![
            force.add_assign(to_source.normalize().mul(&strength)),
            force.add_assign(axis.mul(strength).mul(spin).cross(to_source)),
        ]
    });
    let half = to_var(None, extent.div(2.));
    let mut update = ComputeFlow::new(
        vec![
            delta.clone(),
            force.clone(),
            gravity,
            velocity.add_assign(force.mul(&delta)),
            if_then(
                length(&velocity).greater_than(&limit),
                vec![velocity.assign(velocity.normalize().mul(&limit))],
            ),
            velocity.mul_assign(damping.one_minus()),
            position.add_assign(velocity.mul(delta)),
            position.assign(mod_(position.add(&half), extent).sub(half)),
        ],
        PARTICLE_COUNT,
    );
    update.name = Some("Update Particles".into());

    let mut material = MeshBasicNodeMaterial::sprite();
    material.blending = Blending::Additive;
    material.depth_write = false;
    material.position_node = Some(positions.to_attribute());
    let weight = smoothstep(0., 0.5, length(velocities.to_attribute()).div(limit));
    material.color_node = Some(vec4_join(vec![mix(slow, fast, weight), float(1.)]));
    material.scale_node = Some(multiplier.mul(size));
    scene.add(&InstancedMesh::new(
        Rc::new(plane_geometry(1., 1., 1, 1)),
        material,
        PARTICLE_COUNT,
    ));

    App {
        renderer,
        scene,
        camera,
        controls,
        attractors,
        positions,
        velocities,
        attractor_mass,
        particle_global_mass,
        time_scale,
        spinning_strength,
        max_speed,
        velocity_damping,
        scale,
        bound_half_extent,
        color_a,
        color_b,
        init,
        update,
    }
}

pub fn reset(app: &mut App) {
    app.renderer.compute(&app.init).unwrap();
}

pub fn set_mode(app: &mut App, mode: Option<Mode>) {
    for attractor in &mut app.attractors {
        let transform = &mut attractor.controls;
        if let Some(mode) = mode {
            transform.set_mode(mode);
        }
        transform.get_helper().borrow_mut().visible = mode.is_some();
        transform.enabled = mode.is_some();
    }
}

/// Forward gizmo events before orbit events, so dragging a handle suspends orbit.
pub fn pointer_down(app: &mut App, event: &TransformPointerEvent) {
    for a in &mut app.attractors {
        a.controls.on_pointer_down(event, &mut app.camera);
    }
    app.controls.enabled = !app.attractors.iter().any(|a| a.controls.dragging());
}

pub fn pointer_move(app: &mut App, event: &TransformPointerEvent) {
    for a in &mut app.attractors {
        a.controls.on_pointer_move(event, &mut app.camera);
    }
}

pub fn pointer_up(app: &mut App, event: &TransformPointerEvent) {
    for a in &mut app.attractors {
        a.controls.on_pointer_up(event);
    }
    app.controls.enabled = true;
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.renderer.compute(&app.update).unwrap();
    app.scene.update_matrix_world();
    for a in &mut app.attractors {
        a.controls.update(&mut app.camera);
    }
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
    for a in &mut app.attractors {
        a.controls.set_element_size(width, height);
    }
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
        .unwrap_or_else(|| "target/webgpu_tsl_compute_attractors_particles.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
