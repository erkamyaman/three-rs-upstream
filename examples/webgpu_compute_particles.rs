//! Port of three.js/examples/webgpu_compute_particles.html. A GPU simulation
//! updates 200,000 sprites over a grid. A pointer hit adds a local impulse
//! to the same velocity buffer that gravity, bounce and friction update.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    distance, float, hash, if_then, instance_index, instanced_array, shape_circle,
    uniform_settable, uv, vec3_join, StorageArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{
    plane_geometry, Color, GridHelper, Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera,
    Raycaster, Renderer, RendererParameters, Scene, Sprite, Vector2,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const PARTICLE_COUNT: usize = 200_000;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub positions: StorageArray,
    pub velocities: StorageArray,
    pub gravity: SettableValue,
    pub bounce: SettableValue,
    pub friction: SettableValue,
    pub size: SettableValue,
    update: ComputeFlow,
    hit: ComputeFlow,
    plane: ObjectRef,
    click_position: SettableValue,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 1000.);
    camera.node.borrow_mut().position.set(0., 5., 20.);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0));

    let positions = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let velocities = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let colors = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let (gravity_node, gravity) = uniform_settable(Type::F32, vec![-0.00098]);
    let (bounce_node, bounce) = uniform_settable(Type::F32, vec![0.8]);
    let (friction_node, friction) = uniform_settable(Type::F32, vec![0.99]);
    let (size_node, size) = uniform_settable(Type::F32, vec![0.12]);
    let (click, click_position) = uniform_settable(Type::Vec3, vec![0.; 3]);

    let position = positions.element(instance_index());
    let velocity = velocities.element(instance_index());
    let color = colors.element(instance_index());
    // TSL resolves modulo and division against the uint instance index.
    // Only the grid offset retains the fractional part of sqrt(200000).
    let amount = (PARTICLE_COUNT as f64).sqrt();
    let offset = float(amount / 2.);
    let x = instance_index().modulo(amount as u32);
    let z = instance_index().div(amount as u32);
    let mut compute_init = ComputeFlow::new(
        vec![
            position.x().assign(offset.sub(x).mul(0.2)),
            position.z().assign(offset.sub(z).mul(0.2)),
            color.x().assign(hash(instance_index())),
            color.y().assign(hash(instance_index().add(2u32))),
        ],
        PARTICLE_COUNT,
    );
    compute_init.name = Some("Init Particles".into());

    let mut update = ComputeFlow::new(
        vec![
            velocity.add_assign(vec3_join(vec![float(0.), gravity_node, float(0.)])),
            position.add_assign(velocity.clone()),
            velocity.mul_assign(friction_node),
            if_then(
                position.y().less_than(0.),
                vec![
                    position.y().assign(float(0.)),
                    velocity.y().assign(velocity.y().negate().mul(bounce_node)),
                    velocity.x().mul_assign(0.9),
                    velocity.z().mul_assign(0.9),
                ],
            ),
        ],
        PARTICLE_COUNT,
    );
    update.name = Some("Update Particles".into());

    let dist = distance(position.clone(), click.clone());
    let direction = position.sub(click).normalize();
    let power = float(3.).sub(dist).max(0.).mul(0.01);
    let relative_power = power.mul(hash(instance_index()).mul(1.5).add(0.5));
    let mut hit = ComputeFlow::new(
        vec![velocity.add_assign(direction.mul(relative_power))],
        PARTICLE_COUNT,
    );
    hit.name = Some("Hit Particles".into());

    let mut material = MeshBasicNodeMaterial::sprite();
    material.color_node = Some(uv().mul(color));
    material.position_node = Some(positions.to_attribute());
    material.scale_node = Some(size_node);
    material.opacity_node = Some(shape_circle());
    material.alpha_to_coverage = true;
    material.transparent = true;
    let particles = Sprite::new(material);
    particles.borrow_mut().payload.sprite_mut().unwrap().count = PARTICLE_COUNT;
    particles.borrow_mut().frustum_culled = false;
    scene.add(&particles);

    let grid = Color::from_hex(0x303030);
    scene.add(&GridHelper::new(90., 45, grid, grid));
    let mut geometry = plane_geometry(200., 200., 1, 1);
    geometry.rotate_x(-std::f64::consts::FRAC_PI_2);
    let mut material = MeshBasicNodeMaterial::new();
    material.visible = false;
    let plane = Mesh::new(Rc::new(geometry), material);
    scene.add(&plane);

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.compute(&compute_init).unwrap();

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.min_distance = 5.;
    controls.max_distance = 200.;
    controls.target.set(0., -8., 0.);
    controls.update(&mut camera, None);

    App {
        renderer,
        scene,
        camera,
        controls,
        positions,
        velocities,
        gravity,
        bounce,
        friction,
        size,
        update,
        hit,
        plane,
        click_position,
    }
}

/// Forward pointer movement here when the camera is not being dragged.
pub fn pointer_move(app: &mut App, client_x: f64, client_y: f64, width: f64, height: f64) {
    let pointer = Vector2::new(client_x / width * 2. - 1., 1. - client_y / height * 2.);
    let mut raycaster = Raycaster::default();
    raycaster.set_from_camera(&pointer, &app.camera);
    if let Some(hit) = raycaster.intersect_object(&app.plane, false).first() {
        app.click_position.set(vec![hit.point.x, -1., hit.point.z]);
        app.renderer.compute(&app.hit).unwrap();
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.renderer.compute(&app.update).unwrap();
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
        .unwrap_or_else(|| "target/webgpu_compute_particles.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
