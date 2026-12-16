//! Three's webgpu_skinning_instancing.html. Each skinned primitive shares its
//! pose across 30 transforms. Per-instance colors and metalness oscillate and
//! linear depth controls the two-pass Gaussian blur.
use std::cell::RefCell;
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::GltfLoader;
use three_rs::materials::instanced_range;
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::tsl::{color, float, mix, osc_sine, time};
use three_rs::objects::InstancedBufferAttribute;
use three_rs::{
    pass, plane_geometry, Color, Matrix4, Mesh, MeshBasicNodeMaterial, MeshStandardNodeMaterial,
    PassNode, PerspectiveCamera, PointLight, RenderPipeline, Renderer, RendererParameters, Scene,
    Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const COUNT: usize = 30;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene_pass: PassNode,
    pub blur_pass: GaussianBlurNode,
    pub render_pipeline: RenderPipeline,
    pub mixer: AnimationMixer,
    timer: Timer,
}

fn transforms() -> InstancedBufferAttribute {
    let mut values = Vec::with_capacity(16 * COUNT);
    for i in 0..COUNT {
        let mut matrix = Matrix4::identity();
        matrix.make_translation(-200. + 70. * (i % 5) as f64, -200. * (i / 5) as f64, 0.);
        values.extend(matrix.elements.map(|v| v as f32));
    }
    InstancedBufferAttribute::new(values, 16)
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.01, 40.);
    camera.node.borrow_mut().position.set(1., 2., 3.);
    camera.look_at(&Vector3::new(0., 1., 0.));
    let scene = Scene::new();
    let timer = Timer::new();
    let center = PointLight::new(Color::from_hex(0xff9900), 1., 100.);
    center.borrow_mut().position.set(0., 4.5, -2.);
    center.borrow_mut().light_mut().unwrap().set_power(400.);
    scene.add(&center);
    let blue = PointLight::new(Color::from_hex(0x0099ff), 1., 100.);
    blue.borrow_mut().light_mut().unwrap().set_power(400.);
    camera.node.add(&blue);
    scene.add(&camera.node);
    let mut ground = plane_geometry(1000., 1000., 1, 1);
    ground.rotate_x(-FRAC_PI_2);
    let mut black = MeshBasicNodeMaterial::new();
    black.color = Color::from_hex(0);
    scene.add(&Mesh::new(Rc::new(ground), black));

    let gltf = GltfLoader::load(
        three_rs::testing::three_js_dir().join("examples/models/gltf/Michelle.glb"),
    )
    .unwrap();
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    gltf.scene.traverse(&mut |object| {
        let mut node = object.borrow_mut();
        if let Some(skin) = node.payload.skinned_mesh_mut() {
            let oscillation = osc_sine(time().mul(0.1));
            let colors = instanced_range(Color::from_hex(0), Color::from_hex(0xffffff), COUNT);
            let metalness = instanced_range(0., 1., COUNT);
            let mut mat = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0.1, 0.);
            mat.metalness_node = Some(mix(float(0.), metalness, oscillation.clone()));
            mat.color_node = Some(mix(color(0xffffff), colors, oscillation));
            skin.mesh.material = Some(mat);
            skin.instance_matrix = Some(transforms());
            skin.mesh.count = Some(COUNT);
            // A pose's bounding sphere does not include the other 29 copies.
            node.frustum_culled = false;
        }
    });
    scene.add(&gltf.scene);
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let camera = Rc::new(RefCell::new(camera));
    let scene = Rc::new(RefCell::new(scene));
    let scene_pass = pass(scene.clone(), camera.clone());
    scene_pass.texture_node("output");
    let direction = scene_pass
        .linear_depth_node("depth")
        .remap_clamp(0.15, 0.3, 0., 1.);
    let blur_pass = gaussian_blur(
        &scene_pass.texture(),
        Some(direction),
        4,
        GaussianBlurOptions::default(),
    );
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node = Some(blur_pass.node());
    App {
        renderer,
        scene,
        camera,
        scene_pass,
        blur_pass,
        render_pipeline,
        mixer,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.mixer.update(app.timer.update().get_delta());
    app.blur_pass.render(&mut app.renderer);
    app.render_pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_skinning_instancing.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
