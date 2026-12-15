//! Port of `examples/webgpu_compute_particles_snow.html`. A second set of
//! instances stores settled snow. Only the collision camera sees that layer,
//! so each dispatch can land new snow on top of the previous flakes.

mod collision {
    include!("shared/particle_collision.rs");
}

use std::{cell::RefCell, rc::Rc};
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::{cone_geometry, cylinder_geometry};
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::tsl::{
    color, distance, float, hash, if_else, instance_index, instanced_array, position_local,
    screen_uv, time, vec2, vec3, StorageArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{
    pass, plane_geometry, sphere_geometry, teapot_geometry, Background, Color, DirectionalLight,
    Fog, Group, HemisphereLight, Mesh, MeshBasicNodeMaterial, PassNode, PerspectiveCamera,
    RenderPipeline, Renderer, RendererParameters, Scene, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const PARTICLE_COUNT: usize = 100_000;
const RADIUS: f64 = 0.2;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub positions: StorageArray,
    pub settled: StorageArray,
    pub collision: collision::Collision,
    pub scene_pass: PassNode,
    pub teapot_pass: PassNode,
    update: ComputeFlow,
    scene_blur: GaussianBlurNode,
    teapot_blur: GaussianBlurNode,
    pipeline: RenderPipeline,
}

fn tree(scene: &Scene) {
    let tree = Group::new();
    let material = MeshBasicNodeMaterial::standard(Color::from_hex(0x0d492c), 0.6, 0.);
    for i in 0..8 {
        let radius = f64::from(1 + i);
        let cone = Mesh::new(
            Rc::new(cone_geometry(radius * 0.95, radius * 1.25, 32, 1)),
            material.clone(),
        );
        cone.borrow_mut().position.y = f64::from(8 - i) * 1.5 + 8. * 0.6;
        tree.add(&cone);
    }
    let trunk = Mesh::new(Rc::new(cylinder_geometry(1., 1., 8., 32)), material);
    trunk.borrow_mut().position.y = 4.;
    tree.add(&trunk);
    scene.add(&tree);
}

fn blur(pass: &PassNode, sigma: u32, resolution_scale: f64) -> GaussianBlurNode {
    let mut options = GaussianBlurOptions::default();
    options.resolution_scale = resolution_scale;
    gaussian_blur(&pass.texture(), Some(vec2(1., 1.)), sigma, options)
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(20., 2., 20.);
    camera.node.borrow_mut().layers.enable(2);
    camera.look_at(&Vector3::new(0., 40., 0.));
    let mut scene = Scene::new();
    scene.fog = Some(Fog::new(Color::from_hex(0x0f3c37), 5., 40.).into());
    let light = DirectionalLight::new(Color::from_hex(0xf9ff9b), 9.);
    light.borrow_mut().position.set(10., 10., 0.);
    scene.add(&light);
    scene.add(&HemisphereLight::new(
        Color::from_hex(0x0f3c37),
        Color::from_hex(0x080d10),
        100.,
    ));

    let collision = collision::Collision::new(true);
    let positions = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let scales = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let settled = instanced_array(PARTICLE_COUNT, Type::Vec3);
    let particles = instanced_array(PARTICLE_COUNT, Type::Vec4);
    let position = positions.element(instance_index());
    let scale = scales.element(instance_index());
    let resting = settled.element(instance_index());
    let data = particles.element(instance_index());
    let (x, y, z, random) = collision::seeds();
    let mut init = ComputeFlow::new(
        vec![
            position.x().assign(x.mul(100.).add(-50.)),
            position.y().assign(y.mul(500.).add(3.)),
            position.z().assign(z.mul(100.).add(-50.)),
            scale.assign(
                hash(instance_index().add(random as u32))
                    .mul(0.8)
                    .add(0.2)
                    .to(Type::Vec3),
            ),
            resting.assign(vec3(1000., 10000., 1000.)),
            data.y().assign(y.mul(-0.1).add(-0.02)),
            data.x().assign(position.x()),
            data.z().assign(position.z()),
            data.w().assign(x),
        ],
        PARTICLE_COUNT,
    );
    init.name = Some("Init Particles".into());

    let floor = collision.sample(&position).add(scale.x().mul(RADIUS));
    let random = data.w();
    let dx = time()
        .mul(random.mul(random.clone()))
        .mul(0.4)
        .sin()
        .mul(3.);
    let dz = time()
        .mul(random.clone())
        .mul(0.4)
        .cos()
        .mul(random.mul(10.));
    let mut update = ComputeFlow::new(
        vec![if_else(
            position.y().greater_than(floor),
            vec![
                position.x().assign(data.x().add(dx)),
                position.z().assign(data.z().add(dz)),
                position.y().add_assign(data.y()),
            ],
            vec![resting.assign(position)],
        )],
        PARTICLE_COUNT,
    );
    update.name = Some("Update Particles".into());

    let sphere = Rc::new(sphere_geometry(RADIUS, 5, 5));
    for (buffer, layer) in [(&positions, 2), (&settled, 1)] {
        let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0xeeeeee), 0.9, 0.);
        material.position_node = Some(
            position_local()
                .mul(scales.to_attribute())
                .add(buffer.to_attribute()),
        );
        let flakes = Mesh::new(sphere.clone(), material);
        flakes.borrow_mut().mesh_mut().unwrap().count = Some(PARTICLE_COUNT);
        flakes.borrow_mut().layers.set(layer);
        scene.add(&flakes);
    }
    let mut plane = plane_geometry(100., 100., 1, 1);
    plane.rotate_x(-std::f64::consts::FRAC_PI_2);
    let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0x0c1e1e), 0.5, 0.);
    material.transparent = true;
    material.opacity_node = Some(
        distance(position_local().xz().mul(0.05), float(0.))
            .saturate()
            .one_minus(),
    );
    scene.add(&Mesh::new(Rc::new(plane), material));
    tree(&scene);

    // The isolated pass renders only the teapot. Share its geometry without
    // reparenting the copy in the lit scene.
    let teapot_scene = Scene::new();
    let geometry = Rc::new(teapot_geometry(0.5, 18));
    let mut material = MeshBasicNodeMaterial::new();
    material.color = Color::from_hex(0xfcfb9e);
    for destination in [&scene, &teapot_scene] {
        let pot = Mesh::new(geometry.clone(), material.clone());
        pot.borrow_mut().position.y = 18.;
        destination.add(&pot);
    }
    let radius = distance(screen_uv(), float(0.5));
    scene.background = Some(Background::Node(
        radius.mul(2.).mix(color(0x0f4140), color(0x060a0d)),
    ));

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_clear_color(Color::from_hex(0), 1.);

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 10., 0.);
    controls.min_distance = 25.;
    controls.max_distance = 35.;
    controls.max_polar_angle = std::f64::consts::PI / 1.7;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = -0.7;
    controls.update(&mut camera, None);

    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let teapot_pass = pass(Rc::new(RefCell::new(teapot_scene)), camera.clone());
    let scene_blur = blur(&scene_pass, 4, 0.5);
    let teapot_blur = blur(&teapot_pass, 6, 0.2);
    let vignette = radius.mul(1.35).saturate().one_minus();
    let mut pipeline = RenderPipeline::new();
    pipeline.output_node = Some(
        scene_pass
            .node()
            .add(scene_blur.node().mul(0.1))
            .mul(vignette)
            .add(teapot_pass.node().mul(10.).add(teapot_blur.node())),
    );
    renderer.compute(&init).unwrap();
    App {
        renderer,
        scene,
        camera,
        controls,
        positions,
        settled,
        collision,
        scene_pass,
        teapot_pass,
        update,
        scene_blur,
        teapot_blur,
        pipeline,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera.borrow_mut(), None);
    app.collision
        .update(&mut app.renderer, &mut app.scene.borrow_mut(), &app.update);
    app.scene_blur.render(&mut app.renderer);
    app.teapot_blur.render(&mut app.renderer);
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
        .unwrap_or_else(|| "target/webgpu_compute_particles_snow.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
