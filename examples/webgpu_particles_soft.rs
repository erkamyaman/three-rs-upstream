//! Port of `three.js/examples/webgpu_particles_soft.html`. A single instanced
//! sprite draw fades against the opaque scene's depth in view-space units.

use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::PlyLoader;
use three_rs::materials::instanced_range;
use three_rs::nodes::display::viewport_depth_texture;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, call, camera_far, camera_near, color, float, inline_fn, mix, mod_float,
    perspective_depth_to_view_z, position_local, position_view, rotate_uv_about, smoothstep,
    texture_uv, time, to_const, uniform_settable, uv, vec2,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    plane_geometry, AmbientLight, Color, ColorSpace, FogExp2, Mesh, MeshBasicNodeMaterial,
    ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene, SpotLight, Sprite,
    TextureLoader, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const SMOKE_COUNT: usize = 50;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub lucy: ObjectRef,
    pub smoke: ObjectRef,
    pub soft_enabled: SettableValue,
    pub soft_distance: SettableValue,
    pub soft_contrast: SettableValue,
}

// examples/jsm/tsl/utils/SoftParticles.js. Fold about the midpoint so increasing
// contrast steepens both sides of the transition symmetrically.
fn smoke_opacity(
    opacity: &NodeRef,
    distance: &NodeRef,
    contrast: &NodeRef,
    enabled: &NodeRef,
) -> NodeRef {
    let scene_z = to_const(
        None,
        perspective_depth_to_view_z(viewport_depth_texture(), camera_near(), camera_far()),
    );
    let input = to_const(
        None,
        position_view().z().sub(scene_z).div(distance).saturate(),
    );
    let above = to_const(None, input.greater_than(0.5));
    let folded = to_const(None, above.select(input.one_minus(), &input));
    let output = to_const(None, folded.mul(2.).saturate().pow(contrast).mul(0.5));
    let soft = opacity.mul(above.select(output.one_minus(), output));
    // Three sets up positionView before the opacity texture. This makes
    // scaleRange consume its random draws before the fragment's rotateRange.
    block(vec![input], mix(opacity, soft, enabled))
}

pub fn init() -> App {
    let examples = three_rs::testing::three_js_dir().join("examples");
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(6., 8., 8.);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0));
    scene.fog = Some(FogExp2::new(Color::from_hex(0), 0.025).into());
    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 0.25));
    let light = SpotLight::new(Color::from_hex(0xffffff), 800.);
    {
        let mut object = light.borrow_mut();
        object.position.set(10., 15., 8.);
        let spot = object.light_mut().unwrap();
        spot.target
            .as_ref()
            .unwrap()
            .borrow_mut()
            .position
            .set(0., 4., 0.);
        spot.angle = 0.5;
        spot.penumbra = 0.7;
        spot.distance = 0.;
    }
    scene.add(&light);

    let mut geometry = PlyLoader::new()
        .load(examples.join("models/ply/binary/Lucy100k.ply"))
        .unwrap();
    geometry.compute_vertex_normals();
    let lucy = Mesh::new(
        Rc::new(geometry),
        MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.),
    );
    {
        let mut object = lucy.borrow_mut();
        object.position.y = 4.;
        object.set_rotation(0., std::f64::consts::PI, 0.);
        object.scale.multiply_scalar(0.005);
    }
    scene.add(&lucy);
    let ground = Mesh::new(
        Rc::new(plane_geometry(100., 100., 1, 1)),
        MeshBasicNodeMaterial::standard(Color::from_hex(0x444444), 1., 0.),
    );
    ground
        .borrow_mut()
        .set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
    scene.add(&ground);

    let map = TextureLoader::new()
        .load(examples.join("textures/opengameart/smoke1.png"))
        .unwrap();
    map.set_color_space(ColorSpace::Srgb);
    let life_range = instanced_range(0.1, 1., SMOKE_COUNT);
    let offset_range = instanced_range(
        Vector3::new(-2., 0., -2.),
        Vector3::new(2., 7., 2.),
        SMOKE_COUNT,
    );
    let scaled_time = time().add(20.).mul(0.2);
    let life_time = mod_float(scaled_time.mul(&life_range), float(1.));
    let scale_range = instanced_range(6., 8., SMOKE_COUNT);
    let rotate_range = instanced_range(0.1, 2., SMOKE_COUNT);
    let life = life_time.div(life_range);
    let texture_node = texture_uv(
        &map,
        rotate_uv_about(uv(), scaled_time.mul(rotate_range), vec2(0.5, 0.5)),
    );
    let fade = smoothstep(0., 0.3, &life).mul(smoothstep(1., 0.7, life));

    let (enabled, soft_enabled) = uniform_settable(Type::F32, vec![1.]);
    let (distance, soft_distance) = uniform_settable(Type::F32, vec![1.]);
    let (contrast, soft_contrast) = uniform_settable(Type::F32, vec![2.]);
    let base = to_const(None, texture_node.w().mul(fade));
    let mut material = MeshBasicNodeMaterial::sprite();
    material.color_node = Some(mix(
        color(0x6f6f6f),
        color(0x303030),
        position_local().y().mul(0.1).saturate(),
    ));
    // Resolve positionView inside the sprite's setup, after billboarding.
    material.opacity_node = Some(call(
        &inline_fn(0, Type::F32, move |_| {
            smoke_opacity(&base, &distance, &contrast, &enabled)
        }),
        Vec::new(),
    ));
    material.position_node = Some(offset_range.mul(&life_time));
    material.scale_node = Some(scale_range.mul(life_time.max(0.3)));
    material.depth_write = false;
    let smoke = Sprite::new(material);
    smoke.borrow_mut().payload.sprite_mut().unwrap().count = SMOKE_COUNT;
    smoke.borrow_mut().frustum_culled = false;
    scene.add(&smoke);

    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    // The Inspector's five Lists draw from Math.random before range() setup.
    renderer.skip_random_draws(5);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 6.;
    controls.max_distance = 20.;
    controls.target.set(0., 4., 0.);
    controls.enable_damping = true;
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        lucy,
        smoke,
        soft_enabled,
        soft_distance,
        soft_contrast,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_particles_soft.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
