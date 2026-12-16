//! Port of webgpu_materials_sss.html. The Bunny's thickness texture
//! colors a second, backlit diffuse lobe on each light.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::FbxLoader;
use three_rs::materials::{MeshSSSNodeMaterial, SubsurfaceScattering};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{texture, uniform_settable, vec3};
use three_rs::nodes::Type;
use three_rs::{
    sphere_geometry, AmbientLight, Color, DirectionalLight, Mesh, MeshBasicNodeMaterial, ObjectRef,
    PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene, TextureLoader,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub model: ObjectRef,
    pub distortion: SettableValue,
    pub ambient: SettableValue,
    pub attenuation: SettableValue,
    pub power: SettableValue,
    pub scale: SettableValue,
}

fn point(color: u32, intensity: f64, distance: f64, x: f64, y: f64, z: f64) -> ObjectRef {
    let color = Color::from_hex(color);
    let mut material = MeshBasicNodeMaterial::new();
    material.color = color;
    let marker = Mesh::new(Rc::new(sphere_geometry(4., 8, 8)), material);
    let light = PointLight::new(color, intensity, distance);
    light.borrow_mut().light_mut().unwrap().decay = 0.;
    marker.add(&light);
    marker.borrow_mut().position.set(x, y, z);
    marker
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 5000.);
    camera.node.borrow_mut().position.set(0., 300., 1600.);
    let scene = Scene::new();
    scene.add(&AmbientLight::new(Color::from_hex(0xc1c1c1), 1.));
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 0.03);
    light.borrow_mut().position.set(0., 0.5, 0.5).normalize();
    scene.add(&light);
    scene.add(&point(0xc1c1c1, 4., 300., 0., -50., 350.));
    scene.add(&point(0xc1c100, 0.75, 500., -100., 20., -260.));
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 500.;
    controls.max_distance = 3000.;

    let base = three_rs::testing::three_js_dir().join("examples/models/fbx");
    let thickness = TextureLoader::new()
        .load(base.join("bunny_thickness.jpg"))
        .unwrap();
    let mut material = MeshSSSNodeMaterial::physical(Color::new(1., 0.2, 0.2), 0.3, 0.);
    let uniform = |value| uniform_settable(Type::F32, vec![value]);
    let (distortion_node, distortion) = uniform(0.1);
    let (ambient_node, ambient) = uniform(0.4);
    let (attenuation_node, attenuation) = uniform(0.8);
    let (power_node, power) = uniform(2.);
    let (scale_node, scale) = uniform(16.);
    material.subsurface = Some(SubsurfaceScattering {
        color: texture(&thickness).rgb().mul(vec3(0.5, 0.3, 0.)),
        distortion: distortion_node,
        ambient: ambient_node,
        attenuation: attenuation_node,
        power: power_node,
        scale: scale_node,
    });
    let fbx = FbxLoader::new()
        .load(base.join("stanford-bunny.fbx"))
        .unwrap();
    let model = fbx.scene.children()[0].clone();
    {
        let mut bunny = model.borrow_mut();
        bunny.position.set(0., 0., 10.);
        bunny.scale.set_scalar(1.);
        bunny.mesh_mut().unwrap().material = Some(material);
    }
    scene.add(&model);
    App {
        renderer,
        camera,
        scene,
        controls,
        model,
        distortion,
        ambient,
        attenuation,
        power,
        scale,
    }
}

pub fn animate(app: &mut App) {
    app.model
        .borrow_mut()
        .set_rotation(0., three_rs::utils::now_ms() / 5000., 0.);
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
        .unwrap_or_else(|| "target/webgpu_materials_sss.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
