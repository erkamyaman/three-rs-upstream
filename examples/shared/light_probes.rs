// Shared scene and bake lifecycle for the two LightProbeGrid room examples.
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::light_probe_grid::LightProbeGrid;
use three_rs::{
    Background, BufferGeometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef,
    PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub grids: Vec<LightProbeGrid>,
    pub helpers: Vec<ObjectRef>,
    layout: Vec<(Vector3, Vector3, f64)>,
    enabled: bool,
    show_probes: bool,
}

pub(super) fn setup(camera_z: f64, layout: Vec<(Vector3, Vector3, f64)>) -> App {
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(0x111111)));
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(0., 2.5, camera_z);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 1.;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 2.5, 0.);
    controls.update(&mut camera, None);
    App {
        scene,
        camera,
        renderer,
        controls,
        layout,
        grids: Vec::new(),
        helpers: Vec::new(),
        enabled: true,
        show_probes: false,
    }
}

pub(super) fn standard(hex: u32) -> MeshStandardNodeMaterial {
    MeshStandardNodeMaterial::standard(Color::from_hex(hex), 1., 0.)
}

pub(super) fn mesh(
    scene: &Scene,
    geometry: BufferGeometry,
    material: MeshStandardNodeMaterial,
    [x, y, z]: [f64; 3],
    cast: bool,
    receive: bool,
) -> ObjectRef {
    let node = Mesh::new(Rc::new(geometry), material);
    {
        let mut object = node.borrow_mut();
        object.position.set(x, y, z);
        object.cast_shadow = cast;
        object.receive_shadow = receive;
    }
    scene.add(&node);
    node
}

pub(super) fn light(
    scene: &Scene,
    x: f64,
    hex: u32,
    intensity: f64,
    radius: f64,
    bias: f64,
    normal_bias: f64,
) {
    let node = PointLight::new(Color::from_hex(hex), intensity, 0.);
    {
        let mut object = node.borrow_mut();
        object.position.set(x, 4.5, 0.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(256., 256.);
        shadow.radius = radius;
        shadow.bias = bias;
        shadow.normal_bias = normal_bias;
    }
    scene.add(&node);
}

pub fn bake(app: &mut App, resolution: u32) {
    assert!((2..=12).contains(&resolution));
    // Keep all volumes and markers out of the scene until all bakes finish.
    for grid in app.grids.drain(..) {
        app.scene.remove(&grid.light);
    }
    for helper in app.helpers.drain(..) {
        app.scene.remove(&helper);
    }
    for &(center, size, falloff) in &app.layout {
        let grid = LightProbeGrid::new(center, size, [resolution; 3], falloff);
        grid.bake(&mut app.renderer, &mut app.scene, 32, 0.05, 20.)
            .unwrap();
        grid.light.borrow_mut().visible = app.enabled;
        app.grids.push(grid);
    }
    for grid in &app.grids {
        app.scene.add(&grid.light);
        let helper = grid.helper(0.12);
        helper.borrow_mut().visible = app.show_probes;
        app.scene.add(&helper);
        app.helpers.push(helper);
    }
}

pub fn set_enabled(app: &mut App, enabled: bool) {
    app.enabled = enabled;
    for grid in &app.grids {
        grid.light.borrow_mut().visible = enabled;
    }
}

pub fn set_show_probes(app: &mut App, visible: bool) {
    app.show_probes = visible;
    for helper in &app.helpers {
        helper.borrow_mut().visible = visible;
    }
}

pub fn animate(app: &mut App) {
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
