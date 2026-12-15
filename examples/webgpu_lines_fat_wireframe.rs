//! Port of `three.js/examples/webgpu_lines_fat_wireframe.html`.
//!
//! Render a five-pixel wireframe twice, once at full size and once in the
//! square inset with a second camera. The page's hidden thin-line alternative
//! is part of the scene. The browser inspector and GUI are omitted.

use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::lines::{Wireframe, WireframeGeometry2};
use three_rs::geometries::{icosahedron_geometry, wireframe_geometry};
use three_rs::nodes::NodeRef;
use three_rs::{
    Background, Color, Line2NodeMaterial, LineBasicNodeMaterial, LineSegments, PerspectiveCamera,
    Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub camera2: PerspectiveCamera,
    pub controls: OrbitControls,
    background_node: NodeRef,
    inner_width: f64,
    inner_height: f64,
}

pub fn init() -> App {
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_clear_color(Color::from_hex(0x000000), 1.0);

    let scene = Scene::new();
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(-50., 0., 50.);
    let camera2 = PerspectiveCamera::new(40., 1., 1., 1000.);
    camera2.node.borrow_mut().position = camera.node.borrow().position;

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 10.;
    controls.max_distance = 500.;

    let geo = icosahedron_geometry(20., 1);
    let geometry = WireframeGeometry2::new(&geo);
    let color = Color::from_hex(0x4080ff);
    let mut mat_line = Line2NodeMaterial::line2(color);
    mat_line.linewidth = 5.;
    let wireframe = Wireframe::new(&geometry, mat_line);
    Wireframe::compute_line_distances(&wireframe);
    scene.add(&wireframe);

    let thin = LineSegments::new(
        Rc::new(wireframe_geometry(&geo)),
        LineBasicNodeMaterial::line(color),
    );
    LineSegments::compute_line_distances(&thin);
    thin.borrow_mut().visible = false;
    scene.add(&thin);

    App {
        renderer,
        scene,
        camera,
        camera2,
        controls,
        background_node: Color::from_hex(0x222222).into(),
        inner_width: INNER_WIDTH,
        inner_height: INNER_HEIGHT,
    }
}

pub fn animate(app: &mut App) {
    app.renderer
        .set_viewport(0., 0., app.inner_width, app.inner_height);
    app.renderer.auto_clear = true;
    app.scene.background = None;
    app.scene.node.borrow_mut().name = "Scene".into();
    app.renderer.render(&app.scene, &mut app.camera);

    // Viewports use bottom-left coordinates. Leave twenty pixels above and
    // to the left of the square, and keep the main view outside the scissor.
    let inset = app.inner_height / 4.;
    let y = app.inner_height - inset - 20.;
    app.renderer.clear_depth();
    app.renderer.set_scissor_test(true);
    app.renderer.set_scissor(20., y, inset, inset);
    app.renderer.set_viewport(20., y, inset, inset);
    {
        let camera = app.camera.node.borrow();
        let mut camera2 = app.camera2.node.borrow_mut();
        camera2.position = camera.position;
        camera2.quaternion = camera.quaternion;
    }
    app.renderer.auto_clear = false;
    app.scene.background = Some(Background::Node(app.background_node.clone()));
    app.scene.node.borrow_mut().name = "Scene [ Scissor ]".into();
    app.renderer.render(&app.scene, &mut app.camera2);
    app.renderer.set_scissor_test(false);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.inner_width = width;
    app.inner_height = height;
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.camera2.aspect = 1.;
    app.camera2.update_projection_matrix();
    app.controls.set_element_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_lines_fat_wireframe.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
