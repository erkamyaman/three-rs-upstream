//! webgpu_materials_retroreflection.html. Retroreflective road cones under a
//! camera-mounted flash, above a rough, locally wet planar reflector.
use std::cell::{RefCell, RefMut};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::extras::Shape;
use three_rs::geometries::{cylinder_geometry_full, extrude_geometry, ExtrudeGeometryOptions};
use three_rs::materials::{MeshPhysicalNodeMaterial, MeshStandardNodeMaterial, Side};
use three_rs::nodes::display::{bloom, hash_blur_with, BloomNode, HashBlurOptions};
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::reflector_node::{reflector, ReflectorNode, ReflectorParameters};
use three_rs::nodes::tsl::{
    color, float, fwidth, length, material_color, material_roughness, mix, position_local,
    position_world, smoothstep, transform_normal_to_view, uniform_settable, vec2, vec2_join,
    vec3_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    box_geometry, pass, plane_geometry, sphere_geometry, Background, BufferGeometry, Color, Fog,
    Group, Mesh, MeshBasicNodeMaterial, ObjectRef, PassNode, PerspectiveCamera, PointLight,
    RenderPipeline, Renderer, RendererParameters, Scene, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub scene_pass: PassNode,
    pub bloom_pass: BloomNode,
    pub render_pipeline: RenderPipeline,
    pub environment: PmremEnvironment,
    pub reflection: ReflectorNode,
    pub front_light: ObjectRef,
    pub reflected_flash_light: ObjectRef,
    pub amount: SettableValue,
}

fn noise(p: NodeRef) -> NodeRef {
    mx_noise_float(p, 1., 0.)
}

fn night_environment() -> Scene {
    let scene = Scene::new();
    let mut sky = MeshBasicNodeMaterial::new();
    sky.side = Side::Back;
    sky.color_node = Some(mix(
        color(0x05070c),
        color(0x2a3148),
        position_local().normalize().y().abs().one_minus().pow(4.),
    ));
    scene.add(&Mesh::new(Rc::new(sphere_geometry(10., 32, 16)), sky));

    let mut facade = MeshBasicNodeMaterial::new();
    let p = position_world();
    let cell = vec2_join(vec![p.x().add(p.z().mul(1.7)).mul(3.), p.y().mul(2.5)]);
    let uv = cell.fract();
    let window = smoothstep(0.15, 0.3, uv.x())
        .mul(smoothstep(0.7, 0.85, uv.x()).one_minus())
        .mul(smoothstep(0.2, 0.35, uv.y()))
        .mul(smoothstep(0.65, 0.8, uv.y()).one_minus());
    let lit = smoothstep(0., 0.1, noise(cell.floor().mul(0.731).add(0.37)));
    let tint = mix(
        color(0x88a8ff),
        color(0xffc16b),
        noise(cell.floor().mul(0.317)).add(1.).mul(0.5),
    );
    facade.color_node = Some(mix(color(0x05060a), tint.mul(12.), window.mul(lit)));
    for i in 0..8 {
        let angle = i as f64 / 8. * TAU + 0.35;
        let height = 2.5 + (i as f64 * 2.7) % 3.5;
        let building = Mesh::new(
            Rc::new(box_geometry(2., height, 1., 1, 1, 1)),
            facade.clone(),
        );
        building
            .borrow_mut()
            .position
            .set(angle.cos() * 9., height / 2. - 0.5, angle.sin() * 9.);
        building.look_at(&Vector3::new(0., height / 2. - 0.5, 0.));
        scene.add(&building);
    }
    let lamp = |color, radius, x, y, z| {
        let mut material = MeshBasicNodeMaterial::new();
        material.color = color;
        let light = Mesh::new(Rc::new(sphere_geometry(radius, 32, 16)), material);
        light.borrow_mut().position.set(x, y, z);
        scene.add(&light);
    };
    for i in 0..6 {
        let angle = i as f64 / 6. * TAU + 0.7;
        let color = if i % 3 == 2 {
            Color::new(7., 9., 13.)
        } else {
            Color::new(18., 11., 4.)
        };
        lamp(
            color,
            0.35,
            angle.cos() * 8.,
            2.5 + (i % 3) as f64,
            angle.sin() * 8.,
        );
    }
    lamp(Color::new(2.5, 3., 4.), 0.6, 4., 7., -5.);
    scene
}

fn floor(scene: &Scene) -> ReflectorNode {
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0x1b1e23), 0.6, 0.);
    let mut parameters = ReflectorParameters::default();
    parameters.resolution_scale = 0.5;
    let mut reflection = reflector(parameters);
    reflection.target().borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&reflection.target());
    let position = position_world().xz();
    let bandlimit = |p| smoothstep(0.5, 1.5, length(fwidth(p))).one_minus();
    let grain = noise(position.mul(60.))
        .mul(bandlimit(position.mul(60.)))
        .mul(0.2);
    let patches = noise(position.mul(1.5)).mul(0.08);
    let asphalt = material_color().mul(grain.add(patches).add(1.));
    let puddle = smoothstep(0.25, 0.45, noise(position.mul(0.45).add(6.27)));
    // Finite differences fade to zero in puddles and at grazing angles.
    let bump_noise = |p: &NodeRef| noise(p.mul(180.));
    let e = 0.002;
    let strength = puddle
        .one_minus()
        .mul(bandlimit(position.mul(180.)))
        .mul(0.0015);
    let h = bump_noise(&position);
    let hx = bump_noise(&position.add(vec2(e, 0.)));
    let hz = bump_noise(&position.add(vec2(0., e)));
    let bump = vec3_join(vec![
        h.sub(hx).mul(strength.clone()),
        hz.sub(h).mul(strength),
        float(e),
    ])
    .normalize();
    material.normal_node = Some(transform_normal_to_view(bump.clone()));
    reflection.uv_node = reflection.uv_node.add(bump.xy().mul(0.03));
    material.color_node = Some(mix(asphalt.clone(), asphalt.mul(0.3), puddle.clone()));
    material.roughness_node = Some(mix(
        noise(position.mul(50.))
            .mul(bandlimit(position.mul(50.)))
            .mul(0.15)
            .add(material_roughness()),
        float(0.05),
        puddle.clone(),
    ));
    let wetness = mix(float(0.15), float(0.7), puddle.clone());
    let blur = mix(float(0.08), float(0.005), puddle);
    let mut blur_options = HashBlurOptions::default();
    blur_options.repeats = float(32.);
    let reflected = hash_blur_with(
        |uv| reflection.sample(uv),
        reflection.uv_node.clone(),
        blur,
        blur_options,
    );
    material.emissive_node = Some(reflected.rgb().mul(wetness));
    let ground = Mesh::new(Rc::new(plane_geometry(40., 40., 1, 1)), material);
    ground.borrow_mut().rotate_x(-FRAC_PI_2);
    scene.add(&ground);
    reflection
}

fn base_geometry() -> BufferGeometry {
    let half = 0.42 / 2.;
    let radius = 0.08;
    let a = half - radius;
    let mut s = Shape::new();
    s.move_to(-a, -half)
        .line_to(a, -half)
        .absarc(a, -a, radius, -FRAC_PI_2, 0., false)
        .line_to(half, a)
        .absarc(a, a, radius, 0., FRAC_PI_2, false)
        .line_to(-a, half)
        .absarc(-a, a, radius, FRAC_PI_2, PI, false)
        .line_to(-half, -a)
        .absarc(-a, -a, radius, PI, PI * 1.5, false);
    let mut options = ExtrudeGeometryOptions::default();
    options.depth = 0.04;
    options.bevel_enabled = false;
    let mut geometry = extrude_geometry(&[s], &options);
    geometry.rotate_x(-FRAC_PI_2);
    geometry
}

fn cones(scene: &Scene) -> SettableValue {
    let mut orange = MeshPhysicalNodeMaterial::physical(Color::from_hex(0xff6a00), 0.45, 0.);
    orange.roughness_node = Some(
        noise(position_local().mul(30.))
            .mul(0.2)
            .add(material_roughness()),
    );
    orange.color_node =
        Some(material_color().mul(noise(position_local().add(7.3).mul(20.)).mul(0.1).add(1.)));
    let mut band = MeshPhysicalNodeMaterial::physical(Color::from_hex(0xf7f0d6), 0.22, 0.);
    let (node, amount) = uniform_settable(Type::F32, vec![1.]);
    band.retroreflectivity_node = Some(node);
    let base = Rc::new(base_geometry());
    let body = Rc::new(cylinder_geometry_full(
        0.035, 0.17, 0.71, 96, 1, false, 0., TAU,
    ));
    let radius = |y: f64| (0.17 + (0.035 - 0.17) * ((y - 0.04) / 0.71).clamp(0., 1.)) * 1.01;
    let bands = [(0.6, 0.10), (0.4, 0.06)].map(|(t, h)| {
        let y = 0.04 + 0.71 * t;
        (
            y,
            Rc::new(cylinder_geometry_full(
                radius(y + h / 2.),
                radius(y - h / 2.),
                h,
                96,
                1,
                true,
                0.,
                TAU,
            )),
        )
    });
    for i in 0..5 {
        let cone = Group::new();
        cone.add(&Mesh::new(base.clone(), orange.clone()));
        let trunk = Mesh::new(body.clone(), orange.clone());
        trunk.borrow_mut().position.y = 0.04 + 0.71 * 0.5;
        cone.add(&trunk);
        for (y, geometry) in &bands {
            let strip = Mesh::new(geometry.clone(), band.clone());
            strip.borrow_mut().position.y = *y;
            cone.add(&strip);
        }
        let angle = i as f64 / 5. * TAU;
        cone.borrow_mut()
            .position
            .set(angle.cos() * 1.1, 0., angle.sin() * 1.1);
        scene.add(&cone);
    }
    amount
}

pub fn init() -> App {
    let camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(2.3, 1.32, 3.25);
    let mut scene = Scene::new();
    let night = Color::from_hex(0x0f131a);
    scene.background = Some(Background::Color(night));
    scene.fog = Some(Fog::new(night, 4., 18.).into());
    scene.add(&camera.node);
    let front_light = PointLight::new(Color::from_hex(0xffffff), 5., 12.);
    camera.node.add(&front_light);
    let reflected_flash_light = PointLight::new(Color::from_hex(0xffffff), 5. * 0.35, 12.);
    scene.add(&reflected_flash_light);
    let reflection = floor(&scene);
    let amount = cones(&scene);
    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let environment =
        PmremEnvironment::from_scene(&mut renderer, &mut night_environment(), 0.02).unwrap();
    scene.environment = Some(environment.handle());
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let scene_color = scene_pass.texture_node("output");
    let bloom_pass = bloom(scene_color.clone());
    bloom_pass.strength.set(vec![0.15]);
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node = Some(scene_color.add(bloom_pass.node()));
    let mut controls = OrbitControls::new(&mut camera.borrow_mut());
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 0.33, 0.);
    controls.max_polar_angle = FRAC_PI_2 - 0.05;
    controls.enable_damping = true;
    controls.update(&mut camera.borrow_mut(), None);
    App {
        renderer,
        scene,
        camera,
        controls,
        scene_pass,
        bloom_pass,
        render_pipeline,
        environment,
        reflection,
        front_light,
        reflected_flash_light,
        amount,
    }
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera.borrow_mut(), None);
    let p = app.camera.borrow().node.borrow().position;
    let flash = app.front_light.borrow().light().unwrap().light.intensity;
    {
        let mut reflected = app.reflected_flash_light.borrow_mut();
        reflected.position.set(p.x, -p.y, p.z);
        reflected.light_mut().unwrap().light.intensity = flash * 0.35;
    }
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_retroreflection.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
