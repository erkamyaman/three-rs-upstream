//! The default model from webgpu_gaussian_splat, Lion by Renaud
//! (https://superspl.at/scene/56155c3f, CC BY 4.0). Load the upstream asset
//! locally. The two alternate formats and the inspector are not included.
#[path = "gaussian_splat/billboards.rs"]
mod billboards;
#[path = "gaussian_splat/spz.rs"]
pub mod spz;
use billboards::Draw;
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{FileData, FileLoader, ResponseType};
use three_rs::{PerspectiveCamera, Renderer, RendererParameters, Vector3};

pub const DPR: f64 = 1.;
pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub struct App {
    pub renderer: Renderer,
    pub controls: OrbitControls,
    pub camera: PerspectiveCamera,
    pub points: Vec<spz::Splat>,
    pub center: Vector3,
    pub radius: f64,
    pub hit: Option<Vector3>,
    press: Option<(f64, f64)>,
    draw: Option<Draw>,
}
pub fn init() -> App {
    let f = FileLoader::new()
        .set_response_type(ResponseType::ArrayBuffer)
        .load(three_rs::testing::three_js_dir().join("examples/models/spz/lion.v3.spz"))
        .unwrap();
    let FileData::ArrayBuffer(bytes) = f.as_ref() else {
        unreachable!()
    };
    let points = spz::decode(bytes).expect("invalid lion.v3.spz");
    let (center, radius) = spz::bounds(&points, false);
    let distance = radius / 25f64.to_radians().sin();
    let mut camera = PerspectiveCamera::new(
        50.,
        INNER_WIDTH / INNER_HEIGHT,
        (distance / 1000.).max(0.001),
        (distance * 10.).max(10.),
    );
    camera
        .node
        .borrow_mut()
        .position
        .set(0., 0.2, 1.)
        .normalize()
        .multiply_scalar(distance * 1.15)
        .add(&center);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.min_distance = radius * 1.1;
    controls.max_distance = radius * 8.;
    controls.target = center;
    controls.update(&mut camera, None);
    let (center, radius) = spz::bounds(&points, true);
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        controls,
        camera,
        points,
        center,
        radius,
        draw: None,
        hit: None,
        press: None,
    }
}
pub fn pointer_down(app: &mut App, x: f64, y: f64) {
    app.press = Some((x, y));
}
pub fn pointer_up(app: &mut App, x: f64, y: f64) {
    let Some((x0, y0)) = app.press.take() else {
        return;
    };
    if (x - x0).hypot(y - y0) > 4. {
        return;
    }
    let (w, h) = app.renderer.size();
    let mut ray = three_rs::Raycaster::default();
    app.camera.update_matrix_world();
    ray.set_from_camera(
        &three_rs::Vector2::new(2. * x / w - 1., 1. - 2. * y / h),
        &app.camera,
    );
    app.hit = spz::pick(&app.points, &ray.ray);
}
pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.camera.update_matrix_world();
    let draw = app
        .draw
        .get_or_insert_with(|| Draw::new(&app.renderer, &app.points));
    draw.draw(
        &mut app.renderer,
        &app.camera,
        &app.points,
        app.center,
        app.radius,
        app.hit,
    );
}
pub fn resize(app: &mut App, w: f64, h: f64) {
    app.camera.aspect = w / h;
    app.camera.update_projection_matrix();
    app.controls.set_element_size(w, h);
    app.draw = None;
    app.renderer.set_size(w, h);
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
        .unwrap_or_else(|| "target/webgpu_gaussian_splat.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
