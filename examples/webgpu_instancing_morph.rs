//! Three's webgpu_instancing_morph.html. Sample the same glTF clip at 1024
//! offsets and upload one morph-weight row per horse. The same texture feeds
//! the visible and shadow passes.
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::sun_shadow::SunShadowNode;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::GltfLoader;
use three_rs::testing::{three_js_dir, DeterministicRandom};
use three_rs::{
    plane_geometry, Color, ColorSpace, DirectionalLight, Fog, HemisphereLight, InstancedMesh, Mesh,
    MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
    Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const COUNT: usize = 1024;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub horses: ObjectRef,
    pub light: ObjectRef,
    pub offsets: Vec<f32>,
    timer: Timer,
    shadow: SunShadowNode,
    mixer: AnimationMixer,
    dummy: ObjectRef,
}

pub fn init() -> App {
    let mut random = DeterministicRandom::new();
    let offsets = (0..COUNT).map(|_| (random.next() * 3.) as f32).collect();
    let timer = Timer::new();
    let camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 100., 10000.);
    let mut scene = Scene::new();
    let sky = Color::from_hex(0x99ddff);
    let grass = Color::from_hex(0x669933);
    scene.set_background(sky);
    scene.fog = Some(Fog::new(sky, 5000., 10000.).into());

    let light = DirectionalLight::new(Color::from_hex(0xffffff), 1.);
    let shadow = {
        let mut node = light.borrow_mut();
        node.position.set(200., 1000., 50.);
        node.cast_shadow = true;
        let source = node.light_mut().unwrap().shadow.as_mut().unwrap();
        source.camera.set_far(10000.);
        let shadow = SunShadowNode::new(0, source, 2048);
        source.shadow_node = Some(shadow.node());
        shadow
    };
    scene.add(&light);
    scene.add(&HemisphereLight::new(sky, grass, 1. / 3.));
    let ground = Mesh::new(
        Rc::new(plane_geometry(1_000_000., 1_000_000., 1, 1)),
        MeshStandardNodeMaterial::standard(grass, 1., 0.),
    );
    ground.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);

    let gltf = GltfLoader::load(three_js_dir().join("examples/models/gltf/Horse.glb")).unwrap();
    let dummy = gltf.scene.borrow().children[0].clone();
    let mut geometry = dummy.borrow().mesh().unwrap().geometry.clone();
    // The position-only horse has no normal attribute. Supply normals to
    // the shadow material. Visible shading still uses flat derivatives.
    if geometry.get_attribute("normal").is_none() {
        Rc::make_mut(&mut geometry).compute_vertex_normals();
    }
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.flat_shading = true;
    let horses = InstancedMesh::new(geometry, material, COUNT);
    // Inspector creates its five list IDs before the async load callback.
    random.skip(5);
    {
        let mut object = horses.borrow_mut();
        object.cast_shadow = true;
        let mesh = object.payload.instanced_mesh_mut().unwrap();
        let mut model = dummy.borrow_mut();
        for i in 0..COUNT {
            let x = 5000. - 300. * (i / 32) as f64 + 200. * random.next();
            let z = 5000. - 300. * (i % 32) as f64;
            model.position.set(x, 0., z);
            model.update_matrix();
            mesh.set_matrix_at(i, &model.matrix);
            let mut color = Color::default();
            color.set_hsl(random.next(), 0.5, 0.66, ColorSpace::Srgb);
            mesh.set_color_at(i, &color);
        }
        mesh.compute_bounding_sphere();
    }
    scene.add(&horses);
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    App {
        renderer,
        scene,
        camera,
        horses,
        light,
        offsets,
        timer,
        shadow,
        mixer,
        dummy,
    }
}

pub fn animate(app: &mut App) {
    let t = app.timer.update().get_elapsed();
    app.camera.node.borrow_mut().position.set(
        (t / 10.).sin() * 3000.,
        1500. + 1000. * (t / 5.).cos(),
        (t / 10.).cos() * 3000.,
    );
    app.camera.look_at(&Vector3::ZERO);
    {
        let mut object = app.horses.borrow_mut();
        let mesh = object.payload.instanced_mesh_mut().unwrap();
        for (i, &offset) in app.offsets.iter().enumerate() {
            app.mixer.set_time(t + offset as f64);
            mesh.set_morph_at(
                i,
                &app.dummy.borrow().mesh().unwrap().morph_target_influences,
            );
        }
    }
    app.camera.update_matrix_world();
    if app.renderer.shadow_map_enabled && app.light.borrow().cast_shadow {
        {
            let light = app.light.borrow();
            app.shadow.update(
                &app.camera,
                light.light().unwrap().shadow.as_ref().unwrap(),
                light.position,
            );
        }
        app.shadow.render_maps(&mut app.renderer, &mut app.scene);
    }
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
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
        .unwrap_or_else(|| "target/webgpu_instancing_morph.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
