//! Shared atrium and first-person camera for the two Sponza examples.
//! Prepare the separately distributed Khronos files with node tools/prepare-sponza.mjs.
use std::path::Path;
use three_rs::addons::controls::FirstPersonControls;
use three_rs::addons::objects::SkyMesh;
use three_rs::loaders::GltfLoader;
use three_rs::math::Box3;
use three_rs::{ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene, ToneMapping};

pub struct Atrium {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub sky: SkyMesh,
    pub model: ObjectRef,
    pub bounds: Box3,
}

pub fn load(width: f64, height: f64, antialias: bool) -> Atrium {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/sponza/glTF/Sponza.gltf");
    let model = GltfLoader::load(path)
        .expect("Run node tools/prepare-sponza.mjs to prepare Sponza")
        .scene;
    let camera = PerspectiveCamera::new(60., width / height, 0.1, 1000.);
    {
        let mut object = camera.node.borrow_mut();
        object.position.set(-10.25, 4.99, 0.40);
        object.set_rotation(1.6505, -1.5008, 1.6507);
    }
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 2.;
    controls.look_speed = 0.2;
    let scene = Scene::new();
    let sky = SkyMesh::new();
    sky.mesh.borrow_mut().scale.set_scalar(450000.);
    sky.turbidity.set(vec![10.]);
    sky.rayleigh.set(vec![2.]);
    sky.mie_coefficient.set(vec![0.005]);
    sky.mie_directional_g.set(vec![0.8]);
    scene.add(&sky.mesh);
    let mut params = RendererParameters::default();
    params.antialias = antialias;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_size(width, height);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    let mut lights = Vec::new();
    model.traverse(&mut |node| {
        let mut object = node.borrow_mut();
        if object.is_mesh() {
            object.cast_shadow = true;
            object.receive_shadow = true;
        } else if object.light().is_some() {
            lights.push(node.clone());
        }
    });
    for light in lights {
        light.remove_from_parent();
    }
    scene.add(&model);
    let mut bounds = Box3::default();
    bounds.set_from_object(&model, false);
    Atrium {
        renderer,
        scene,
        camera,
        controls,
        sky,
        model,
        bounds,
    }
}
