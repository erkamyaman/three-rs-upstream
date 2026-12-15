//! Port of three.js/examples/webgpu_lights_sunlight.html. A first-person
//! camera looks along an avenue through two stabilized shadow cascades.
use std::rc::Rc;

use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::addons::objects::SkyMesh;
use three_rs::addons::sun_shadow::SunShadowNode;
use three_rs::math::math_utils::SeededRandom;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{fog, mix, output_property, range_fog_factor, vec3};
use three_rs::{
    box_geometry, plane_geometry, Color, DirectionalLight, Fog, InstancedMesh, Matrix4, Mesh,
    MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene,
    Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub light: ObjectRef,
    pub shadow: SunShadowNode,
    pub sky: SkyMesh,
    pub azimuth: f64,
    pub elevation: f64,
    pub show_cascades: bool,
    timer: Timer,
    environment: Option<PmremEnvironment>,
    scene_env: Scene,
}

fn avenue(scene: &Scene) {
    let standard = |hex| MeshStandardNodeMaterial::standard(Color::from_hex(hex), 1., 0.);
    let ground = Mesh::new(
        Rc::new(plane_geometry(10000., 10000., 1, 1)),
        standard(0xa39f8e),
    );
    ground
        .borrow_mut()
        .set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);
    let posts = InstancedMesh::new(
        Rc::new(box_geometry(1., 10., 1., 1, 1, 1)),
        standard(0x475161),
        120,
    );
    let towers = InstancedMesh::new(
        Rc::new(box_geometry(10., 1., 10., 1, 1, 1)),
        standard(0xffffff),
        60,
    );
    for object in [&posts, &towers] {
        object.borrow_mut().cast_shadow = true;
        object.borrow_mut().receive_shadow = true;
        scene.add(object);
    }
    let mut m = Matrix4::identity();
    for i in 0..60 {
        for (j, side) in [-1., 1.].into_iter().enumerate() {
            m.make_translation(30. - i as f64 * 17., 5., side * 13.);
            posts.borrow_mut().set_matrix_at(2 * i + j, &m);
        }
    }
    let colors = [Color::from_hex(0x08d9d6), Color::from_hex(0xff2e63)];
    let mut random = SeededRandom::new(6);
    random.draw(); // MathUtils.seededRandom(6) also consumes the first draw.
    for i in 0..30 {
        for (j, side) in [-1., 1.].into_iter().enumerate() {
            let h = 20. + random.draw() * 40.;
            m.make_scale(1., h, 1.).set_position(
                -40. - i as f64 * 32. - random.draw() * 10.,
                h * 0.5,
                side * (38. + random.draw() * 55.),
            );
            towers.borrow_mut().set_matrix_at(i * 2 + j, &m);
            towers
                .borrow_mut()
                .set_color_at(i * 2 + j, &colors[(i + j) % 2]);
        }
    }
}

pub fn init() -> App {
    let mut scene = Scene::new();
    scene.environment_intensity = 0.5;
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.5, 5000.);
    camera.node.borrow_mut().position.set(60., 8., 0.);
    camera.look_at(&Vector3::new(-60., 8., 0.));
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.6;
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 40.;
    controls.look_speed = 0.2;
    let sky = SkyMesh::new();
    sky.mesh.borrow_mut().scale.set_scalar(9000.);
    sky.turbidity.set(vec![3.]);
    sky.rayleigh.set(vec![2.]);
    sky.cloud_speed.set(vec![0.]);
    sky.show_sun_disc.set(vec![0.]);
    scene.add(&sky.mesh);
    let light = DirectionalLight::new(Color::default(), 1.);
    let shadow = {
        let mut object = light.borrow_mut();
        object.cast_shadow = true;
        let source = object.light_mut().unwrap().shadow.as_mut().unwrap();
        source.camera.set_far(1000.);
        source.normal_bias = 0.05;
        let shadow = SunShadowNode::new(0, source, 2048);
        source.shadow_node = Some(shadow.node());
        shadow
    };
    scene.add(&light);
    avenue(&scene);
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        sky,
        shadow,
        light,
        timer: Timer::new(),
        scene_env: Scene::new(),
        environment: None,
        azimuth: 135.,
        elevation: 10.,
        show_cascades: false,
    };
    update_sun(&mut app);
    app
}

fn sun_color(dusk: u32, day: u32, elevation: f64) -> Color {
    let mut color = Color::default();
    color.lerp_colors(
        &Color::from_hex(dusk),
        &Color::from_hex(day),
        (elevation / 30.).min(1.),
    );
    color
}

pub fn set_show_cascades(app: &mut App, visible: bool) {
    app.show_cascades = visible;
    let color = sun_color(0xd9a273, 0xd8e2ea, app.elevation);
    app.scene.fog = Some(Fog::new(color, 500., 4000.).into());
    app.scene.fog_node = visible.then(|| {
        let tint = app
            .shadow
            .cascade_index()
            .mul(1.2)
            .add(vec3(0., 4.2, 2.1))
            .cos()
            .mul(0.3)
            .add(0.7);
        // Apply tint to the incoming surface, leaving the fog color untinted.
        let tinted = mix(
            output_property().xyz().mul(tint),
            color,
            range_fog_factor(500., 4000.),
        );
        fog(tinted, 1.)
    });
}

pub fn update_sun(app: &mut App) {
    let mut sun = Vector3::ZERO;
    sun.set_from_spherical_coords(
        1.,
        (90. - app.elevation).to_radians(),
        app.azimuth.to_radians(),
    );
    {
        let mut object = app.light.borrow_mut();
        object.position = sun;
        let light = &mut object.light_mut().unwrap().light;
        light.color = sun_color(0xff8a3d, 0xfff2e3, app.elevation);
        light.intensity = 3. + 2. * (app.elevation / 30.).min(1.);
    }
    set_show_cascades(app, app.show_cascades);
    app.sky.sun_position.set(vec![sun.x, sun.y, sun.z]);
    app.scene.environment = None;
    app.environment = None;
    app.scene_env.add(&app.sky.mesh);
    let env = PmremEnvironment::from_scene(&mut app.renderer, &mut app.scene_env, 0.).unwrap();
    app.scene.add(&app.sky.mesh);
    app.scene.environment = Some(env.handle());
    app.environment = Some(env);
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.node, delta);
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

pub fn controls(_: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_lights_sunlight.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
