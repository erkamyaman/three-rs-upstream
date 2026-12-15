//! Port of three.js examples/webgpu_compute_geometry.html.
//! The jelly kernel writes a per-vertex storage buffer. The draw consumes
//! that buffer directly while picking keeps using the original geometry.

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::GltfLoader;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    attribute_array, compute_node, distance, float, if_then, instance_index, object_world_matrix,
    screen_uv, storage_f32, uniform_settable, vec4_join, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::{
    Background, Color, MeshNormalNodeMaterial, ObjectRef, PerspectiveCamera, Raycaster, Renderer,
    RendererParameters, Scene, Vector2,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub jelly: Jelly,
    raycaster: Raycaster,
}

pub struct Jelly {
    pub positions: StorageArray,
    pub elasticity: SettableValue,
    pub damping: SettableValue,
    pub brush_size: SettableValue,
    pub brush_strength: SettableValue,
    pointer: SettableValue,
}

fn jelly(mesh: &ObjectRef) -> (NodeRef, Jelly) {
    let geometry = mesh.borrow().geometry().expect("head geometry").clone();
    let base = storage_f32(
        &geometry.position().expect("head positions").array(),
        Type::Vec3,
    );
    let count = base.count();
    let positions = attribute_array(count, Type::Vec3);
    let speed = attribute_array(count, Type::Vec3);
    let rest = base.element(instance_index());
    let position = positions.element(instance_index());
    let velocity = speed.element(instance_index());

    let (pointer, pointer_value) = uniform_settable(Type::Vec4, vec![0.; 4]);
    let (elasticity, elasticity_value) = uniform_settable(Type::F32, vec![0.4]);
    let (damping, damping_value) = uniform_settable(Type::F32, vec![0.94]);
    let (size, brush_size) = uniform_settable(Type::F32, vec![0.25]);
    let (strength, brush_strength) = uniform_settable(Type::F32, vec![0.22]);

    let init = ComputeFlow::new(vec![position.assign(&rest)], count);
    let world = object_world_matrix(mesh)
        .mul(vec4_join(vec![position.clone(), float(1.)]))
        .xyz();
    let direction = pointer.xyz().sub(&world).normalize();
    let power = size
        .sub(distance(&world, pointer.xyz()))
        .max(0.)
        .mul(strength);
    let pinch = if_then(
        pointer.w().equal(1.),
        vec![position.add_assign(direction.mul(power))],
    );
    let force = elasticity
        .mul(distance(&rest, &position))
        .mul(rest.sub(&position));
    let mut update = ComputeFlow::new(
        vec![
            pinch,
            velocity.add_assign(force),
            velocity.mul_assign(damping),
            position.add_assign(velocity),
        ],
        count,
    );
    update.name = Some("Update Jelly".into());
    update.on_init = Some(Box::new(init));

    // The page sets geometryNode and reads storagePosition in positionNode.
    // compute_node schedules the same dispatch before reading this attribute.
    let node = compute_node(update, positions.to_attribute());
    (
        node,
        Jelly {
            positions,
            pointer: pointer_value,
            elasticity: elasticity_value,
            damping: damping_value,
            brush_size,
            brush_strength,
        },
    )
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 10.);
    camera.node.borrow_mut().position.z = 1.;
    let mut scene = Scene::new();
    let color = screen_uv()
        .y()
        .mix(Color::from_hex(0x9f87f7), Color::from_hex(0xf2cdcd));
    let vignette = distance(screen_uv(), float(0.5))
        .remap_clamp(0.3, 0.8, 0., 1.)
        .one_minus();
    scene.background = Some(Background::Node(
        color.mul(vignette.mul(float(4.).mul(Color::from_hex(0xa78ff6)))),
    ));

    let path = three_rs::testing::three_js_dir()
        .join("examples/models/gltf/LeePerrySmith/LeePerrySmith.glb");
    let gltf = GltfLoader::load(path).expect("LeePerrySmith.glb");
    let mesh = gltf.scene.children()[0].clone();
    let (position, jelly) = jelly(&mesh);
    let mut material = MeshNormalNodeMaterial::normal();
    material.position_node = Some(position);
    mesh.borrow_mut().scale.set_scalar(0.1);
    mesh.borrow_mut().mesh_mut().expect("head mesh").material = Some(material);
    scene.add(&mesh);

    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 0.7;
    controls.max_distance = 2.;

    App {
        renderer,
        scene,
        camera,
        controls,
        jelly,
        raycaster: Raycaster::default(),
    }
}

pub fn pointer_move(app: &mut App, client_x: f64, client_y: f64, width: f64, height: f64) {
    let coords = Vector2::new(client_x / width * 2. - 1., 1. - client_y / height * 2.);
    app.raycaster.set_from_camera(&coords, &app.camera);
    let hits = app.raycaster.intersect_object(&app.scene.node, true);
    if let Some(hit) = hits.first() {
        let p = hit.point;
        app.jelly.pointer.set(vec![p.x, p.y, p.z, 1.]);
    } else {
        let mut pointer = app.jelly.pointer.get();
        pointer[3] = 0.;
        app.jelly.pointer.set(pointer);
    }
}

pub fn animate(app: &mut App) {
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
        .unwrap_or_else(|| "target/webgpu_compute_geometry.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
