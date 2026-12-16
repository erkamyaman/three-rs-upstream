//! Port of `examples/webgpu_compute_particles_rain.html`. Raindrops fall
//! against a top-down world-position texture. Their impact points and ages
//! feed three intersecting ripple planes per rendered drop.

mod collision {
    include!("shared/particle_collision.rs");
}

use std::{f64::consts::FRAC_PI_2, rc::Rc};
use three_rs::addons::controls::OrbitControls;
use three_rs::core::{BufferAttribute, BufferGeometry};
use three_rs::materials::Side;
use three_rs::nodes::tsl::{
    billboarding, delta_time, distance, exp, float, hash, if_then, instance_index, instanced_array,
    length, position_geometry, time, to_varying, uv, vec2, Billboarding, StorageArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{
    box_geometry, plane_geometry, AmbientLight, BufferGeometryLoader, Color, DirectionalLight,
    Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
    Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const PARTICLE_COUNT: usize = 50_000;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub positions: StorageArray,
    pub ripple_positions: StorageArray,
    pub ripple_times: StorageArray,
    pub collision: collision::Collision,
    pub collision_box: ObjectRef,
    pub box_position: Vector3,
    pub monkey: ObjectRef,
    rain: ObjectRef,
    ripples: ObjectRef,
    update: ComputeFlow,
    timer: Timer,
}

// BufferGeometryUtils.mergeGeometries for these three indexed planes.
fn ripple_geometry() -> BufferGeometry {
    let mut surface = plane_geometry(2.5, 2.5, 1, 1);
    surface.rotate_x(-FRAC_PI_2);
    let mut x = plane_geometry(1., 2., 1, 1);
    x.rotate_y(-FRAC_PI_2);
    let planes = [surface, x, plane_geometry(1., 2., 1, 1)];
    let mut geometry = BufferGeometry::new();
    for (name, stride) in [("position", 3), ("normal", 3), ("uv", 2)] {
        let mut data = Vec::new();
        for plane in &planes {
            data.extend_from_slice(&plane.get_attribute(name).unwrap().array());
        }
        geometry.set_attribute(name, BufferAttribute::new(data, stride));
    }
    let mut indices = Vec::new();
    let mut offset = 0;
    for plane in &planes {
        let index = plane.index.as_ref().unwrap();
        indices.extend((0..index.count()).map(|i| (offset + index.get_x(i)) as u32));
        offset += plane.get_attribute("position").unwrap().count();
    }
    geometry.set_index(&indices);
    geometry
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 110.);
    camera.node.borrow_mut().position.set(40., 8., 0.);
    camera.look_at(&Vector3::ZERO);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0));
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 0.5);
    light.borrow_mut().position.set(3., 17., 17.);
    scene.add(&light);
    scene.add(&AmbientLight::new(Color::from_hex(0x111111), 1.));

    let collision = collision::Collision::new(false);
    let positions = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let velocities = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let ripple_positions = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let ripple_times = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let position = positions.element(instance_index());
    let velocity = velocities.element(instance_index());
    let impact = ripple_positions.element(instance_index());
    let age = ripple_times.element(instance_index()).x();
    let (x, y, z, random) = collision::seeds();
    let init = ComputeFlow::new(
        vec![
            position.x().assign(x.mul(100.).add(-50.)),
            position.y().assign(y.mul(25.)),
            position.z().assign(z.mul(100.).add(-50.)),
            velocity.y().assign(x.mul(-0.04).add(-0.2)),
            impact.x().assign(z.mul(100.).add(-50.)),
            impact.y().assign(float(-1.)),
            impact.z().assign(y.mul(100.).add(-50.)),
            age.assign(float(1000.)),
        ],
        PARTICLE_COUNT,
    );

    let floor = collision.sample(&position).y().add(0.05);
    let ripple_floor = collision.sample(&impact).y().add(0.05);
    let respawn = |seed| hash(instance_index().add(seed)).mul(100.).add(-50.);
    let mut update = ComputeFlow::new(
        vec![
            position.add_assign(velocity),
            age.add_assign(delta_time().mul(4.)),
            if_then(
                position.y().add(-0.9).less_than(floor.clone()),
                vec![
                    position.y().assign(float(25.)),
                    impact.x().assign(position.x()),
                    impact.z().assign(position.z()),
                    impact.y().assign(floor),
                    age.assign(float(1.)),
                    position.x().assign(respawn(time().to(Type::U32))),
                    position
                        .z()
                        .assign(respawn(time().add(random * 0xff_ffff as f64).to(Type::U32))),
                ],
            ),
            if_then(
                impact.y().greater_than(ripple_floor),
                vec![age.assign(float(1000.))],
            ),
        ],
        PARTICLE_COUNT,
    );
    update.name = Some("Particles".into());

    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(exp(distance(uv(), vec2(0.5, 0.)).one_minus().mul(3.)).mul(0.1));
    material.position_node = Some(position_geometry().add(positions.to_attribute()));
    let mut billboard = Billboarding::default();
    billboard.horizontal_rotation = true;
    material.vertex_node = Some(billboarding(billboard));
    material.opacity = 0.2;
    material.depth_write = false;
    material.transparent = true;
    let rain = Mesh::new(Rc::new(plane_geometry(0.1, 2., 1, 1)), material);
    scene.add(&rain);

    let ripple_time = ripple_times.element(to_varying(None, instance_index())).x();
    let center = length(uv().add(vec2(-0.5, -0.5))).mul(7.);
    let distance = ripple_time.sub(center);
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(distance.min(1.).sub(distance.max(1.).sub(1.)));
    material.position_node = Some(position_geometry().add(ripple_positions.to_attribute()));
    material.opacity_node = Some(ripple_time.mul(0.3).one_minus().max(0.).mul(0.5));
    material.side = Side::Double;
    material.force_single_pass = true;
    material.depth_write = false;
    material.transparent = true;
    let ripples = Mesh::new(Rc::new(ripple_geometry()), material);
    scene.add(&ripples);

    let mut floor = plane_geometry(1000., 1000., 1, 1);
    floor.rotate_x(-FRAC_PI_2);
    let mut material = MeshBasicNodeMaterial::new();
    material.color = Color::from_hex(0x050505);
    scene.add(&Mesh::new(Rc::new(floor), material));

    let collision_box = Mesh::new(
        Rc::new(box_geometry(30., 1., 15., 1, 1, 1)),
        MeshBasicNodeMaterial::standard(Color::from_hex(0x333333), 1., 0.),
    );
    let box_position = Vector3::new(0., 12., 0.);
    collision_box.borrow_mut().position = box_position;
    collision_box.borrow_mut().scale.x = 3.5;
    collision_box.borrow_mut().layers.enable(1);
    scene.add(&collision_box);

    let path =
        three_rs::testing::three_js_dir().join("examples/models/json/suzanne_buffergeometry.json");
    let mut geometry = BufferGeometryLoader::new().load(path).unwrap();
    geometry.compute_vertex_normals();
    let monkey = Mesh::new(
        Rc::new(geometry),
        MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.),
    );
    {
        let mut object = monkey.borrow_mut();
        object.scale.set_scalar(5.);
        object.set_rotation(0., FRAC_PI_2, 0.);
        object.position.y = 4.5;
        object.layers.enable(1);
    }
    scene.add(&monkey);

    let timer = Timer::new();
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.compute(&init).unwrap();
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 5.;
    controls.max_distance = 50.;
    controls.update(&mut camera, None);

    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        positions,
        ripple_positions,
        ripple_times,
        collision,
        collision_box,
        box_position,
        monkey,
        rain,
        ripples,
        update,
        timer,
    };
    set_drop_count(&mut app, PARTICLE_COUNT / 2);
    app
}

/// The inspector keeps rain and ripple drawing counts in sync. The compute
/// pass always updates all 50,000 drops, including the currently hidden ones.
pub fn set_drop_count(app: &mut App, count: usize) {
    for mesh in [&app.rain, &app.ripples] {
        mesh.borrow_mut().mesh_mut().unwrap().count = Some(count.clamp(200, PARTICLE_COUNT));
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let delta = app.timer.get_delta();
    let mut monkey = app.monkey.borrow_mut();
    let rotation = monkey.rotation;
    monkey.set_rotation(rotation.x, rotation.y + delta, rotation.z);
    drop(monkey);
    let mut target = app.box_position;
    target.z = -target.z;
    app.collision_box
        .borrow_mut()
        .position
        .lerp(&target, 10. * delta);
    app.collision
        .update(&mut app.renderer, &mut app.scene, &app.update);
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
        .unwrap_or_else(|| "target/webgpu_compute_particles_rain.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
