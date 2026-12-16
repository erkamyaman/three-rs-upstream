//! Port of three.js/examples/webgpu_materials_matcap.html.
//! The host can replace the matcap at runtime with set_matcap. Browser file
//! drop and the inspector widgets are outside the render loop.
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{ExrLoader, GltfLoader};
use three_rs::materials::ToneMapping;
use three_rs::nodes::tsl::{
    matcap_uv_with_normal, normal_map_scaled, texture, texture_sample, vec2,
};
use three_rs::{
    Color, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters,
    Scene, Texture, TextureLoader,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub mesh: ObjectRef,
    pub normal: Texture,
}

pub fn init() -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 100.);
    camera.node.borrow_mut().position.set(0., 0., 13.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.enable_zoom = false;
    controls.enable_pan = false;
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    let scene = Scene::new();
    let assets = three_rs::testing::three_js_dir().join("examples");
    let matcap = ExrLoader
        .load(assets.join("textures/matcaps/040full.exr"))
        .unwrap();
    let model = assets.join("models/gltf/LeePerrySmith");
    let normal = TextureLoader::new()
        .load(model.join("Infinite-Level_02_Tangent_SmoothUV.jpg"))
        .unwrap();
    let gltf = GltfLoader::load(model.join("LeePerrySmith.glb")).unwrap();
    let mesh = gltf.scene.children()[0].clone();
    mesh.borrow_mut().position.y = -0.25;
    scene.add(&mesh);
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        mesh,
        normal,
    };
    set_matcap(&mut app, &matcap, Color::from_hex(0xffffff));
    app
}

pub fn set_matcap(app: &mut App, map: &Texture, tint: Color) {
    let mut material = MeshBasicNodeMaterial::new();
    let normal = normal_map_scaled(texture(&app.normal), vec2(1., 1.));
    material.color_node = Some(
        texture_sample(map, matcap_uv_with_normal(normal))
            .rgb()
            .mul(tint),
    );
    app.mesh
        .borrow_mut()
        .mesh_mut()
        .expect("head mesh")
        .material = Some(material);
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_matcap.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
