//! Port of three.js' `webgpu_shadow_contact`. A camera below the meshes draws
//! their height into alpha. Two blur passes soften the mask on the receiver.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::icosahedron_geometry;
use three_rs::materials::Blending;
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{linear_depth, uniform_settable, vec3s};
use three_rs::nodes::Type;
use three_rs::{
    box_geometry, plane_geometry, torus_knot_geometry, CameraHelper, Color, Group, Mesh,
    MeshBasicNodeMaterial, ObjectRef, OrthographicCamera, PerspectiveCamera, RenderTarget,
    Renderer, RendererParameters, Scene,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const PLANE_SIZE: f64 = 2.5;
const PLANE_Y: f64 = -0.3;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub meshes: [ObjectRef; 3],
    pub shadow_camera: OrthographicCamera,
    pub camera_helper: CameraHelper,
    pub render_target: RenderTarget,
    pub blur: GaussianBlurNode,
    pub shadow_blur: SettableValue,
    pub shadow_darkness: SettableValue,
    pub shadow_opacity: SettableValue,
    pub plane_color: SettableValue,
    pub plane_opacity: SettableValue,
    depth_material: Option<MeshBasicNodeMaterial>,
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(0.5, 1., 2.);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0xffffff));

    let geometries = [
        box_geometry(0.4, 0.4, 0.4, 1, 1, 1),
        icosahedron_geometry(0.3, 0),
        torus_knot_geometry(0.4, 0.05, 256, 24, 1., 3.),
    ];
    let material = MeshBasicNodeMaterial::normal();
    let meshes = geometries.map(|geometry| Mesh::new(Rc::new(geometry), material.clone()));
    for (i, mesh) in meshes.iter().enumerate() {
        let angle = i as f64 / meshes.len() as f64 * TAU;
        mesh.borrow_mut()
            .position
            .set(angle.cos() / 2., 0.1, angle.sin() / 2.);
        scene.add(mesh);
    }

    let group = Group::new();
    group.borrow_mut().position.y = PLANE_Y;
    scene.add(&group);
    let render_target = RenderTarget::new(512, 512);
    let mut plane = plane_geometry(PLANE_SIZE, PLANE_SIZE, 1, 1);
    plane.rotate_x(FRAC_PI_2);
    let plane = Rc::new(plane);

    let (darkness, shadow_darkness) = uniform_settable(Type::F32, vec![1.]);
    let mut depth_material = MeshBasicNodeMaterial::new();
    depth_material.color_node = Some(vec3s(0.));
    // The orthographic camera's depth is linear. Write it directly to the
    // alpha channel without blending or the opaque surface's alpha clamp.
    depth_material.opacity_node = Some(linear_depth().one_minus().mul(darkness));
    depth_material.blending = Blending::No;
    depth_material.depth_test = false;
    depth_material.depth_write = false;

    let (direction, shadow_blur) = uniform_settable(Type::F32, vec![3.5]);
    let blur = gaussian_blur(
        &render_target.texture(),
        Some(direction),
        4,
        GaussianBlurOptions::default(),
    );
    let (opacity, shadow_opacity) = uniform_settable(Type::F32, vec![1.]);
    let mut shadow = MeshBasicNodeMaterial::new();
    shadow.transparent = true;
    shadow.depth_write = false;
    shadow.color_node = Some(vec3s(0.));
    shadow.opacity_node = Some(blur.node().w().mul(opacity));
    let receiver = Mesh::new(plane.clone(), shadow);
    receiver.borrow_mut().render_order = 1.;
    receiver.borrow_mut().scale.set(1., -1., -1.);
    group.add(&receiver);

    let (color, plane_color) = uniform_settable(Type::Vec3, vec![1.; 3]);
    let (opacity, plane_opacity) = uniform_settable(Type::F32, vec![1.]);
    let mut fill = MeshBasicNodeMaterial::new();
    fill.transparent = true;
    fill.depth_write = false;
    fill.color_node = Some(color);
    fill.opacity_node = Some(opacity);
    let fill_plane = Mesh::new(plane, fill);
    fill_plane.borrow_mut().set_rotation(PI, 0., 0.);
    group.add(&fill_plane);

    let h = PLANE_SIZE / 2.;
    let mut shadow_camera = OrthographicCamera::new(-h, h, h, -h, 0., 0.3);
    // OrthographicCamera owns a standalone Object3D. Apply its parent's
    // translation here, then copy the world transform to CameraHelper.
    shadow_camera.object.position.y = PLANE_Y;
    shadow_camera.object.set_rotation(FRAC_PI_2, 0., 0.);
    shadow_camera.update_matrix_world();
    let camera_helper = CameraHelper::new(&shadow_camera);
    camera_helper.node.borrow_mut().matrix = shadow_camera.object.matrix_world;
    camera_helper.node.borrow_mut().visible = false;
    scene.add(&camera_helper.node);

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        scene,
        camera,
        controls,
        meshes,
        shadow_camera,
        camera_helper,
        render_target,
        blur,
        shadow_blur,
        shadow_darkness,
        shadow_opacity,
        plane_color,
        plane_opacity,
        depth_material: Some(depth_material),
    }
}

/// Render the current pose without advancing the animation.
pub fn render(app: &mut App) {
    let background = app.scene.background.take();
    let helper_visible = app.camera_helper.node.borrow().visible;
    app.camera_helper.node.borrow_mut().visible = false;
    std::mem::swap(&mut app.scene.override_material, &mut app.depth_material);
    let renderer = &mut app.renderer;
    let auto_clear = renderer.auto_clear;
    let clear_color = renderer.clear_color();
    let clear_alpha = renderer.clear_alpha();
    renderer.auto_clear = true;
    renderer.set_clear_color(clear_color, 0.);
    renderer.set_render_target(Some(app.render_target.clone()));
    renderer.clear(true, true);
    renderer.render(&app.scene, &mut app.shadow_camera);

    std::mem::swap(&mut app.scene.override_material, &mut app.depth_material);
    renderer.set_render_target(None);
    renderer.auto_clear = auto_clear;
    renderer.set_clear_color(clear_color, clear_alpha);
    app.scene.background = background;
    app.camera_helper.node.borrow_mut().visible = helper_visible;

    app.blur.render(renderer);
    renderer.render(&app.scene, &mut app.camera);
}

pub fn animate(app: &mut App) {
    for mesh in &app.meshes {
        let mut mesh = mesh.borrow_mut();
        let rotation = mesh.rotation;
        mesh.set_rotation(rotation.x + 0.01, rotation.y + 0.02, rotation.z);
    }
    render(app);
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
        .unwrap_or_else(|| "target/webgpu_shadow_contact.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
