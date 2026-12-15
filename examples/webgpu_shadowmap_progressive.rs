//! webgpu_shadowmap_progressive.html. Four independently jittered shadow
//! cameras contribute to a running light map in the model's UV space.
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use three_rs::addons::controls::{OrbitControls, TransformControls, TransformPointerEvent};
use three_rs::addons::progressive_light_map::ProgressiveLightMap;
use three_rs::loaders::GltfLoader;
use three_rs::testing::DeterministicRandom;
use three_rs::{
    plane_geometry, Background, Color, DirectionalLight, Fog, Group, Mesh, MeshPhongNodeMaterial,
    ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const LIGHT_COUNT: usize = 4;

pub struct App {
    pub camera: PerspectiveCamera,
    pub renderer: Renderer,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub transforms: [TransformControls; 2],
    pub object: ObjectRef,
    pub light_origin: ObjectRef,
    pub lights: [ObjectRef; LIGHT_COUNT],
    pub light_map: ProgressiveLightMap,
    pub enabled: bool,
    pub blur_edges: bool,
    pub blend_window: f64,
    pub light_radius: f64,
    pub ambient_weight: f64,
    pub debug_plane: ObjectRef,
    random: DeterministicRandom,
}

fn transform(scene: &Scene, object: &ObjectRef) -> TransformControls {
    let mut helper = TransformControls::new();
    helper.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    helper.attach(object);
    scene.add(helper.get_helper());
    helper
}

pub fn init() -> App {
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.shadow_map_enabled = true;
    let mut camera = PerspectiveCamera::new(70., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(0., 100., 200.);
    let mut scene = Scene::new();
    let gray = Color::from_hex(0x949494);
    scene.background = Some(Background::Color(gray));
    scene.fog = Some(Fog::new(gray, 1000., 3000.).into());
    let light_origin = Group::new();
    light_origin.borrow_mut().position.set(60., 150., 100.);
    scene.add(&light_origin);
    let first = transform(&scene, &light_origin);
    let lights = std::array::from_fn(|i| {
        let light = DirectionalLight::new(Color::from_hex(0xffffff), PI / LIGHT_COUNT as f64);
        {
            let mut node = light.borrow_mut();
            node.name = format!("Dir. Light {i}");
            node.position.set(200., 200., 200.);
            node.cast_shadow = true;
            let shadow = node.light_mut().unwrap().shadow.as_mut().unwrap();
            shadow.camera.set_near(100.);
            shadow.camera.set_far(5000.);
            shadow.camera.set_bounds(-150., 150., 150., -150.);
            shadow.map_size.set(1024., 1024.);
        }
        light
    });
    let material = || MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
    let ground = Mesh::new(Rc::new(plane_geometry(600., 600., 1, 1)), material());
    ground.borrow_mut().position.y = -0.1;
    ground.borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&ground);
    let mut receivers = vec![ground];
    let path =
        three_rs::testing::three_js_dir().join("examples/models/gltf/ShadowmappableMesh.glb");
    let object = GltfLoader::load(path).unwrap().scene.children()[0].clone();
    object.traverse(&mut |child| {
        let mut obj = child.borrow_mut();
        if let Some(mesh) = obj
            .mesh_mut()
            .filter(|m| m.geometry.get_attribute("uv").is_some())
        {
            mesh.material = Some(material());
            receivers.push(child.clone());
        } else {
            // The second primitive of this GLB is an untextured line list.
            obj.layers.disable_all();
        }
    });
    let light_map = ProgressiveLightMap::new(&mut renderer, 1024, &receivers, &lights).unwrap();
    scene.add(&object);
    object.borrow_mut().scale.set_scalar(2.);
    object.borrow_mut().position.set(0., -16., 0.);
    let second = transform(&scene, &object);
    let target = Group::new();
    target.borrow_mut().position.set(0., 20., 0.);
    for light in &lights {
        light.borrow_mut().light_mut().unwrap().target = Some(target.clone());
    }
    object.add(&target);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.damping_factor = 0.05;
    controls.screen_space_panning = true;
    controls.min_distance = 100.;
    controls.max_distance = 500.;
    controls.max_polar_angle = PI / 1.5;
    controls.target.set(0., 100., 0.);
    let debug_plane = light_map.debug_plane();
    debug_plane.borrow_mut().visible = false;
    scene.add(&debug_plane);
    App {
        renderer,
        scene,
        camera,
        controls,
        transforms: [first, second],
        object,
        light_origin,
        lights,
        light_map,
        enabled: true,
        blur_edges: true,
        blend_window: 200.,
        light_radius: 50.,
        ambient_weight: 0.5,
        debug_plane,
        random: DeterministicRandom::new(),
    }
}

pub fn pointer_down(app: &mut App, event: &TransformPointerEvent) {
    for helper in &mut app.transforms {
        helper.on_pointer_down(event, &mut app.camera);
    }
    app.controls.enabled = !app.transforms.iter().any(TransformControls::dragging);
}
pub fn pointer_move(app: &mut App, event: &TransformPointerEvent) {
    for helper in &mut app.transforms {
        helper.on_pointer_move(event, &mut app.camera);
    }
}
pub fn pointer_up(app: &mut App, event: &TransformPointerEvent) {
    for helper in &mut app.transforms {
        helper.on_pointer_up(event);
    }
    app.controls.enabled = true;
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    if app.enabled {
        app.light_map.update(
            &mut app.renderer,
            &mut app.camera,
            app.blend_window,
            app.blur_edges,
        );
    }
    // As on the page, the new light positions affect the *next* bake.
    let origin = app.light_origin.borrow().position;
    let center = app.object.borrow().position;
    let rng = &mut app.random;
    for light in &app.lights {
        let mut light = light.borrow_mut();
        if rng.next() > app.ambient_weight {
            light.position.set(
                origin.x + rng.next() * app.light_radius,
                origin.y + rng.next() * app.light_radius,
                origin.z + rng.next() * app.light_radius,
            );
        } else {
            // Keep the page's five-decimal constant for the sample angles.
            #[allow(clippy::approx_constant)]
            const PAGE_PI: f64 = 3.14159;
            let lambda = (2. * rng.next() - 1.).acos() - PAGE_PI / 2.;
            let phi = 2. * PAGE_PI * rng.next();
            light.position.set(
                lambda.cos() * phi.cos() * 300. + center.x,
                (lambda.cos() * phi.sin() * 300.).abs() + center.y + 20.,
                lambda.sin() * 300. + center.z,
            );
        }
    }
    app.scene.update_matrix_world();
    for helper in &mut app.transforms {
        helper.update(&mut app.camera);
    }
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
    for helper in &mut app.transforms {
        helper.set_element_size(width, height);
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_shadowmap_progressive.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
