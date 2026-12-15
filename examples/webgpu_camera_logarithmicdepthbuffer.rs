//! webgpu_camera_logarithmicdepthbuffer.html. Both cameras frame adjacent
//! windows on the same scene, from a micrometre to a thousand light years.
//! The split, pointer position and zoom speed can change on every frame.
mod panels {
    include!("shared/depth_panels.rs");
}

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::text_geometry::{text_geometry, TextGeometryOptions};
use three_rs::loaders::FontLoader;
use three_rs::testing::DeterministicRandom;
use three_rs::{
    sphere_geometry, AmbientLight, Color, ColorSpace, DirectionalLight, Group, Mesh,
    MeshPhongNodeMaterial, PerspectiveCamera, Renderer, Scene, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

const LABELS: [(f64, f64, &str); 15] = [
    (0.01, 0.0001, "microscopic (1µm)"),
    (0.01, 0.1, "minuscule (1mm)"),
    (0.01, 1., "tiny (1cm)"),
    (1., 1., "child-sized (1m)"),
    (10., 1., "tree-sized (10m)"),
    (100., 1., "building-sized (100m)"),
    (1000., 1., "medium (1km)"),
    (10000., 1., "city-sized (10km)"),
    (3400000., 1., "moon-sized (3,400 Km)"),
    (12000000., 1., "planet-sized (12,000 km)"),
    (1400000000., 1., "sun-sized (1,400,000 km)"),
    (7.47e12, 1., "solar system-sized (50Au)"),
    (9.4605284e15, 1., "gargantuan (1 light year)"),
    (3.08567758e16, 1., "ludicrous (1 parsec)"),
    (1e19, 1., "mind boggling (1000 light years)"),
];

pub struct App {
    pub renderer: Renderer,
    pub cameras: [PerspectiveCamera; 2],
    pub scenes: [Scene; 2],
    pub panels: panels::Panels<2>,
    pub split: f64,
    pub mouse: [f64; 2],
    pub zoom_pos: f64,
    pub zoom_speed: f64,
    min_zoom_speed: f64,
}

fn scenes() -> [Scene; 2] {
    let font = FontLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/fonts/helvetiker_regular.typeface.json"),
        )
        .unwrap();
    let mut random = DeterministicRandom::new();
    let scenes = std::array::from_fn(|_| {
        let mut scene = Scene::new();
        scene.set_background(Color::from_hex(0));
        scene.add(&AmbientLight::new(Color::from_hex(0x777777), 1.));
        let light = DirectionalLight::new(Color::from_hex(0xffffff), 3.);
        light.borrow_mut().position.set(100., 100., 100.);
        scene.add(&light);
        scene
    });
    let sphere = Rc::new(sphere_geometry(0.5, 24, 12));
    for (size, scale, label) in LABELS {
        let mut options = TextGeometryOptions::new();
        options.size = size;
        options.extrude.depth = size / 2.;
        let mut text = text_geometry(label, &font, &options);
        let radius = text.compute_bounding_sphere().unwrap().radius;
        text.translate(-radius, 0., 0.);
        let text = Rc::new(text);
        let mut color = Color::default();
        color.set_hsl(random.next(), 0.5, 0.5, ColorSpace::LinearSrgb);
        for (panel, scene) in scenes.iter().enumerate() {
            let mut material = MeshPhongNodeMaterial::phong(color);
            material.specular = Color::from_hex(0x050505);
            material.shininess = 50.;
            if panel == 1 {
                material.depth_node = Some(panels::logarithmic());
            }
            let group = Group::new();
            group.borrow_mut().position.z = -size * scale;
            scene.add(&group);

            let label = Mesh::new(text.clone(), material.clone());
            label.borrow_mut().scale.set_scalar(scale);
            label
                .borrow_mut()
                .position
                .set(0., size / 4. * scale, -size * scale);
            group.add(&label);
            let dot = Mesh::new(sphere.clone(), material);
            dot.borrow_mut().position.y = -size / 4. * scale;
            dot.borrow_mut().scale.set_scalar(size * scale);
            group.add(&dot);
        }
    }
    scenes
}
/// Construct both panels so the renderer test can measure the first draw.
pub fn before_first_draw() -> App {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    // The composite applies the transfer function before drawing the captions.
    renderer.set_output_color_space(three_rs::ColorSpace::LinearSrgb);
    renderer.info_mut().auto_reset = false;
    let cameras = std::array::from_fn(|_| {
        PerspectiveCamera::new(50., 0.25 * INNER_WIDTH / INNER_HEIGHT, 1e-6, 1e27)
    });
    let panels = panels::Panels::new(["normal z-buffer", "logarithmic z-buffer"], 4, false, true);
    let mut app = App {
        renderer,
        cameras,
        scenes: scenes(),
        panels,
        split: 0.25,
        mouse: [0.5, 0.5],
        zoom_pos: -100.,
        zoom_speed: 0.015,
        min_zoom_speed: 0.015,
    };
    resize(&mut app, INNER_WIDTH, INNER_HEIGHT);
    app
}

pub fn init() -> App {
    let mut app = before_first_draw();
    // init().then(animate) draws immediately before the first animation
    // callback. Zoom advances once even when the harness freezes time.
    animate(&mut app);
    app
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let width = width.max(1.);
    let height = height.max(1.);
    app.renderer.set_size(width, height);
    let left = (width * app.split).floor();
    let widths = [left, width - left];
    app.panels.resize(widths.map(|w| w as u32), height as u32);
    for ((camera, w), x) in app.cameras.iter_mut().zip(widths).zip([0., left]) {
        camera.set_view_offset(width, height, x, 0., w.max(1.), height);
    }
}

/// Normalized split position, clamped to the visible viewport.
pub fn set_split(app: &mut App, fraction: f64) {
    app.split = fraction.clamp(0., 1.);
    let (width, height) = app.renderer.size();
    resize(app, width, height);
}

/// Pointer coordinates in CSS pixels relative to the canvas.
pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let (w, h) = app.renderer.size();
    app.mouse = [x / w, y / h];
}

pub fn wheel(app: &mut App, delta_y: f64) {
    if delta_y != 0. {
        app.zoom_speed = delta_y.signum() / 10.;
        app.min_zoom_speed = 0.001;
    }
}

pub fn animate(app: &mut App) {
    let min = LABELS[0].0 * LABELS[0].1;
    let max = LABELS.last().unwrap().0 * 100.;
    let mut damping = if app.zoom_speed.abs() > app.min_zoom_speed {
        0.95
    } else {
        1.
    };
    let zoom = app.zoom_pos.exp().clamp(min, max);
    if (zoom == min && app.zoom_speed < 0.) || (zoom == max && app.zoom_speed > 0.) {
        damping = 0.85;
    }
    app.zoom_pos = zoom.ln() + app.zoom_speed;
    app.zoom_speed *= damping;
    let angle = FRAC_PI_2 * (app.mouse[0] - 0.5);
    let y = FRAC_PI_4 * (app.mouse[1] - 0.5);
    app.renderer.info_mut().reset();
    for (i, camera) in app.cameras.iter_mut().enumerate() {
        camera.node.borrow_mut().position.set(
            angle.sin() * zoom,
            y.sin() * zoom,
            angle.cos() * zoom,
        );
        camera.look_at(&Vector3::ZERO);
        app.renderer
            .set_render_target(Some(app.panels.targets[i].clone()));
        app.renderer.render(&app.scenes[i], camera);
    }
    app.panels.present(&mut app.renderer);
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
        .unwrap_or_else(|| "target/webgpu_camera_logarithmicdepthbuffer.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
