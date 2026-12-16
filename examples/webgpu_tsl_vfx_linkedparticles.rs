//! Port of `examples/webgpu_tsl_vfx_linkedparticles.html`.
//! The particle update and neighbor search are separate dispatches here.
//! This ensures every workgroup reads the same completed set of positions.

use std::{
    cell::RefCell,
    f64::consts::{PI, TAU},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::core::{ArrayKind, StorageBufferAttribute};
use three_rs::geometries::icosahedron_geometry;
use three_rs::materials::{Blending, Side};
use three_rs::math::Plane;
use three_rs::nodes::display::{bloom, BloomNode};
use three_rs::nodes::materialx::{mx_fractal_noise_float, mx_fractal_noise_vec3};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    color, delta_time, float, hash, hue, if_else, if_then, instance_index, instanced_array, length,
    loop_n, mix, mod_float, pcurve, step, storage, time, to_const, to_var, to_varying,
    uniform_settable, uv, vec3_join, vec4, vec4_join, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::{
    pass, plane_geometry, BufferGeometry, Color, InstancedMesh, Mesh, MeshBasicNodeMaterial,
    ObjectRef, PassNode, PerspectiveCamera, PointLight, Raycaster, RenderPipeline, Renderer,
    RendererParameters, Scene, Timer, ToneMapping, Vector2, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const PARTICLE_COUNT: usize = 1 << 13;
const VERTICES: usize = PARTICLE_COUNT * 8;

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene: Rc<RefCell<Scene>>,
    pub controls: OrbitControls,
    pub positions: StorageArray,
    pub velocities: StorageArray,
    pub link_positions: StorageArray,
    pub link_colors: StorageArray,
    pub scene_pass: PassNode,
    pub bloom: BloomNode,
    pub time_scale: SettableValue,
    pub particle_lifetime: SettableValue,
    pub particle_size: SettableValue,
    pub links_width: SettableValue,
    pub color_variance: SettableValue,
    pub color_rotation_speed: f64,
    pub frequency: SettableValue,
    pub amplitude: SettableValue,
    pub octaves: SettableValue,
    pub lacunarity: SettableValue,
    pub gain: SettableValue,
    pub friction: SettableValue,
    color_offset: SettableValue,
    spawn_index: SettableValue,
    spawn_count: SettableValue,
    spawn_position: SettableValue,
    previous_position: SettableValue,
    screen_pointer: Vector2,
    scene_pointer: Vector3,
    plane: Plane,
    update: ComputeFlow,
    links: ComputeFlow,
    spawn: ComputeFlow,
    light: ObjectRef,
    timer: Timer,
    pipeline: RenderPipeline,
}

fn link_geometry() -> (BufferGeometry, StorageArray, StorageArray) {
    let attribute = || StorageBufferAttribute::new(VERTICES, 4, ArrayKind::F32);
    let position = attribute();
    let color = attribute();
    let points = storage(&position, Type::Vec4, VERTICES);
    let colors = storage(&color, Type::Vec4, VERTICES);
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", position.into());
    geometry.set_attribute("color", color.into());
    let mut indices = Vec::with_capacity(PARTICLE_COUNT * 12);
    for i in (0..VERTICES as u32).step_by(4) {
        indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    geometry.set_index(&indices);
    (geometry, points, colors)
}

fn link_kernel(
    positions: &StorageArray,
    vertices: &StorageArray,
    colors: &StorageArray,
    width: NodeRef,
    link_color: NodeRef,
) -> ComputeFlow {
    let particle = positions.element(instance_index());
    let distance = || to_var(None, float(10000.));
    let closest = || to_var(None, vec4(0., 0., 0., 0.));
    let (d1, d2, first, second) = (distance(), distance(), closest(), closest());
    let neighbors = loop_n("i", (PARTICLE_COUNT as i32).into(), |i| {
        let other = positions.element(i);
        let diff = particle.xyz().sub(other.xyz());
        let d = to_const(None, diff.dot(&diff));
        // Preserve the page's ordered if/else-if. Replacing the first
        // candidate does not promote the previous one into the second slot.
        vec![if_then(
            i.to_uint()
                .not_equal(instance_index())
                .and(other.w().greater_than(0.)),
            vec![if_else(
                d.less_than(&d1).and(d.greater_than(0.)),
                vec![d1.assign(&d), first.assign(&other)],
                vec![if_then(
                    d.less_than(&d2).and(d.greater_than(0.)),
                    vec![d2.assign(d), second.assign(other)],
                )],
            )],
        )]
    });
    let mut active = vec![d1, d2, first.clone(), second.clone(), neighbors];
    let mut expired = Vec::new();
    let offset = instance_index().mul(8u32);
    let up = vec3_join(vec![float(0.), width, float(0.)]);
    for (start, neighbor) in [(0u32, first), (4, second)] {
        let opacity = neighbor.w().min(particle.w()).max(0.).pow(0.8);
        let rgba = vec4_join(vec![link_color.clone(), opacity]);
        let corners = [
            particle.xyz().add(&up),
            particle.xyz().sub(&up),
            neighbor.xyz().sub(&up),
            neighbor.xyz().add(&up),
        ];
        for (corner, position) in corners.into_iter().enumerate() {
            let index = offset.add(start + corner as u32);
            active.push(
                vertices
                    .element(&index)
                    .assign(vec4_join(vec![position, float(0.)])),
            );
            active.push(colors.element(&index).assign(&rgba));
            expired.push(colors.element(index).w().assign(float(0.)));
        }
    }
    let mut links = ComputeFlow::new(
        vec![if_else(particle.w().greater_than(0.), active, expired)],
        PARTICLE_COUNT,
    );
    links.name = Some("Link Particles".into());
    links
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 200.);
    camera.node.borrow_mut().position.set(0., 0., 10.);
    let scene = Scene::new();
    let timer = Timer::new();
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_clear_color(Color::from_hex(0x14171a), 1.);
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;

    let scalar = |v| uniform_settable(Type::F32, vec![v]);
    let (speed, time_scale) = scalar(1.);
    let (lifetime, particle_lifetime) = scalar(0.5);
    let (size, particle_size) = scalar(1.);
    let (width, links_width) = scalar(0.005);
    let (offset, color_offset) = scalar(0.);
    let (variance, color_variance) = scalar(2.);
    let (freq, frequency) = scalar(0.5);
    let (amp, amplitude) = scalar(0.5);
    let (oct, octaves) = scalar(2.);
    let (lac, lacunarity) = scalar(2.);
    let (strength, gain) = scalar(0.5);
    let (drag, friction) = scalar(0.01);
    let (start, spawn_index) = scalar(0.);
    let (count, spawn_count) = scalar(5.);
    let (current, spawn_position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let (previous, previous_position) = uniform_settable(Type::Vec3, vec![0.; 3]);

    let instance_color = |i: NodeRef| {
        let noise = mx_fractal_noise_float(i.to_float().mul(0.1).to_vec3(), 2, 2., 0.5, &variance);
        hue(color(0x0000ff), offset.add(noise))
    };

    let positions = instanced_array(PARTICLE_COUNT, Type::Vec4);
    let velocities = instanced_array(PARTICLE_COUNT, Type::Vec4);
    let p = positions.element(instance_index());
    let v = velocities.element(instance_index());
    let init = ComputeFlow::new(
        vec![p.assign(vec4(10000., 10000., 10000., -1.))],
        PARTICLE_COUNT,
    );
    renderer.compute(&init).unwrap();

    let mut material = MeshBasicNodeMaterial::sprite();
    material.blending = Blending::Additive;
    material.depth_write = false;
    let position = positions.to_attribute();
    let velocity = velocities.to_attribute();
    material.position_node = Some(position.clone());
    material.scale_node = Some(size.to_vec2());
    material.rotation_node = Some(velocity.y().atan2(velocity.x()));
    let i = to_varying(None, instance_index());
    let life = position.w();
    let mod_life = pcurve(life.one_minus(), 8., 1.);
    let pulse = pcurve(
        hash(&i)
            .mul(TAU)
            .add(time().mul(0.5).mul(TAU))
            .sin()
            .mul(0.5)
            .add(0.5),
        0.25,
        0.25,
    )
    .mul(10.)
    .add(1.);
    material.color_node = Some(instance_color(i).mul(pulse.mul(mod_life)));
    material.opacity_node = Some(step(length(uv().sub(0.5)), 0.5).mul(life));
    let particles = InstancedMesh::new(
        Rc::new(plane_geometry(0.05, 0.05, 1, 1)),
        material,
        PARTICLE_COUNT,
    );
    particles.borrow_mut().frustum_culled = false;
    scene.add(&particles);

    let (geometry, link_positions, link_colors) = link_geometry();
    let mut material = MeshBasicNodeMaterial::new();
    material.vertex_colors = true;
    material.side = Side::Double;
    material.transparent = true;
    material.depth_write = false;
    material.depth_test = false;
    material.blending = Blending::Additive;
    material.opacity_node = Some(link_colors.to_attribute().w());
    let lines = Mesh::new(Rc::new(geometry), material);
    lines.borrow_mut().frustum_culled = false;
    scene.add(&lines);

    let dt = delta_time().mul(0.1).mul(speed);
    let field =
        mx_fractal_noise_vec3(p.xyz().mul(freq), oct, lac, strength, amp).mul(p.w().add(0.01));
    let next_v = v.xyz().add(field).mul(drag.one_minus());
    let mut update = ComputeFlow::new(
        vec![if_then(
            p.w().greater_than(0.),
            vec![
                v.assign(vec4_join(vec![next_v, v.w()])),
                p.assign(vec4_join(vec![
                    p.xyz().add(v.xyz().mul(&dt)),
                    p.w().sub(dt.mul(lifetime.reciprocal())),
                ])),
            ],
        )],
        PARTICLE_COUNT,
    );
    update.name = Some("Update Particles".into());
    let links = link_kernel(
        &positions,
        &link_positions,
        &link_colors,
        width,
        instance_color(instance_index()),
    );

    let index = to_const(
        None,
        mod_float(
            start.add(instance_index().to_float()),
            PARTICLE_COUNT as f64,
        )
        .to_int(),
    );
    let theta = hash(&index).mul(TAU);
    let phi = hash(index.add(1)).mul(PI);
    let direction = vec3_join(vec![
        theta.sin().mul(phi.cos()),
        theta.sin().mul(phi.sin()),
        theta.cos(),
    ]);
    // Keep the single-spawn setting finite as well.
    let t = instance_index()
        .to_float()
        .div(count.sub(1.).max(1.))
        .saturate();
    let location = mix(previous, current, t).add(direction.mul(0.01));
    let mut spawn = ComputeFlow::new(
        vec![
            positions
                .element(&index)
                .assign(vec4_join(vec![location, float(1.)])),
            velocities
                .element(index)
                .assign(vec4_join(vec![direction.mul(5.), float(0.)])),
        ],
        5,
    );
    spawn.name = Some("Spawn Particles".into());

    let mut sky = icosahedron_geometry(100., 5);
    sky.scale(-1., 1., 1.);
    let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 0.4, 0.9);
    material.flat_shading = true;
    material.color_node = Some(color(0));
    scene.add(&Mesh::new(Rc::new(sky), material));
    let light = PointLight::new(Color::from_hex(0xffffff), 3000., 0.);
    scene.add(&light);

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.auto_rotate = true;
    controls.max_distance = 75.;
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let output = scene_pass.node();
    let bloom = bloom(output.clone());
    bloom.strength.set(vec![0.75]);
    bloom.radius.set(vec![0.1]);
    bloom.threshold.set(vec![0.5]);
    let mut pipeline = RenderPipeline::new();
    pipeline.output_node = Some(output.add(bloom.node()));

    App {
        renderer,
        camera,
        scene,
        controls,
        positions,
        velocities,
        link_positions,
        link_colors,
        scene_pass,
        bloom,
        time_scale,
        particle_lifetime,
        particle_size,
        links_width,
        color_variance,
        color_rotation_speed: 1.,
        frequency,
        amplitude,
        octaves,
        lacunarity,
        gain,
        friction,
        color_offset,
        spawn_index,
        spawn_count,
        spawn_position,
        previous_position,
        screen_pointer: Vector2::default(),
        scene_pointer: Vector3::ZERO,
        plane: Plane::new(Vector3::new(0., 0., 1.), 0.),
        update,
        links,
        spawn,
        light,
        timer,
        pipeline,
    }
}

pub fn set_spawn_count(app: &mut App, count: usize) {
    app.spawn.count = count.clamp(1, 100);
    app.spawn_count.set(vec![app.spawn.count as f64]);
}

pub fn pointer_move(app: &mut App, x: f64, y: f64, width: f64, height: f64) {
    app.screen_pointer
        .set(x / width * 2. - 1., 1. - y / height * 2.);
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.renderer.begin_animation_frame();
    app.renderer.compute(&app.update).unwrap();
    app.renderer.compute(&app.links).unwrap();
    app.renderer.compute(&app.spawn).unwrap();
    let next = (app.spawn_index.get()[0] as usize + app.spawn.count) % PARTICLE_COUNT;
    app.spawn_index.set(vec![next as f64]);

    let mut camera = app.camera.borrow_mut();
    app.plane.normal.apply_euler(&camera.node.borrow().rotation);
    let mut raycaster = Raycaster::default();
    raycaster.set_from_camera(&app.screen_pointer, &*camera);
    if let Some(point) = raycaster.ray.intersect_plane(&app.plane) {
        app.scene_pointer = point;
    }
    let previous = app.spawn_position.get();
    let mut current = Vector3::ZERO;
    current
        .from_array(&previous, 0)
        .lerp(&app.scene_pointer, 0.1);
    app.previous_position.set(previous);
    app.spawn_position.set(current.to_array().to_vec());
    let offset = app.color_offset.get()[0]
        + app.timer.get_delta() * app.color_rotation_speed * app.time_scale.get()[0];
    app.color_offset.set(vec![offset]);
    let t = app.timer.get_elapsed();
    app.light.borrow_mut().position.set(
        (t * 0.5).sin() * 30.,
        (t * 0.3).cos() * 30.,
        (t * 0.2).sin() * 30.,
    );
    app.controls.update(&mut camera, None);
    drop(camera);
    app.pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, std::cell::RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_tsl_vfx_linkedparticles.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
