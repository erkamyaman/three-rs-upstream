//! Three.js webgpu_lights_clustered.html. Moving point lights illuminate four
//! Phong spheres and a plane, with an optional per-slice heatmap before FXAA.
use std::cell::{RefCell, RefMut};
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;
use three_rs::addons::clustered_lighting::{ClusteredLighting, MAX_PER_CLUSTER};
use three_rs::addons::controls::OrbitControls;
use three_rs::materials::render_output;
use three_rs::nodes::display::{convert_to_texture, fxaa, FxaaNode, RttNode};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{float, mix, step, uniform_settable, vec3};
use three_rs::nodes::Type;
use three_rs::utils::now_ms;
use three_rs::{
    pass, plane_geometry, sphere_geometry, Color, ColorSpace, InstancedMesh, Matrix4, Mesh,
    MeshBasicNodeMaterial, MeshPhongNodeMaterial, ObjectRef, PassNode, PerspectiveCamera,
    PointLight, RenderPipeline, Renderer, RendererParameters, Scene, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const GRID: usize = 30;
const SPACING: f64 = 5.;
const RADIUS: f64 = 0.5;
const BIG_RADIUS: f64 = 6.;
const BASE_POWER: f64 = 45.;
const WAVE_HEIGHT: f64 = 4.;

pub struct Ball {
    pub light: ObjectRef,
    phase: f64,
}

struct Post {
    pipeline: RenderPipeline,
    input: RttNode,
    fxaa: FxaaNode,
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub spheres: ObjectRef,
    pub balls: Vec<Ball>,
    pub animated: bool,
    pub cluster_influence: SettableValue,
    pub debug_z_slice: SettableValue,
    scene_pass: PassNode,
    post: Post,
}

fn post_processing(
    renderer: &Renderer,
    pass: &PassNode,
    influence: f64,
    slice: f64,
) -> (Post, SettableValue, SettableValue) {
    let lighting = renderer.clustered_lighting.as_ref().unwrap();
    let (z, debug_z_slice) = uniform_settable(Type::I32, vec![slice]);
    let (amount, cluster_influence) = uniform_settable(Type::F32, vec![influence]);
    let heat = lighting
        .light_count(z)
        .to(Type::F32)
        .div(float(MAX_PER_CLUSTER));
    let blue_green = mix(vec3(0., 0., 1.), vec3(0., 1., 0.), heat.mul(2.).saturate());
    let heat_color = mix(
        blue_green,
        vec3(1., 0., 0.),
        heat.sub(0.5).mul(2.).saturate(),
    );
    let scene = mix(
        pass.node(),
        heat_color,
        amount.mul(step(float(0.0001), heat)),
    );
    let input = convert_to_texture(render_output(scene, renderer.tone_mapping));
    let fxaa = fxaa(&input.texture());
    let mut pipeline = RenderPipeline::new();
    pipeline.output_color_transform = false;
    pipeline.output_node = Some(fxaa.node());
    (
        Post {
            pipeline,
            input,
            fxaa,
        },
        cluster_influence,
        debug_z_slice,
    )
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 1., 200.);
    camera.node.borrow_mut().position.set(36., 18., 36.);
    let scene = Scene::new();
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.set_pixel_ratio(DPR);
    renderer.tone_mapping = ToneMapping::Neutral;
    let (width, height) = renderer.drawing_buffer_size();
    renderer.clustered_lighting = Some(ClusteredLighting::new(width, height));

    let phong = |hex| {
        let mut m = MeshPhongNodeMaterial::phong(Color::from_hex(hex));
        m.shininess = 80.;
        m
    };
    let mut ground = plane_geometry(1000., 1000., 1, 1);
    ground.rotate_x(-FRAC_PI_2);
    scene.add(&Mesh::new(Rc::new(ground), phong(0x2a2a2a)));
    let big_positions: [(f64, f64); 4] = [(-9., -9.), (9., -9.), (-9., 9.), (9., 9.)];
    let geometry = Rc::new(sphere_geometry(BIG_RADIUS, 64, 32));
    let material = phong(0xdddddd);
    for (x, z) in big_positions {
        let mesh = Mesh::new(geometry.clone(), material.clone());
        mesh.borrow_mut().position.set(x, BIG_RADIUS, z);
        scene.add(&mesh);
    }

    let spheres = InstancedMesh::new(
        Rc::new(sphere_geometry(RADIUS, 32, 16)),
        MeshBasicNodeMaterial::new(),
        GRID * GRID,
    );
    scene.add(&spheres);
    let mut balls = Vec::new();
    let half_span = (GRID - 1) as f64 * SPACING / 2.;
    let mut matrix = Matrix4::identity();
    for ix in 0..GRID {
        for iz in 0..GRID {
            let x = ix as f64 * SPACING - half_span;
            let z = iz as f64 * SPACING - half_span;
            if big_positions
                .iter()
                .any(|&(cx, cz)| (x - cx).hypot(z - cz) < BIG_RADIUS + 1.)
            {
                continue;
            }
            let i = balls.len();
            matrix.make_translation(x, RADIUS, z);
            spheres.borrow_mut().set_matrix_at(i, &matrix);
            let mut color = Color::default();
            color.set_hsl(
                (ix * GRID + iz) as f64 / (GRID * GRID) as f64,
                1.,
                0.5,
                ColorSpace::LinearSrgb,
            );
            spheres.borrow_mut().set_color_at(i, &color);
            let light = PointLight::new(color, 1., 9.);
            light.borrow_mut().position.set(x, RADIUS, z);
            light
                .borrow_mut()
                .light_mut()
                .unwrap()
                .set_power(BASE_POWER);
            scene.add(&light);
            balls.push(Ball {
                phase: (ix + iz) as f64 * 0.5,
                light,
            });
        }
    }
    spheres
        .borrow_mut()
        .payload
        .instanced_mesh_mut()
        .unwrap()
        .count = balls.len();
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.enable_damping = true;
    controls.target.set(0., 6., 0.);
    controls.max_polar_angle = PI * 0.49;
    controls.min_distance = 4.;
    controls.max_distance = 400.;
    controls.update(&mut camera, None);
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let (post, cluster_influence, debug_z_slice) = post_processing(&renderer, &scene_pass, 0., 20.);
    App {
        renderer,
        scene,
        camera,
        controls,
        spheres,
        balls,
        animated: true,
        cluster_influence,
        debug_z_slice,
        scene_pass,
        post,
    }
}

pub fn set_intensity(app: &mut App, intensity: f64) {
    for ball in &app.balls {
        ball.light
            .borrow_mut()
            .light_mut()
            .unwrap()
            .set_power(BASE_POWER * intensity);
    }
}

pub fn animate(app: &mut App) {
    if app.animated {
        let time = now_ms() / 1000.;
        let mut spheres = app.spheres.borrow_mut();
        let mut matrix = Matrix4::identity();
        for (i, ball) in app.balls.iter().enumerate() {
            let mut light = ball.light.borrow_mut();
            light.position.y = RADIUS + (0.5 + 0.5 * (time * 1.5 + ball.phase).sin()) * WAVE_HEIGHT;
            matrix.make_translation(light.position.x, light.position.y, light.position.z);
            spheres.set_matrix_at(i, &matrix);
        }
    }
    app.controls.update(&mut app.camera.borrow_mut(), None);
    let (width, height) = app.renderer.drawing_buffer_size();
    app.post.input.set_size(width, height);
    app.post.fxaa.update();
    app.post.pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
    let (width, height) = app.renderer.drawing_buffer_size();
    app.renderer
        .clustered_lighting
        .as_mut()
        .unwrap()
        .set_size(width, height);
    (app.post, app.cluster_influence, app.debug_z_slice) = post_processing(
        &app.renderer,
        &app.scene_pass,
        app.cluster_influence.get()[0],
        app.debug_z_slice.get()[0],
    );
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
        .unwrap_or_else(|| "target/webgpu_lights_clustered.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
