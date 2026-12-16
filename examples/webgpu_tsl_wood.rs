//! Port of `webgpu_tsl_wood.html` and the grain graph from WoodNodeMaterial.js.
//! Ten species, four clearcoat finishes and a configurable sample share a
//! rounded board geometry. Each board samples a different slice of the grain.
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::text_geometry::{text_geometry, TextGeometryOptions};
use three_rs::geometries::{circle_geometry, rounded_box_geometry};
use three_rs::loaders::FontLoader;
use three_rs::nodes::materialx::{mx_noise_float, mx_noise_vec3};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    call_wgsl, float, fwidth, length, mix, position_local, position_view, position_world,
    smoothstep, to_const, uniform_value, vec3, vec3_join, vec4, wgsl_fn,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::{
    Background, Color, Group, HdrLoader, Mesh, MeshBasicNodeMaterial, MeshPhysicalNodeMaterial,
    ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const FINISHES: [(&str, f64, f64); 4] = [
    ("raw", 0., 0.),
    ("matte", 1., 1.),
    ("semigloss", 1., 0.4),
    ("gloss", 1., 0.1),
];

#[derive(Clone, Copy)]
pub struct Wood {
    pub center_size: f64,
    /// Radial scale and longitudinal stretch.
    pub large_scale: [f64; 2],
    /// Strength and scale.
    pub small_warp: [f64; 2],
    pub fine_warp: [f64; 2],
    /// Thickness, bias, variance, variance scale and bark thickness.
    pub rings: [f64; 5],
    /// Scale and intensity.
    pub splotch: [f64; 2],
    /// Scale and size.
    pub cell: [f64; 2],
    /// Dark and light sRGB colours.
    pub grain: [u32; 2],
}
mod presets {
    include!("webgpu_tsl_wood/presets.rs");
}
pub use presets::PRESETS;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub environment: PmremEnvironment,
    pub custom: ObjectRef,
    custom_offset: f64,
}

fn scalar(x: f64) -> NodeRef {
    uniform_value(Type::F32, vec![x])
}

fn space_warp(p: &NodeRef, strength: NodeRef, xy: NodeRef, z: NodeRef) -> NodeRef {
    let scaled = vec3_join(vec![xy.clone(), xy, z]).mul(p).mul(1.6 * 1.5);
    let noise = mx_noise_vec3(scaled, 1., 0.)
        .mul(0.5)
        .add(0.5)
        .sub(0.5)
        .mul(strength);
    let radial = to_const(None, p.mul(vec3(1., 1., 0.)));
    to_const(None, noise.mul(radial.normalize()).add(radial))
}

fn soft_light(t: NodeRef, c: NodeRef, detail: NodeRef) -> NodeRef {
    let one = vec3(1., 1., 1.);
    let screen = one.sub(one.sub(&detail).mul(one.sub(&c)));
    to_const(
        None,
        float(1.)
            .sub(&t)
            .mul(&c)
            .add(t.mul(one.sub(&c).mul(detail).mul(&c).add(c.mul(screen)))),
    )
}

fn grain(w: Wood, offset: f64) -> NodeRef {
    let p = to_const(
        None,
        position_local().add(uniform_value(Type::Vec3, vec![-0.1, 0., offset])),
    );
    let center = length(p.mul(vec3(1., 1., 0.)))
        .clamp(0., 1.)
        .mul(scalar(w.center_size));
    let [wide, stretch] = w.large_scale.map(scalar);
    let [strength, scale] = w.small_warp.map(scalar);
    let main = space_warp(
        &space_warp(&p, center, wide, stretch),
        strength,
        scale,
        float(0.17),
    );
    let [strength, scale] = w.fine_warp.map(scalar);
    let detail = space_warp(&main, strength, scale, float(0.17));
    let radius = to_const(None, length(&detail));
    let distance = to_const(None, length(position_view()));
    let [thickness, bias, variance, variance_scale, bark] = w.rings.map(scalar);
    let noise = |pos| mx_noise_float(pos, 1., 0.).mul(0.5).add(0.5);
    let rings = noise(radius.mul(variance_scale))
        .mul(variance)
        .add(&radius)
        .mul(float(1.).div(thickness))
        .fract()
        .mul(bark);
    // The descending mapRange in the add-on clamps with max(min(x,0),1),
    // so it contributes a constant upper bound of one.
    let sharp = rings.div(bias).clamp(0., 1.);
    let blur = to_const(None, distance.div(10.).max(1.));
    let rings = smoothstep(blur.negate(), blur, sharp.sub(0.5))
        .mul(0.5)
        .add(0.5);
    let [dark, light] = w
        .grain
        .map(|c| uniform_value(Type::Vec3, Color::from_hex(c).to_array().to_vec()));
    let base = to_const(None, mix(dark, light, rings));

    let [cell_scale, size] = w.cell.map(scalar);
    let cell_warp = space_warp(
        &main.mul(cell_scale.div(50.)),
        cell_scale.div(1000.),
        float(0.1),
        float(1.77),
    );
    let voronoi = wgsl_fn(include_str!("webgpu_tsl_wood/voronoi.wgsl"), vec![]);
    let cells = call_wgsl(
        &voronoi,
        vec![
            ("x", vec3_join(vec![cell_warp.xy().mul(75.), float(0.)])),
            ("smoothness", float(0.5)),
            ("randomness", float(1.)),
        ],
    );
    let size = to_const(None, size.div(distance.mul(10.).max(1.)));
    let cells = to_const(
        None,
        cells.sub(&size).div(size.add(0.21).sub(size)).clamp(0., 1.),
    );
    let [scale, intensity] = w.splotch.map(scalar);
    let angle = to_const(
        None,
        detail
            .y()
            .atan2(detail.x())
            .div(TAU)
            .add(0.5)
            .clamp(0., 1.)
            .mul(TAU * 3.),
    );
    let coords = vec3_join(vec![angle.sin(), radius, angle.cos().mul(p.z())]);
    let flecks = to_const(None, noise(vec3(0.1, 1.19, 0.05).mul(coords).mul(scale)));
    soft_light(intensity, soft_light(float(0.407), base, cells), flecks)
}

fn finish(wood: Wood, offset: f64, clearcoat: f64, roughness: f64) -> MeshPhysicalNodeMaterial {
    let mut material = MeshPhysicalNodeMaterial::physical(Color::from_hex(0xffffff), 1., 0.);
    material.clearcoat = clearcoat;
    material.clearcoat_roughness = roughness;
    material.color_node = Some(grain(wood, offset));
    material
}

pub fn set_custom(app: &mut App, wood: Wood, clearcoat: f64, roughness: f64) {
    let material = finish(wood, app.custom_offset, clearcoat, roughness);
    app.custom.borrow_mut().mesh_mut().unwrap().material = Some(material);
}

fn grid() -> ObjectRef {
    let coord = position_world().xz();
    let width = to_const(None, fwidth(&coord));
    let smoothing = to_const(None, width.x().max(width.y()).mul(0.5));
    let edge = |size, dist| {
        smoothstep(
            float(size).add(&smoothing),
            float(size).sub(&smoothing),
            dist,
        )
    };
    let centered = to_const(None, coord.fract().sub(0.5).abs());
    let dots = edge(0.03, centered.x().max(centered.y()));
    let lines = edge(0.005, centered.x()).max(edge(0.005, centered.y()));
    let fade = smoothstep(30., 10., length(position_world()));
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(
        mix(
            vec4(1., 1., 1., 0.),
            vec4(0.5, 0.5, 0.5, 1.),
            dots.max(lines),
        )
        .mul(fade),
    );
    material.transparent = true;
    let plane = Mesh::new(Rc::new(circle_geometry(40., 32)), material);
    plane.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    plane.borrow_mut().render_order = -1.;
    plane
}

fn position(species: i32, finish: i32) -> Vector3 {
    Vector3::new(0., f64::from(finish) - 2., f64::from(species) - 5. + 0.45)
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(75., INNER_WIDTH / INNER_HEIGHT, 0.1, 1000.);
    camera.node.borrow_mut().position.set(-0.1, 5., 0.548);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 0., 0.548);
    let dir = three_rs::testing::three_js_dir().join("examples");
    let hdr = HdrLoader::new()
        .load(dir.join("textures/equirectangular/san_giuseppe_bridge_2k.hdr"))
        .unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(0xffffff)));
    scene.environment = Some(environment.handle());
    scene.environment_intensity = 2.;
    let base = Group::new();
    base.borrow_mut().set_rotation(0., 0., -FRAC_PI_2);
    base.borrow_mut().position.z = 0.548;
    scene.add(&base);
    let font = FontLoader::new()
        .load(dir.join("fonts/helvetiker_regular.typeface.json"))
        .unwrap();
    let mut opts = TextGeometryOptions::new();
    opts.size = 0.1;
    opts.extrude.depth = 0.001;
    opts.extrude.curve_segments = 12;
    let label = |name: &str, location: Vector3| {
        let mut geometry = text_geometry(name, &font, &opts);
        let b = geometry.compute_bounding_box().unwrap();
        geometry.translate(
            -0.5 * (b.max.x - b.min.x),
            -0.5 * (b.max.y - b.min.y),
            -0.5 * (b.max.z - b.min.z),
        );
        let material = MeshBasicNodeMaterial::standard(Color::from_hex(0), 1., 0.);
        let text = Mesh::new(Rc::new(geometry), material);
        text.borrow_mut().set_rotation(0., -FRAC_PI_2, 0.);
        text.borrow_mut().position = location;
        base.add(&text);
    };
    for (y, (name, _, _)) in FINISHES.iter().enumerate() {
        label(name, position(-1, y as i32));
    }
    scene.add(&grid());
    for (x, (name, _)) in PRESETS.iter().enumerate() {
        label(name, position(x as i32, -1));
    }
    let geometry = Rc::new(rounded_box_geometry(0.125, 0.9, 0.9, 10, 0.02));
    let mut rng = DeterministicRandom::new();
    rng.skip(5); // Inspector
    for (x, (_, wood)) in PRESETS.into_iter().enumerate() {
        for (y, (_, coat, roughness)) in FINISHES.into_iter().enumerate() {
            let board = Mesh::new(geometry.clone(), finish(wood, rng.next(), coat, roughness));
            board.borrow_mut().position = position(x as i32, y as i32);
            base.add(&board);
        }
    }
    label("custom", position(4, 5));
    let custom_offset = rng.next();
    let custom = Mesh::new(geometry, finish(PRESETS[0].1, custom_offset, 1., 0.2));
    custom.borrow_mut().position = position(5, 5);
    base.add(&custom);
    App {
        renderer,
        camera,
        scene,
        controls,
        environment,
        custom,
        custom_offset,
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_tsl_wood.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
