//! Port of three.js examples/webgpu_tsl_vfx_tornado.html. Two concentric
//! open cylinders share a vertex displacement and scroll different channels
//! of a Perlin texture. A radial sample lights the floor beneath them.

use std::cell::{RefCell, RefMut};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::cylinder_geometry_full;
use three_rs::materials::{MeshBasicNodeMaterial, Side};
use three_rs::nodes::display::{bloom, BloomNode};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    float, length, luminance, position_local, smoothstep, step, texture_level, time, to_var,
    uniform_settable, uv, vec2, vec2_join, vec3, vec3_join, vec4_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::textures::{Texture, Wrapping};
use three_rs::{
    pass, plane_geometry, Color, Mesh, PassNode, PerspectiveCamera, RenderPipeline, Renderer,
    RendererParameters, Scene, TextureLoader, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub render_pipeline: RenderPipeline,
    pub scene_pass: PassNode,
    pub bloom_pass: BloomNode,
    pub emissive_color: SettableValue,
    pub time_scale: SettableValue,
    pub parabol_strength: SettableValue,
    pub parabol_offset: SettableValue,
    pub parabol_amplitude: SettableValue,
}

fn radial_uv(multiplier: NodeRef, rotation: NodeRef, offset: NodeRef) -> NodeRef {
    let centered = to_var(None, uv().sub(0.5));
    let angle = centered.y().atan2(centered.x());
    vec2_join(vec![angle.add(PI).div(TAU), length(centered)])
        .mul(multiplier)
        .add(vec2_join(vec![rotation, offset]))
}

// All three materials skew only the horizontal coordinate.
fn skewed_uv(coord: NodeRef, skew: f64) -> NodeRef {
    let coord = to_var(None, coord);
    vec2_join(vec![coord.x().add(coord.y().mul(skew)), coord.y()])
}

// TSL remap(0.45, 0.7) leaves negative values intact. Two negative samples
// can give a positive product, so clamping either one changes the mask.
fn remap(sample: NodeRef) -> NodeRef {
    sample.sub(0.45).div(float(0.7).sub(0.45))
}

fn floor_output(map: &Texture, t: &NodeRef, color: &NodeRef) -> NodeRef {
    let first = radial_uv(vec2(0.5, 0.5), t.clone(), t.clone());
    let second = radial_uv(vec2(2., 8.), t.mul(2.), t.mul(8.));
    let red = texture_level(map, skewed_uv(first, -1.).mul(vec2(4., 1.)), float(1.)).x();
    let blue = texture_level(map, skewed_uv(second, -0.25).mul(vec2(2., 0.25)), float(1.)).z();
    let distance = length(uv().sub(0.5));
    let fade = smoothstep(0.5, 0.9, distance.one_minus()).min(smoothstep(0., 0.2, distance));
    let effect = to_var(None, remap(red).mul(remap(blue)).mul(fade));
    vec4_join(vec![
        color.mul(step(0.2, effect.clone())).mul(3.),
        smoothstep(0., 0.01, effect),
    ])
}

fn twisted_cylinder(
    strength: &NodeRef,
    offset: &NodeRef,
    amplitude: NodeRef,
    t: &NodeRef,
) -> NodeRef {
    let position = position_local();
    let angle = to_var(None, position.z().atan2(position.x()));
    let y = position.y();
    let profile = strength.mul(y.sub(offset.clone())).pow(2.).add(amplitude);
    let waves = y.sub(t.clone()).mul(20.).add(angle.mul(2.)).sin().mul(0.05);
    let radius = to_var(None, profile.add(waves));
    vec3_join(vec![
        angle.cos().mul(radius.clone()),
        y,
        angle.sin().mul(radius),
    ])
}

fn cylinder_output(map: &Texture, t: &NodeRef, emissive: Option<&NodeRef>) -> NodeRef {
    // The dark layer's texture time is shifted. Both vertex shaders still
    // use the same clock so the gap between the two surfaces stays fixed.
    let t = if emissive.is_some() {
        t.clone()
    } else {
        t.add(123.4)
    };
    let sample = |scroll: NodeRef, scale: NodeRef| {
        let coord = uv().add(vec2_join(vec![scroll, t.negate()]));
        texture_level(map, skewed_uv(coord, -1.).mul(scale), float(1.))
    };
    let first = sample(t.clone(), vec2(2., 0.25));
    let second = sample(t.mul(0.5), vec2(5., 1.));
    let (a, b, fade_height, alpha_limit, rgb) = match emissive {
        Some(color) => (
            first.x(),
            second.y(),
            0.1,
            0.1,
            color.mul(1.2).div(luminance(color.clone())),
        ),
        None => (first.y(), second.z(), 0.2, 0.01, vec3(0., 0., 0.)),
    };
    let fade = smoothstep(0., fade_height, uv().y()).min(smoothstep(0., 0.4, uv().y().one_minus()));
    let effect = remap(a).mul(remap(b)).mul(fade);
    vec4_join(vec![rgb, smoothstep(0., alpha_limit, effect)])
}

pub fn init() -> App {
    let camera = PerspectiveCamera::new(25., INNER_WIDTH / INNER_HEIGHT, 0.1, 50.);
    camera.node.borrow_mut().position.set(1., 1., 3.);
    let scene = Scene::new();
    let map = TextureLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures/noises/perlin/rgb-256x256.png"),
        )
        .expect("rgb-256x256.png");
    map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);

    let hex = Color::from_hex(0xff8b4d);
    let (color, emissive_color) = uniform_settable(Type::Vec3, vec![hex.r, hex.g, hex.b]);
    let scalar = |x| uniform_settable(Type::F32, vec![x]);
    let (scale, time_scale) = scalar(0.2);
    let (strength, parabol_strength) = scalar(1.);
    let (offset, parabol_offset) = scalar(0.3);
    let (amplitude, parabol_amplitude) = scalar(0.2);
    let t = time().mul(scale);

    let mut floor_material = MeshBasicNodeMaterial::new();
    floor_material.transparent = true;
    floor_material.output_node = Some(floor_output(&map, &t, &color));
    let floor = Mesh::new(Rc::new(plane_geometry(2., 2., 1, 1)), floor_material);
    floor.borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&floor);

    let mut cylinder = cylinder_geometry_full(1., 1., 1., 20, 20, true, 0., TAU);
    cylinder.translate(0., 0.5, 0.);
    let geometry = Rc::new(cylinder);
    for (amplitude, emissive) in [(amplitude.sub(0.05), Some(&color)), (amplitude, None)] {
        let mut material = MeshBasicNodeMaterial::new();
        material.transparent = true;
        material.side = Side::Double;
        material.position_node = Some(twisted_cylinder(&strength, &offset, amplitude, &t));
        material.output_node = Some(cylinder_output(&map, &t, emissive));
        scene.add(&Mesh::new(geometry.clone(), material));
    }

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_clear_color(Color::from_hex(0x201919), 1.);
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;

    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let output = scene_pass.texture_node("output");
    let bloom_pass = bloom(output.clone());
    bloom_pass.radius.set(vec![0.1]);
    bloom_pass.threshold.set(vec![1.]);
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node = Some(output.add(bloom_pass.node()));

    let mut controls = OrbitControls::new(&mut camera.borrow_mut());
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.y = 0.4;
    controls.enable_damping = true;
    controls.min_distance = 0.1;
    controls.max_distance = 50.;

    App {
        renderer,
        scene,
        camera,
        controls,
        render_pipeline,
        scene_pass,
        bloom_pass,
        emissive_color,
        time_scale,
        parabol_strength,
        parabol_offset,
        parabol_amplitude,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera.borrow_mut(), None);
    app.render_pipeline.render(&mut app.renderer);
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

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_tsl_vfx_tornado.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
