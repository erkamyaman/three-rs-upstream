//! Port of three.js' `webgpu_shadowmap_csm`. Four light-space depth maps
//! cover successive frustum slices of a perspective or orthographic camera.
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::csm::CsmShadowNode;
use three_rs::testing::DeterministicRandom;
use three_rs::{
    box_geometry, plane_geometry, AmbientLight, Color, DirectionalLight, Mesh,
    MeshPhongNodeMaterial, ObjectRef, OrthographicCamera, PerspectiveCamera, Renderer,
    RendererParameters, Scene, Vector3,
};

pub const DPR: f64 = 1.;
pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub ortho_camera: OrthographicCamera,
    pub orthographic: bool,
    pub controls: OrbitControls,
    pub scene: Scene,
    pub light: ObjectRef,
    pub csm: CsmShadowNode,
}

pub fn init() -> App {
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0x454e61));
    let mut camera = PerspectiveCamera::new(70., INNER_WIDTH / INNER_HEIGHT, 0.1, 5000.);
    let ortho_camera = OrthographicCamera::new(-1., 1., 1., -1., 0.1, 2000.);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.max_polar_angle = FRAC_PI_2;
    camera.node.borrow_mut().position.set(60., 60., 0.);
    controls.target.set(-100., 10., 0.);
    controls.update(&mut camera, None);

    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 1.5));
    let additional = DirectionalLight::new(Color::from_hex(0x000020), 1.5);
    let mut position = Vector3::new(-1., -1., -1.);
    position.normalize().multiply_scalar(-200.);
    additional.borrow_mut().position = position;
    scene.add(&additional);

    let light = DirectionalLight::new(Color::from_hex(0xffffff), 3.);
    let csm = {
        let mut object = light.borrow_mut();
        object.position = position;
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(2048., 2048.);
        shadow.camera.set_near(1.);
        shadow.camera.set_far(2000.);
        shadow.camera.set_bounds(-1000., 1000., 1000., -1000.);
        // Light index 2 follows the ambient and auxiliary directional lights.
        let mut csm = CsmShadowNode::new(2, shadow, 4, false);
        csm.max_far = 1000.;
        shadow.shadow_node = Some(csm.node());
        csm
    };
    scene.add(&light);

    let phong = |hex| MeshPhongNodeMaterial::phong(Color::from_hex(hex));
    let floor = Mesh::new(
        Rc::new(plane_geometry(10000., 10000., 8, 8)),
        phong(0x252a34),
    );
    floor.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    floor.borrow_mut().cast_shadow = true;
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);

    let materials = [phong(0x08d9d6), phong(0xff2e63)];
    let geometry = Rc::new(box_geometry(10., 10., 10., 1, 1, 1));
    let mut random = DeterministicRandom::new();
    random.skip(5); // Inspector's five List IDs.
    for i in 0..40 {
        for (side, z) in [30., -30.].into_iter().enumerate() {
            let mesh = Mesh::new(geometry.clone(), materials[(i + side) % 2].clone());
            {
                let mut object = mesh.borrow_mut();
                object.cast_shadow = true;
                object.receive_shadow = true;
                object.position.set(-(i as f64) * 25., 20., z);
                object.scale.y = random.next() * 2. + 6.;
            }
            scene.add(&mesh);
        }
    }

    App {
        renderer,
        scene,
        camera,
        ortho_camera,
        orthographic: false,
        controls,
        light,
        csm,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    app.camera.update_matrix_world();
    let camera: &mut dyn three_rs::RenderCamera = if app.orthographic {
        let ortho = &mut app.ortho_camera;
        let perspective = app.camera.node.borrow();
        let half_size = app.controls.target.distance_to(&perspective.position) / 2.;
        ortho.left = -half_size * app.camera.aspect;
        ortho.right = -ortho.left;
        ortho.top = half_size;
        ortho.bottom = -half_size;
        ortho.object.position = perspective.position;
        ortho.object.set_rotation_from_euler(&perspective.rotation);
        ortho.update_projection_matrix();
        ortho.update_matrix_world();
        ortho
    } else {
        &mut app.camera
    };
    if app.renderer.shadow_map_enabled && app.light.borrow().cast_shadow {
        let position = app.light.borrow().position;
        app.csm.update(camera, position, Vector3::ZERO);
        app.csm.render_maps(&mut app.renderer, &mut app.scene);
    }
    app.renderer.render(&app.scene, camera);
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_shadowmap_csm.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
