// The two caustics pages share the dielectric duck, one HDR shadow and
// the three refracted texture taps with chromatic aberration.
use std::cell::{RefCell, RefMut};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::Layers;
use three_rs::loaders::GltfLoader;
use three_rs::materials::volume::VolumetricLightingModel;
use three_rs::materials::Side;
use three_rs::nodes::display::{bayer16, bloom, BloomNode};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{NodeRef, Type};
use three_rs::renderer::PassOptions;
use three_rs::textures::Wrapping;
use three_rs::{
    box_geometry, pass, plane_geometry, Color, ColorSpace, Mesh, MeshPhysicalNodeMaterial,
    MeshStandardNodeMaterial, ObjectRef, PassNode, PerspectiveCamera, RenderPipeline, Renderer,
    RendererParameters, Scene, SpotLight, Texture, TextureLoader, TextureType,
};
mod volume_noise {
    include!("volume_noise.rs");
}

pub const DPR: f64 = 1.;
pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
const LAYER: u32 = 10;
const GOLD: u32 = 0xffd700;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub light: ObjectRef,
    pub model: ObjectRef,
    pub duck: ObjectRef,
    pub glass: Option<ObjectRef>,
    pub occlusion: SettableValue,
    pub volume: Option<Volume>,
}

pub struct Volume {
    pub scene_pass: PassNode,
    pub fog_pass: PassNode,
    pub bloom: BloomNode,
    pub intensity: SettableValue,
    pub smoke_amount: SettableValue,
    pub steps: SettableValue,
    pipeline: RenderPipeline,
    frame: SettableValue,
    pending_bayer: Option<SettableValue>,
}

fn load(file: &str, srgb: bool) -> Texture {
    let map = TextureLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures")
                .join(file),
        )
        .unwrap();
    map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
    if srgb {
        map.set_color_space(ColorSpace::Srgb);
    }
    map
}

fn dielectric(color: Color) -> MeshPhysicalNodeMaterial {
    let mut m = MeshPhysicalNodeMaterial::physical(color, 0.1, 0.);
    m.side = Side::Double;
    m.transparent = true;
    m.transmission = 1.;
    m.ior = 1.5;
    m
}

fn caustics(occlusion: NodeRef, volume: bool) -> NodeRef {
    let map = load("opengameart/Caustic_Free.jpg", true);
    // Evaluate the normal in each material context (camera or light).
    let effect = inline_fn(0, Type::Vec3, move |_| {
        let normal = normal_view();
        let ray = refract(
            position_view_direction().negate(),
            normal.clone(),
            float(1.).div(1.5),
        )
        .normalize();
        let z = normal.z().pow(occlusion.clone());
        let uv = ray.xy().mul(0.6);
        let offset = normal.z().pow(-0.9).mul(0.004);
        let tap = |x, y| texture_uv(&map, uv.add(vec2_join(vec![x, y])));
        let projection = vec3_join(vec![
            tap(offset.negate(), float(0.)).x(),
            tap(float(0.), offset.negate()).y(),
            tap(offset.clone(), offset).z(),
        ]);
        let color = uniform_value(Type::Vec3, Color::from_hex(GOLD).to_array().to_vec());
        projection
            .mul(z.mul(if volume { 60. } else { 25. }))
            .add(z)
            .mul(color)
    });
    call(&effect, vec![])
}

fn glass() -> ObjectRef {
    let mut m = dielectric(Color::from_hex(0xffffff));
    let map = load("colors.png", true);
    m.cast_shadow_node = Some(vec4_join(vec![texture(&map).rgb(), float(0.8)]));
    m.map = Some(map);
    let mesh = Mesh::new(Rc::new(plane_geometry(0.2, 0.2, 1, 1)), m);
    mesh.borrow_mut().position.y = 0.1;
    mesh.borrow_mut().visible = false;
    mesh.borrow_mut().cast_shadow = true;
    mesh
}

pub fn show_glass(app: &mut App, visible: bool) {
    if let Some(glass) = &app.glass {
        app.duck.borrow_mut().visible = !visible;
        glass.borrow_mut().visible = visible;
    }
}

fn volume(scene: Rc<RefCell<Scene>>, camera: Rc<RefCell<PerspectiveCamera>>) -> Volume {
    let scene_pass = pass(scene.clone(), camera.clone());
    let (steps, step_value) = uniform_settable(Type::I32, vec![20.]);
    let (frame, frame_value) = uniform_settable(Type::F32, vec![0.]);
    let (amount, smoke_amount) = uniform_settable(Type::F32, vec![3.]);
    let mut model = VolumetricLightingModel::new(steps);
    let (ready, pending_bayer) = uniform_settable(Type::F32, vec![0.]);
    model.offset_node = Some(bayer16(screen_coordinate().add(frame)).x().mul(ready));
    model.depth_node = Some(scene_pass.depth_texture_node_at(screen_uv()));
    let noise = volume_noise::noise_texture();
    model.scattering_node = Some(inline_fn(1, Type::F32, move |args| {
        let drift = vec3_join(vec![time().mul(0.01), float(0.), time().mul(0.03)]);
        let grain = |scale: f64, speed: f64| {
            let uv = args[0].add(drift.mul(speed)).mul(scale).fract();
            texture_3d_level(&noise, uv, 0.).add(0.5)
        };
        let density = grain(1., 1.).mul(grain(0.5, 1.)).mul(grain(0.2, 2.));
        mix(float(1.), density, amount.clone())
    }));
    let fog = Mesh::new(
        Rc::new(box_geometry(1.5, 0.5, 1.5, 1, 1, 1)),
        model.material(),
    );
    fog.borrow_mut().receive_shadow = true;
    fog.borrow_mut().layers.set(LAYER);
    fog.borrow_mut().position.y = 0.25;
    scene.borrow().add(&fog);
    let mut options = PassOptions::default();
    options.samples = Some(0);
    options.depth_buffer = false;
    let fog_pass = PassNode::new_with_options(options);
    fog_pass.set_scene(scene, camera);
    let mut layers = Layers::new();
    layers.set(LAYER);
    fog_pass.set_layers(layers);
    fog_pass.set_resolution_scale(0.5);
    let bloom = bloom(fog_pass.node());
    bloom.radius.set(vec![1.]);
    let (gain, intensity) = uniform_settable(Type::F32, vec![0.7]);
    let mut pipeline = RenderPipeline::new();
    pipeline.output_node = Some(scene_pass.node().add(bloom.node().mul(gain)));
    Volume {
        scene_pass,
        fog_pass,
        bloom,
        intensity,
        smoke_amount,
        steps: step_value,
        pipeline,
        frame: frame_value,
        pending_bayer: Some(pending_bayer),
    }
}

pub fn setup(with_volume: bool) -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.start_animation_clock();
    renderer.shadow_map_enabled = true;
    renderer.shadow_map_transmitted = true;
    let mut camera = PerspectiveCamera::new(25., INNER_WIDTH / INNER_HEIGHT, 0.025, 5.);
    if with_volume {
        camera.node.borrow_mut().position.set(-0.7, 0.2, 0.2);
    } else {
        camera.node.borrow_mut().position.set(-0.5, 0.35, 0.2);
    }
    let scene = Scene::new();
    let light = SpotLight::new(Color::from_hex(0xffffff), 1.);
    {
        let mut object = light.borrow_mut();
        object.position.set(0.2, 0.3, 0.2);
        object.cast_shadow = true;
        if with_volume {
            object.layers.enable(LAYER);
        }
        let spot = object.light_mut().unwrap();
        spot.angle = std::f64::consts::FRAC_PI_6;
        spot.penumbra = 1.;
        spot.decay = 2.;
        spot.distance = 0.;
        let shadow = spot.shadow.as_mut().unwrap();
        shadow.map_type = TextureType::HalfFloat;
        shadow.map_size.set(1024., 1024.);
        shadow.camera.set_near(0.1);
        shadow.camera.set_far(1.);
        shadow.intensity = 0.95;
    }
    scene.add(&light);
    let model =
        GltfLoader::load(three_rs::testing::three_js_dir().join("examples/models/gltf/duck.glb"))
            .unwrap()
            .scene
            .clone();
    model.borrow_mut().scale.set_scalar(0.5);
    scene.add(&model);
    let duck = model.borrow().children[0].clone();
    let (factor, occlusion) = uniform_settable(Type::F32, vec![if with_volume { 1. } else { 20. }]);
    let mut material = dielectric(Color::from_hex(GOLD));
    material.thickness = 0.25;
    let effect = caustics(factor, with_volume);
    // The regular page's castShadowPositionNode simply returns positionLocal.
    material.cast_shadow_node = Some(effect.clone());
    if with_volume {
        let scattering = light_view_position(0).sub(position_view()).normalize();
        let dot = position_view_direction()
            .dot(scattering.negate())
            .saturate()
            .pow(3.);
        material.emissive_node = Some(effect.mul(dot.add(0.1)).mul(0.02));
    }
    duck.borrow_mut().mesh_mut().unwrap().material = Some(material);
    duck.borrow_mut().cast_shadow = true;
    let glass = (!with_volume).then(glass);
    if let Some(mesh) = &glass {
        scene.add(mesh);
    }
    let mut floor = MeshStandardNodeMaterial::standard(
        Color::from_hex(if with_volume { 0 } else { 0x999999 }),
        1.,
        0.,
    );
    if !with_volume {
        let map = load("hardwood2_diffuse.jpg", false);
        map.set_repeat(10., 10.);
        floor.map = Some(map);
    }
    let ground = Mesh::new(Rc::new(plane_geometry(2., 2., 1, 1)), floor);
    ground
        .borrow_mut()
        .set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    if with_volume {
        controls.target.set(0., 0.02, -0.05);
        controls.max_distance = 1.;
    } else {
        controls.max_distance = 3.;
        controls.max_polar_angle = std::f64::consts::FRAC_PI_2;
    }
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let volume = with_volume.then(|| volume(scene.clone(), camera.clone()));
    App {
        renderer,
        scene,
        camera,
        controls,
        light,
        model,
        duck,
        glass,
        occlusion,
        volume,
    }
}

pub fn animate(app: &mut App) {
    for mesh in &app.model.borrow().children {
        let mut mesh = mesh.borrow_mut();
        let r = mesh.rotation;
        mesh.set_rotation(r.x, r.y - 0.01, r.z);
    }
    app.controls.update(&mut app.camera.borrow_mut(), None);
    if let Some(volume) = &mut app.volume {
        app.renderer.begin_animation_frame();
        volume.frame.set(vec![app.renderer.node_frame().frame_id as f64]);
        volume.pipeline.render(&mut app.renderer);
        if let Some(ready) = volume.pending_bayer.take() {
            ready.set(vec![1.]);
        }
    } else {
        app.renderer.render(&app.scene.borrow(), &app.camera);
    }
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}
pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}
pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}
