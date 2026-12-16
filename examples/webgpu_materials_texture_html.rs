//! A real DOM element on a rotating rounded mesh. Only the 2D element is
//! painted by headless Chromium. The native renderer maps it in 3D, computes
//! the environment and raycasts the pointer back to the interactive controls.
#[path = "html_texture/paint.rs"]
mod paint;
use paint::Painter;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::rounded_box_geometry;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::{
    Color, ColorSpace, Mesh, MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Raycaster,
    Renderer, RendererParameters, RoomEnvironment, Scene, Texture, ToneMapping, Vector2,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub mesh: ObjectRef,
    pub scene: Scene,
    painter: Painter,
    texture: Texture,
    start: f64,
    pub dimensions: (u32, u32),
    pub pointer_active: bool,
}
pub fn init() -> App {
    let mut painter =
        Painter::start().expect("HTMLTexture needs Node and Puppeteer in the three.js checkout");
    let (width, height, rgba) = painter
        .paint(0.)
        .expect("HTMLTexture failed to paint the original element. Check THREE_JS_DIR and CHROME.");
    let camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 1., 2000.);
    camera.node.borrow_mut().position.z = 500.;
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0xaaaaaa));
    let mut room = RoomEnvironment::new();
    let env = PmremEnvironment::from_scene(&mut renderer, &mut room, 0.02).unwrap();
    scene.environment = Some(env.handle());
    let texture = Texture::new(width, height, Some(rgba));
    texture.set_color_space(ColorSpace::Srgb);
    let mut mat = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0., 0.5);
    mat.map = Some(texture.clone());
    let mesh = Mesh::new(
        Rc::new(rounded_box_geometry(200., 200., 200., 10, 10.)),
        mat,
    );
    scene.add(&mesh);
    App {
        renderer,
        camera,
        scene,
        texture,
        mesh,
        painter,
        start: three_rs::utils::now_ms(),
        dimensions: (width, height),
        pointer_active: false,
    }
}

/// A miss must clear hover and focus, even if the old face has moved away.
pub fn pointer(app: &mut App, x: f64, y: f64, click: bool) {
    let (w, h) = app.renderer.size();
    let mut ray = Raycaster::default();
    ray.set_from_camera(&Vector2::new(x * 2. / w - 1., 1. - y * 2. / h), &app.camera);
    let uv = ray
        .intersect_object(&app.mesh, false)
        .first()
        .and_then(|i| i.uv);
    let (w, h) = app.dimensions;
    let (px, py) = uv
        .map(|p| (p.x * f64::from(w), (1. - p.y) * f64::from(h)))
        .unwrap_or((f64::from(w) + 1., 0.));
    if click {
        app.pointer_active = uv.is_some();
    }
    app.painter.queue(serde_json::json!([
        if click { "click" } else { "hover" },
        px,
        py
    ]));
}
pub fn key(app: &mut App, text: &str) {
    if !app.pointer_active {
        return;
    }
    if text == "\u{8}" {
        app.painter.queue(serde_json::json!(["erase"]));
    } else if !text.chars().any(char::is_control) {
        app.painter.queue(serde_json::json!(["text", text]));
    }
}
fn draw(app: &mut App, time: f64) {
    app.mesh.borrow_mut().set_rotation(
        (time * 0.0005).sin() * 0.5,
        (time * 0.0008).cos() * 0.5,
        0.,
    );
    app.renderer.render(&app.scene, &mut app.camera);
}
/// Explicit clock and paint completion for tests and single-frame exports.
pub fn render_at(app: &mut App, time: f64) {
    let (w, h, rgba) = app.painter.paint(time).expect("HTML paint");
    assert_eq!(app.dimensions, (w, h));
    app.texture.set_data(rgba);
    draw(app, time);
}
pub fn animate(app: &mut App) {
    let t = three_rs::utils::now_ms() - app.start;
    if let Some(pixels) = app.painter.next(t).expect("HTML painter disconnected") {
        app.texture.set_data(pixels);
    }
    draw(app, t);
}
pub fn resize(app: &mut App, w: f64, h: f64) {
    app.camera.aspect = w / h;
    app.camera.update_projection_matrix();
    app.renderer.set_size(w, h);
}
pub fn controls(_: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}
fn main() {
    let mut app = init();
    render_at(&mut app, 0.);
    let (w, h, rgba) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_texture_html.png".to_owned());
    three_rs::testing::write_png(&path, w, h, &rgba);
    println!("wrote {path} ({w}x{h})");
}
