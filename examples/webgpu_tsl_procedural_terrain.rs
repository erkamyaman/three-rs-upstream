//! Port of `examples/webgpu_tsl_procedural_terrain.html`. MaterialX noise
//! displaces the same mesh in the shadow and colour passes. Two additional
//! samples per vertex supply the surface normal for lighting and rock cover.

use std::{
    f64::consts::{FRAC_PI_2, PI},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    block, float, loop_options, mix, position_local, sign, step, to_var, transform_normal_to_view,
    uniform_settable, varying_property, vec3, vec3_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    plane_geometry, Background, Color, DirectionalLight, HdrLoader, Mesh, MeshBasicNodeMaterial,
    MeshPhysicalNodeMaterial, ObjectRef, PerspectiveCamera, Raycaster, Renderer,
    RendererParameters, Scene, ToneMapping, Vector2, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub terrain: ObjectRef,
    pub water: ObjectRef,
    pub environment: PmremEnvironment,
    pub settings: Settings,
    drag: Drag,
}

pub struct Settings {
    pub noise_iterations: SettableValue,
    pub position_frequency: SettableValue,
    pub warp_frequency: SettableValue,
    pub warp_strength: SettableValue,
    pub strength: SettableValue,
    pub offset: SettableValue,
    pub normal_lookup_shift: SettableValue,
    pub sand: SettableValue,
    pub grass: SettableValue,
    pub snow: SettableValue,
    pub rock: SettableValue,
}

struct Drag {
    screen: Vector2,
    previous: Vector3,
    object: ObjectRef,
    down: bool,
}

fn terrain_material() -> (MeshBasicNodeMaterial, Settings) {
    let scalar = |value| uniform_settable(Type::F32, vec![value]);
    let (iterations, noise_iterations) = scalar(3.);
    let (frequency, position_frequency) = scalar(0.175);
    let (warp_freq, warp_frequency) = scalar(6.);
    let (warp, warp_strength) = scalar(1.);
    let (height, strength) = scalar(10.);
    let (translation, offset) = uniform_settable(Type::Vec2, vec![0., 0.]);
    let (shift, normal_lookup_shift) = scalar(0.01);
    let color = |hex| uniform_settable(Type::Vec3, Color::from_hex(hex).to_array().to_vec());
    let (sand_color, sand) = color(0xffe894);
    let (grass_color, grass) = color(0x85d534);
    let (snow_color, snow) = color(0xffffff);
    let (rock_color, rock) = color(0xbfbd8d);
    let settings = Settings {
        noise_iterations,
        position_frequency,
        warp_frequency,
        warp_strength,
        strength,
        offset,
        normal_lookup_shift,
        sand,
        grass,
        snow,
        rock,
    };

    let elevation = |xz: NodeRef| {
        let warped = to_var(None, xz.add(&translation));
        let perturb = mx_noise_float(warped.mul(&frequency).mul(&warp_freq), 1., 0.).mul(&warp);
        let value = to_var(None, float(0.));
        let accumulate = loop_options("i", Type::F32, float(1.), iterations.clone(), "<=", |i| {
            let input = warped.mul(&frequency).mul(i.mul(2.)).add(i.mul(987.));
            vec![value.add_assign(mx_noise_float(input, 1., 0.).div(i.add(1.).mul(2.)))]
        });
        block(
            vec![
                warped.clone(),
                warped.add_assign(perturb),
                value.clone(),
                accumulate,
            ],
            value.abs().pow(2.).mul(sign(value)).mul(&height),
        )
    };

    let normal = varying_property("vTerrainNormal", Type::Vec3, false);
    let world = varying_property("vTerrainPosition", Type::Vec3, false);
    let a = to_var(
        None,
        position_local().add(vec3_join(vec![shift.clone(), float(0.), float(0.)])),
    );
    let b = to_var(
        None,
        position_local().add(vec3_join(vec![float(0.), float(0.), shift.negate()])),
    );
    let position = to_var(None, position_local());
    let to_a = a.sub(&position).normalize();
    let to_b = b.sub(&position).normalize();
    let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0x85d534), 0.5, 0.);
    material.position_node = Some(block(
        vec![
            a.clone(),
            b.clone(),
            position.clone(),
            position.y().add_assign(elevation(position_local().xz())),
            a.y().add_assign(elevation(a.xz())),
            b.y().add_assign(elevation(b.xz())),
            normal.assign(to_a.cross(to_b)),
            world.assign(position.add(vec3_join(vec![
                translation.x(),
                float(0.),
                translation.y(),
            ]))),
        ],
        position,
    ));
    material.normal_node = Some(transform_normal_to_view(&normal));

    let grass_mix = step(-0.06, world.y());
    let slope = step(0.5, normal.dot(vec3(0., 1., 0.))).one_minus();
    let rock_mix = slope.mul(&grass_mix);
    let snowline = mx_noise_float(world.xz().mul(25.), 1., 0.)
        .mul(0.1)
        .add(0.45);
    let ground = mix(sand_color, grass_color, grass_mix);
    let mountain = mix(ground, rock_color, rock_mix);
    material.color_node = Some(mix(mountain, snow_color, step(snowline, world.y())));
    (material, settings)
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(35., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(-10., 8., -2.2);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.shadow_map_enabled = true;
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);

    let mut scene = Scene::new();
    let path = three_rs::testing::three_js_dir()
        .join("examples/textures/equirectangular/pedestrian_overpass_1k.hdr");
    let hdr = HdrLoader::new().load(path).unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    scene.background = Some(Background::Pmrem(environment.handle()));
    scene.background_blurriness = 0.5;
    scene.environment = Some(environment.handle());

    let light = DirectionalLight::new(Color::from_hex(0xffffff), 2.);
    {
        let mut object = light.borrow_mut();
        object.position.set(6.25, 3., 4.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(1024., 1024.);
        shadow.camera.set_near(0.1);
        shadow.camera.set_far(30.);
        shadow.camera.set_bounds(-8., 8., 8., -8.);
        shadow.normal_bias = 0.05;
    }
    scene.add(&light);
    let (material, settings) = terrain_material();
    let mut geometry = plane_geometry(10., 10., 500, 500);
    geometry.delete_attribute("uv");
    geometry.delete_attribute("normal");
    geometry.rotate_x(-FRAC_PI_2);
    let terrain = Mesh::new(Rc::new(geometry), material);
    terrain.borrow_mut().receive_shadow = true;
    terrain.borrow_mut().cast_shadow = true;
    scene.add(&terrain);

    let mut material = MeshPhysicalNodeMaterial::physical(Color::from_hex(0x4db2ff), 0.5, 0.);
    material.transmission = 1.;
    material.ior = 1.333;
    let water = Mesh::new(Rc::new(plane_geometry(10., 10., 1, 1)), material);
    water.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    water.borrow_mut().position.y = -0.1;
    scene.add(&water);

    // The page raycasts an invisible, undisplaced plane so that dragging
    // stays continuous across steep slopes and water.
    let plane = Mesh::new(
        Rc::new(plane_geometry(10., 10., 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    plane.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    plane.borrow_mut().visible = false;
    scene.add(&plane);
    let drag = Drag {
        screen: Vector2::default(),
        previous: Vector3::ZERO,
        object: plane,
        down: false,
    };
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.max_polar_angle = PI * 0.45;
    controls.target.y = -0.5;
    controls.enable_damping = true;
    controls.min_distance = 0.1;
    controls.max_distance = 50.;
    App {
        renderer,
        camera,
        scene,
        controls,
        terrain,
        water,
        environment,
        settings,
        drag,
    }
}

fn intersect(app: &App) -> Option<Vector3> {
    let mut ray = Raycaster::default();
    ray.set_from_camera(&app.drag.screen, &app.camera);
    ray.intersect_object(&app.drag.object, false)
        .first()
        .map(|hit| hit.point)
}

pub fn pointer_move(app: &mut App, x: f64, y: f64, width: f64, height: f64) {
    app.drag
        .screen
        .set((x / width - 0.5) * 2., -(y / height - 0.5) * 2.);
}

pub fn pointer_down(app: &mut App) {
    if let Some(point) = intersect(app) {
        app.controls.enabled = false;
        app.drag.down = true;
        app.drag.object.borrow_mut().scale.set_scalar(10.);
        app.drag.previous = point;
    }
}

pub fn pointer_up(app: &mut App) {
    app.drag.down = false;
    app.controls.enabled = true;
    app.drag.object.borrow_mut().scale.set_scalar(1.);
}

pub fn animate(app: &mut App) {
    app.controls.update(&mut app.camera, None);
    if app.drag.down {
        if let Some(point) = intersect(app) {
            let mut offset = app.settings.offset.get();
            offset[0] += app.drag.previous.x - point.x;
            offset[1] += app.drag.previous.z - point.z;
            app.settings.offset.set(offset);
            app.drag.previous = point;
        }
    }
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
        .unwrap_or_else(|| "target/webgpu_tsl_procedural_terrain.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
