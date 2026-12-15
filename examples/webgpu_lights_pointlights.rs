//! Port of three.js/examples/webgpu_lights_pointlights.html. Each triangle
//! of Walt's head becomes a tetrahedron. Two moving point lights illuminate
//! the mesh and push nearby vertices out along the original face normals.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::loaders::ObjLoader;
use three_rs::math::Plane;
use three_rs::nodes::tsl::{
    attribute, distance, float, max, model_world_matrix_inverse, position_local, time, to_var,
    uniform_object, vec4_join,
};
use three_rs::nodes::Type;
use three_rs::testing::DeterministicRandom;
use three_rs::{
    sphere_geometry, AmbientLight, BufferGeometry, Color, Mesh, MeshBasicNodeMaterial,
    MeshPhongNodeMaterial, ObjectRef, PerspectiveCamera, PointLight, Renderer, RendererParameters,
    Scene, Timer,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub timer: Timer,
    pub lights: [ObjectRef; 2],
    pub mesh: ObjectRef,
}

fn create_geometry(source: &BufferGeometry) -> BufferGeometry {
    let positions = source.get_attribute("position").unwrap();
    let count = positions.count() * 4;
    let mut vertices = Vec::with_capacity(count * 3);
    let mut times = Vec::with_capacity(count);
    let mut seeds = Vec::with_capacity(count);
    let mut displace_normal = Vec::with_capacity(count * 3);
    let mut random = DeterministicRandom::new();
    let mut plane = Plane::default();

    for i in (0..positions.count()).step_by(3) {
        let v0 = positions.get_vector3(i);
        let v1 = positions.get_vector3(i + 1);
        let v2 = positions.get_vector3(i + 2);
        plane.set_from_coplanar_points(&v0, &v1, &v2);
        let mut v3 = v0;
        v3.add(&v1).add(&v2).divide_scalar(3.).sub(&plane.normal);

        // All four faces move as one, while retaining separate shading normals.
        let t = random.next() as f32;
        let s = random.next() as f32;
        let normal = plane.normal.to_array().map(|n| n as f32);
        for v in [v0, v1, v2, v3, v1, v0, v3, v2, v1, v3, v0, v2] {
            vertices.extend(v.to_array().map(|x| x as f32));
            times.push(t);
            seeds.push(s);
            displace_normal.extend(normal);
        }
    }

    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
    geometry.set_attribute("time", BufferAttribute::new(times, 1));
    geometry.set_attribute("seed", BufferAttribute::new(seeds, 1));
    geometry.set_attribute("displaceNormal", BufferAttribute::new(displace_normal, 3));
    geometry.compute_vertex_normals();
    geometry
}

fn create_material(lights: &[ObjectRef; 2]) -> MeshPhongNodeMaterial {
    let influence = |light: &ObjectRef| {
        // Like uniform(light.position), read the live position at draw time.
        let light = light.clone();
        let effector = uniform_object(Type::Vec3, move |_| {
            light.borrow().position.to_array().to_vec()
        });
        let local = model_world_matrix_inverse()
            .mul(vec4_join(vec![to_var(None, effector), float(1.)]))
            .xyz();
        max(0., float(20.).sub(distance(position_local(), local))).div(2.)
    };
    let local_time = attribute("time", Type::F32).add(time());
    let s = local_time
        .mul(2.)
        .add(attribute("seed", Type::F32))
        .sin()
        .mul(0.5)
        .abs()
        .add(influence(&lights[0]))
        .add(influence(&lights[1]));
    let mut material = MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
    material.position_node =
        Some(position_local().add(attribute("displaceNormal", Type::Vec3).mul(s)));
    material
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.z = 100.;
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0));
    let timer = Timer::new();

    let sphere = Rc::new(sphere_geometry(0.5, 16, 8));
    let lights = [0xff0040, 0x0040ff].map(|hex| {
        let color = Color::from_hex(hex);
        let light = PointLight::new(color, 2000., 0.);
        let mut marker = MeshBasicNodeMaterial::new();
        marker.color = color;
        light.add(&Mesh::new(sphere.clone(), marker));
        scene.add(&light);
        light
    });
    scene.add(&AmbientLight::new(Color::from_hex(0xaaaaaa), 0.1));

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;

    let path = three_rs::testing::three_js_dir().join("examples/models/obj/walt/WaltHead.obj");
    let group = ObjLoader::new().load(path).unwrap().group;
    let mesh = group.borrow().children[0].clone();
    let geometry = create_geometry(mesh.borrow().geometry().unwrap());
    let mesh = Mesh::new(Rc::new(geometry), create_material(&lights));
    mesh.borrow_mut().scale.multiply_scalar(0.8);
    mesh.borrow_mut().position.y = -30.;
    scene.add(&mesh);

    App {
        renderer,
        scene,
        camera,
        controls,
        timer,
        lights,
        mesh,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let t = app.timer.get_elapsed() * 0.5;
    app.controls.update(&mut app.camera, None);
    app.lights[0].borrow_mut().position.set(
        t.sin() * 20.,
        (t * 0.75).cos() * -30.,
        (t * 0.5).cos() * 20.,
    );
    app.lights[1].borrow_mut().position.set(
        (t * 0.5).cos() * 20.,
        (t * 0.75).sin() * -30.,
        t.sin() * 20.,
    );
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
        .unwrap_or_else(|| "target/webgpu_lights_pointlights.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
