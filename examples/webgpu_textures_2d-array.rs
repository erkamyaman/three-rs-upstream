//! Port of three.js/examples/webgpu_textures_2d-array.html.
//! The clock drives the layer index of a red-channel array texture.

use std::io::{Cursor, Read};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{FileData, FileLoader, ResponseType};
use three_rs::nodes::tsl::{osc_triangle, texture_array, time, uv};
use three_rs::textures::Texture;
use three_rs::{
    plane_geometry, Mesh, MeshBasicNodeMaterial, PerspectiveCamera, Renderer, RendererParameters,
    Scene,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
}

fn volume() -> Texture {
    let path = three_rs::testing::three_js_dir().join("examples/textures/3d/head256x256x109.zip");
    let data = FileLoader::new()
        .set_response_type(ResponseType::ArrayBuffer)
        .load(path)
        .unwrap();
    let FileData::ArrayBuffer(bytes) = data.as_ref() else {
        panic!("expected an array buffer")
    };
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let file = zip.by_name("head256x256x109").unwrap();
    const SIZE: usize = 256 * 256 * 109;
    let mut voxels = Vec::with_capacity(SIZE);
    file.take(SIZE as u64 + 1).read_to_end(&mut voxels).unwrap();
    Texture::data_array_r8(256, 256, 109, voxels)
}

pub fn init() -> App {
    let camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.1, 2000.);
    camera.node.borrow_mut().position.z = 70.;
    let scene = Scene::new();
    let map = volume();
    let layer = osc_triangle(time().mul(0.5))
        .add(1.)
        .mul(0.5)
        .mul(map.borrow().depth as f64);
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(
        texture_array(&map, uv().flip_y(), layer)
            .x()
            .remap(0., 1., -0.1, 1.8),
    );
    scene.add(&Mesh::new(
        Rc::new(plane_geometry(50., 50., 1, 1)),
        material,
    ));
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        scene,
        camera,
    }
}

pub fn animate(app: &mut App) {
    app.renderer.render(&app.scene, &mut app.camera);
}

/// The page's `onWindowResize()`.
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();

    app.renderer.set_size(width, height);
}

/// The example's controls, for a host that has a pointer. `None` here:
/// the page creates none.
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

/// The controls and the camera at once, for a host delivering pointer events.
/// `None` here: the page creates no controls.
pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    // Pin both clocks to zero, as three.js' `test/e2e/deterministic-injection.js`
    // does to the page, so that the frame this writes is the frame the rung
    // grades no matter how long `init()` took.
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_textures_2d-array.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
