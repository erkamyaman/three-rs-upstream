//! webgpu_reversed_depth_buffer.html. Two overlapping planes, separated
//! by 0.0002 local units, test all three depth encodings over five distances.
//! Render to distinct floating-point depth targets on one GPU device.
mod panels {
    include!("shared/depth_panels.rs");
}

use std::f64::consts::FRAC_PI_6;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::materials::DepthFunc;
use three_rs::{
    BufferGeometry, Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, Scene,
    Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub reversed_camera: PerspectiveCamera,
    pub panels: panels::Panels<3>,
    pub scenes: [Scene; 3],
    pub meshes: [[ObjectRef; 5]; 3],
}

fn planes() -> BufferGeometry {
    let mut geometry = BufferGeometry::new();
    let mut positions = vec![];
    let mut colors = vec![];
    for (offset, z, rgb) in [(-0.5, 0.0001, [1., 0., 0.]), (0.5, -0.0001, [0., 1., 0.])] {
        for [x, y] in [
            [-1., -1.],
            [1., -1.],
            [-1., 1.],
            [1., -1.],
            [1., 1.],
            [-1., 1.],
        ] {
            positions.extend([x + offset, y, z]);
            colors.extend(rgb);
        }
    }
    geometry.set_attribute("position", BufferAttribute::new(positions, 3));
    geometry.set_attribute("color", BufferAttribute::new(colors, 3));
    geometry
}

pub fn init() -> App {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    // The composite applies the transfer function before drawing the captions.
    renderer.set_output_color_space(three_rs::ColorSpace::LinearSrgb);
    renderer.info_mut().auto_reset = false;
    let camera = PerspectiveCamera::new(72., 0.33 * INNER_WIDTH / INNER_HEIGHT, 5., 9999.);
    camera.node.borrow_mut().position.z = 12.;
    let mut reversed_camera = camera.clone();
    reversed_camera.reversed_depth = true;
    let panels = panels::Panels::new(
        [
            "normal z-buffer",
            "logarithmic z-buffer",
            "reverse z-buffer",
        ],
        1,
        true,
        false,
    );
    let geometry = Rc::new(planes());
    let scenes = std::array::from_fn(|_| Scene::new());
    let meshes = std::array::from_fn(|panel| {
        let mut mat = MeshBasicNodeMaterial::new();
        mat.vertex_colors = true;
        match panel {
            1 => mat.depth_node = Some(panels::logarithmic()),
            2 => mat.depth_func = DepthFunc::GreaterEqual,
            _ => (),
        }
        std::array::from_fn(|i| {
            let mesh = Mesh::new(geometry.clone(), mat.clone());
            let z = -800. * i as f64;
            mesh.borrow_mut()
                .position
                .set(0., (4. - 0.2 * z) * (i as f64 - 1.5), z);
            mesh.borrow_mut().scale.set_scalar(1. + 50. * i as f64);
            scenes[panel].add(&mesh);
            mesh
        })
    });
    let mut app = App {
        renderer,
        camera,
        reversed_camera,
        panels,
        scenes,
        meshes,
    };
    resize(&mut app, INNER_WIDTH, INNER_HEIGHT);
    app
}
pub fn animate(app: &mut App) {
    app.renderer.info_mut().reset();
    let now = three_rs::utils::now_ms() / 1000.;
    let axis = Vector3::new(now.sin(), now.cos(), 0.);
    let clear = app.renderer.clear_depth_value();
    for (panel, scene) in app.scenes.iter().enumerate() {
        for mesh in &app.meshes[panel] {
            mesh.borrow_mut()
                .set_rotation_from_axis_angle(&axis, FRAC_PI_6);
        }
        let camera = if panel == 2 {
            &mut app.reversed_camera
        } else {
            &mut app.camera
        };
        app.renderer
            .set_clear_depth(if camera.reversed_depth { 0. } else { 1. });
        app.renderer
            .set_render_target(Some(app.panels.targets[panel].clone()));
        app.renderer.render(scene, camera);
    }
    app.renderer.set_clear_depth(clear);
    app.panels.present(&mut app.renderer);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let width = width.max(1.);
    let height = height.max(1.);
    app.renderer.set_size(width, height);
    app.panels.resize([(0.33 * width) as u32; 3], height as u32);
    for camera in [&mut app.camera, &mut app.reversed_camera] {
        camera.aspect = 0.33 * width / height;
        camera.update_projection_matrix();
    }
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
        .unwrap_or_else(|| "target/webgpu_reversed_depth_buffer.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
