//! Port of webgpu_loader_materialx.html. Prepare the exact 37 documents,
//! ten remote textures and ShaderBall tangents with
//! `THREE_JS_DIR=/path/to/three.js python3 tools/prepare-materialx.py`.
//! The pinned graph subset lives here rather than exposing a general XML
//! loader. No network, process launch, or image capture in the renderer.
#[path = "webgpu_loader_materialx/graph.rs"]
mod graph;
#[path = "webgpu_loader_materialx/surface.rs"]
mod surface;
use serde_json::Value;
use std::path::PathBuf;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::geometries::circle_geometry;
use three_rs::loaders::{FileData, FileLoader, GltfLoader, HdrLoader, ResponseType};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::*;
use three_rs::{
    Color, Group, Mesh, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, Renderer,
    RendererParameters, Scene, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub models: Vec<ObjectRef>,
    environment: PmremEnvironment,
}

fn prepared() -> PathBuf {
    #[cfg(not(target_arch = "wasm32"))]
    return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/materialx");
    #[cfg(target_arch = "wasm32")]
    PathBuf::from("/target/materialx")
}

fn data(name: &str, checksum: u64) -> Rc<FileData> {
    const PREPARE: &str = "run python3 tools/prepare-materialx.py with the pinned THREE_JS_DIR";
    let mut loader = FileLoader::new();
    loader.set_response_type(ResponseType::ArrayBuffer);
    let loaded = loader.load(prepared().join(name)).expect(PREPARE);
    let FileData::ArrayBuffer(bytes) = &*loaded else {
        panic!("{PREPARE}")
    };
    assert_eq!(
        bytes
            .iter()
            .fold(0xcbf29ce484222325u64, |hash, &b| (hash ^ u64::from(b))
                .wrapping_mul(0x100000001b3)),
        checksum,
        "{PREPARE}"
    );
    loaded
}

fn load_models(scene: &Scene) -> Vec<ObjectRef> {
    let documents = data("materials.json", 0x2028599d8c4955d9);
    let FileData::ArrayBuffer(bytes) = &*documents else {
        unreachable!()
    };
    let samples: Vec<Value> = serde_json::from_slice(bytes).unwrap();
    let tangents = data("tangents.bin", 0xabfc470abef1dcbe);
    let FileData::ArrayBuffer(bytes) = &*tangents else {
        unreachable!()
    };
    let mut tangents = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes);
    let gltf = GltfLoader::load(
        three_rs::testing::three_js_dir().join("examples/models/gltf/ShaderBall.glb"),
    )
    .unwrap();
    let geometry = gltf
        .primitives
        .iter()
        .map(|part| {
            let mut geometry = part.geometry.to_non_indexed();
            let count = geometry.position().unwrap().count();
            let tangent = tangents.by_ref().take(count * 4).collect::<Vec<_>>();
            assert_eq!(tangent.len(), count * 4);
            geometry.set_attribute("tangent", BufferAttribute::new(tangent, 4));
            Rc::new(geometry)
        })
        .collect::<Vec<_>>();
    assert_eq!(tangents.next(), None);
    let mut textures = graph::Textures::default();
    let offset_z = 1.5 * ((samples.len() / 6) as f64 - 1.5);
    samples
        .iter()
        .enumerate()
        .map(|(i, sample)| {
            let material = surface::material(sample, &mut textures);
            let model = Group::new();
            model.borrow_mut().name = sample["name"].as_str().unwrap().to_owned();
            model.borrow_mut().position.set(
                (i % 6) as f64 * 3. - 7.5,
                0.,
                offset_z - (i / 6) as f64 * 3.,
            );
            for (part, geometry) in gltf.primitives.iter().zip(&geometry) {
                let mesh = Mesh::new(geometry.clone(), material.clone());
                let source = part.node.borrow();
                {
                    let mut object = mesh.borrow_mut();
                    object.name = source.name.clone();
                    object.position = source.position;
                    object.scale = source.scale;
                    if material.transparent {
                        object.render_order = if object.name == "Calibration_Mesh" {
                            1.
                        } else {
                            2.
                        };
                    }
                }
                model.add(&mesh);
            }
            scene.add(&model);
            model
        })
        .collect()
}

fn ground() -> ObjectRef {
    let mut material = MeshBasicNodeMaterial::new();
    material.transparent = true;
    let coord = position_world().xz();
    let fw = fwidth(&coord);
    let dist = coord.fract().sub(0.5).abs();
    let line = float(0.007).sub(&dist).div(&fw).add(0.5).saturate();
    let aa = fw.x().max(fw.y());
    let dots = smoothstep(aa.add(0.03), float(0.03).sub(&aa), dist.x().max(dist.y()));
    let lines = line.x().max(line.y()).max(dots);
    let fade = smoothstep(30., 10., length(position_world()));
    material.color_node = Some(mix(vec4(1., 1., 1., 0.), vec4(0.5, 0.5, 0.5, 1.), lines).mul(fade));
    let plane = Mesh::new(Rc::new(circle_geometry(40., 32)), material);
    plane
        .borrow_mut()
        .set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
    plane.borrow_mut().render_order = -1.;
    plane
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.tone_mapping = ToneMapping::Linear;
    renderer.tone_mapping_exposure = 0.5;
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.25, 200.);
    camera.node.borrow_mut().position.set(10., 10., 20.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.enable_damping = true;
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 2.;
    controls.max_distance = 40.;
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0xffffff));
    scene.add(&ground());
    let hdr = HdrLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures/equirectangular/san_giuseppe_bridge_2k.hdr"),
        )
        .unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    scene.environment = Some(environment.handle());
    let models = load_models(&scene);
    App {
        renderer,
        scene,
        camera,
        models,
        environment,
        controls,
    }
}

pub fn set_visibility(app: &mut App, calibration: bool, preview: bool) {
    for model in &app.models {
        for (name, visible) in [("Calibration_Mesh", calibration), ("Preview_Mesh", preview)] {
            model
                .get_object_by_name(name)
                .expect("ShaderBall mesh")
                .borrow_mut()
                .visible = visible;
        }
    }
}
pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.environment.update(&mut app.renderer).unwrap();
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
        .unwrap_or_else(|| "target/webgpu_loader_materialx.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
