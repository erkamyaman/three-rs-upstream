//! Port of three.js/examples/webgpu_cubemap_dynamic.html. The sphere samples
//! a filtered, six-face capture of the other two objects on every frame.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::{icosahedron_geometry, torus_knot_geometry};
use three_rs::loaders::HdrCubeTextureLoader;
use three_rs::materials::ToneMapping;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::objects::Background;
use three_rs::{
    box_geometry, Color, CubeCamera, CubeRenderTarget, Mesh, MeshStandardNodeMaterial, MinFilter,
    ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene, TextureFilter,
    TextureLoader, TextureType,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub sphere: ObjectRef,
    pub cube: ObjectRef,
    pub torus: ObjectRef,
    pub probe: CubeCamera,
    pub reflected: PmremEnvironment,
    pub sky: PmremEnvironment,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.z = 75.;
    let mut scene = Scene::new();
    let textures = three_rs::testing::three_js_dir().join("examples/textures");
    let uv = TextureLoader::new()
        .load(textures.join("uv_grid_opengl.jpg"))
        .unwrap();
    let pisa = HdrCubeTextureLoader::new()
        .set_path(textures.join("cube/pisaHDR"))
        .load(["px.hdr", "nx.hdr", "py.hdr", "ny.hdr", "pz.hdr", "nz.hdr"])
        .unwrap();
    pisa.set_filters(MinFilter::LinearMipmapLinear, TextureFilter::Linear);
    let sky = PmremEnvironment::new(&pisa);
    scene.background = Some(Background::CubeTexture(pisa));
    scene.environment = Some(sky.handle());
    let target = CubeRenderTarget::new(256, TextureType::HalfFloat).unwrap();
    target
        .texture
        .set_filters(MinFilter::LinearMipmapLinear, TextureFilter::Linear);
    target.texture.set_generate_mipmaps(true);
    let reflected = PmremEnvironment::new(&target.texture);
    let probe = CubeCamera::new(1., 1000., target);
    let white = Color::from_hex(0xffffff);
    let mut metal = MeshStandardNodeMaterial::standard(white, 0.05, 1.);
    metal.pmrem_env = Some(reflected.handle());
    let sphere = Mesh::new(Rc::new(icosahedron_geometry(15., 8)), metal);
    scene.add(&sphere);
    let mut paint = MeshStandardNodeMaterial::standard(white, 0.1, 0.);
    paint.map = Some(uv);
    let cube = Mesh::new(Rc::new(box_geometry(15., 15., 15., 1, 1, 1)), paint.clone());
    scene.add(&cube);
    paint.pmrem_env = Some(sky.handle());
    let torus = Mesh::new(Rc::new(torus_knot_geometry(8., 3., 128, 16, 2., 3.)), paint);
    scene.add(&torus);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    let mut controls = OrbitControls::new(&mut camera);
    controls.auto_rotate = true;
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        scene,
        camera,
        controls,
        sphere,
        cube,
        torus,
        probe,
        reflected,
        sky,
    }
}

pub fn capture(app: &mut App) {
    app.sky.update(&mut app.renderer).unwrap();
    let visible = app.sphere.borrow().visible;
    app.sphere.borrow_mut().visible = false;
    app.probe.update(&mut app.renderer, &mut app.scene);
    app.sphere.borrow_mut().visible = visible;
    app.reflected.update(&mut app.renderer).unwrap();
}

pub fn animate(app: &mut App) {
    let t = three_rs::utils::now_ms() / 1000.;
    for (object, phase) in [(&app.cube, t), (&app.torus, t + 10.)] {
        let mut obj = object.borrow_mut();
        obj.position
            .set(phase.cos() * 30., phase.sin() * 30., phase.sin() * 30.);
        let r = obj.rotation;
        obj.set_rotation(r.x + 0.02, r.y + 0.03, r.z);
    }
    capture(app);
    app.controls.update(&mut app.camera, None);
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
        .unwrap_or_else(|| "target/webgpu_cubemap_dynamic.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
