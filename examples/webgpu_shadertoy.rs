//! webgpu_shadertoy.html. The two ShaderToy inputs are translated to WGSL
//! ahead of time. No browser-side evaluation or general GLSL parser is needed.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::tsl::{call_wgsl, screen_coordinate, screen_size, time, wgsl_fn};
use three_rs::{
    plane_geometry, ColorSpace, Mesh, MeshBasicNodeMaterial, OrthographicCamera, PerspectiveCamera,
    Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub struct App {
    pub renderer: Renderer,
    pub camera: OrthographicCamera,
    pub scene: Scene,
}

pub fn init() -> App {
    let scene = Scene::new();
    let camera = OrthographicCamera::new(-1., 1., 1., -1., 0., 1.);
    let shader = wgsl_fn(include_str!("shared/shadertoy.wgsl"), vec![]);
    let mut mat = MeshBasicNodeMaterial::new();
    mat.color_node = Some(call_wgsl(
        &shader,
        vec![
            ("coord", screen_coordinate()),
            ("resolution", screen_size()),
            ("seconds", time()),
        ],
    ));
    scene.add(&Mesh::new(Rc::new(plane_geometry(2., 2., 1, 1)), mat));
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_output_color_space(ColorSpace::LinearSrgb);
    App {
        renderer,
        camera,
        scene,
    }
}

pub fn animate(app: &mut App) {
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_shadertoy.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
