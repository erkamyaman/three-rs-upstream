//! webgpu_postprocessing_ssgi_ballpool.html. Instanced rigid spheres,
//! point shadows, screen-space global illumination and temporal AA.
//! The native sphere solver follows the example's fixed step, restitution
//! and friction. Its sweep order differs from Bounce's dynamic BVH.
#[path = "shared/ball_pool.rs"]
pub mod ball_pool;
use ball_pool::{Ball, Pool, DEPTH, HEIGHT, RADIUS};
use std::cell::{RefCell, RefMut};
use std::f64::consts::PI;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::box_geometry;
use three_rs::lights::PointLight;
use three_rs::math::Ray;
use three_rs::nodes::display::{convert_to_texture, ssgi, traa, RttNode, SsgiNode, TraaNode};
use three_rs::nodes::mrt;
use three_rs::nodes::tsl::{
    diffuse_color, normal_view, output_property, pack_normal_to_rgb, vec4_join,
};
use three_rs::nodes::velocity::velocity;
use three_rs::testing::DeterministicRandom;
use three_rs::textures::TextureType;
use three_rs::{
    pass, Color, Mesh, MeshPhysicalNodeMaterial, PassNode, PerspectiveCamera, RenderPipeline,
    Renderer, RendererParameters, Scene,
};
use three_rs::{
    sphere_geometry, InstancedMesh, Matrix4, ObjectRef, Raycaster, Timer, ToneMapping, Vector2,
    Vector3,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
/// The page leaves `renderer.setPixelRatio( window.devicePixelRatio )`
/// commented out ("probably too costly for most hardware").
pub const DPR: f64 = 1.0;
pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene_pass: PassNode,
    pub gi_pass: SsgiNode,
    pub composite: RttNode,
    pub traa_node: TraaNode,
    pub render_pipeline: RenderPipeline,
    pub pool: Pool,
    pub balls: ObjectRef,
    pub walls: Vec<ObjectRef>,
    pub light: ObjectRef,
    pub pointer_down: bool,
    light_target: Vector3,
    ray: Ray,
    ray_target: Ray,
    last_move: f64,
    rng: DeterministicRandom,
    timer: Timer,
}

pub fn init() -> App {
    let camera = Rc::new(RefCell::new(PerspectiveCamera::new(
        45.,
        INNER_WIDTH / INNER_HEIGHT,
        0.1,
        100.,
    )));
    let scene = Rc::new(RefCell::new(Scene::new()));
    let mut options = RendererParameters::default();
    options.antialias = false;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 0.5;
    renderer.shadow_map_enabled = true;
    let scene_pass = pass(scene.clone(), camera.clone());
    let mut scene_mrt = mrt(vec![
        ("output", output_property()),
        ("diffuseColor", diffuse_color()),
    ]);
    scene_mrt.set_deferred("normal", || pack_normal_to_rgb(normal_view()));
    scene_mrt.set("velocity", velocity());
    scene_pass.set_mrt(scene_mrt);
    for name in ["diffuseColor", "normal"] {
        scene_pass
            .texture_named(name)
            .set_texture_type(TextureType::UnsignedByte);
    }

    let scene_pass_color = scene_pass.texture_node("output");
    let scene_pass_diffuse = scene_pass.texture_node("diffuseColor");
    let _ = scene_pass.texture_node("depth");
    let _ = scene_pass.texture_node("normal");
    let _ = scene_pass.texture_node("velocity");

    let gi_pass = ssgi(
        &scene_pass.texture(),
        &scene_pass.depth_texture(),
        &scene_pass.texture_named("normal"),
        camera.clone(),
    );
    gi_pass.slice_count.set(vec![2.0]);
    gi_pass.step_count.set(vec![8.0]);

    let ao = gi_pass.ao_node();
    let gi = gi_pass.gi_node();
    let composite_pass = vec4_join(vec![
        scene_pass_color
            .xyz()
            .mul(ao)
            .add(scene_pass_diffuse.xyz().mul(gi)),
        scene_pass_color.w(),
    ]);
    let composite = convert_to_texture(composite_pass);

    let traa_node = traa(
        &composite.texture(),
        &scene_pass.depth_texture(),
        &scene_pass.texture_named("velocity"),
        camera.clone(),
    );
    let mut render_pipeline = RenderPipeline::new();
    traa_node.attach(&mut render_pipeline);
    render_pipeline.output_node = Some(traa_node.node());
    let light = PointLight::new(Color::from_hex(0xffffff), 80., 0.);
    let light_target = Vector3::new(0., HEIGHT / 2., DEPTH / 2.);
    {
        let mut node = light.borrow_mut();
        node.position = light_target;
        node.cast_shadow = true;
        let shadow = node.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(1024., 1024.);
        shadow.radius = 20.;
    }
    scene.borrow().add(&light);
    let mut rng = DeterministicRandom::new();
    // The Inspector creates five list ids before createBalls().
    rng.skip(5);
    let (pool, balls, walls) = rebuild(
        &scene.borrow(),
        &mut camera.borrow_mut(),
        &mut rng,
        INNER_WIDTH / INNER_HEIGHT,
    );
    App {
        renderer,
        scene,
        camera,
        scene_pass,
        gi_pass,
        composite,
        traa_node,
        render_pipeline,
        pool,
        balls,
        walls,
        light,
        pointer_down: false,
        light_target,
        ray: Ray::new(Vector3::ZERO, Vector3::ZERO),
        ray_target: Ray::new(Vector3::ZERO, Vector3::ZERO),
        last_move: f64::NEG_INFINITY,
        rng,
        timer: Timer::new(),
    }
}

fn rebuild(
    scene: &Scene,
    camera: &mut PerspectiveCamera,
    rng: &mut DeterministicRandom,
    aspect: f64,
) -> (Pool, ObjectRef, Vec<ObjectRef>) {
    let width = HEIGHT * aspect;
    let dist = (HEIGHT / 2.) / (45_f64.to_radians() / 2.).tan();
    camera.aspect = aspect;
    camera
        .node
        .borrow_mut()
        .position
        .set(0., HEIGHT / 2., dist + DEPTH / 2.);
    camera.look_at(&Vector3::new(0., HEIGHT / 2., 0.));
    camera.update_projection_matrix();
    camera.update_matrix_world();

    let thickness = 0.5;
    let mut walls = Vec::new();
    for (size, pos, hex) in [
        (
            [width, thickness, DEPTH],
            [0., -thickness / 2., 0.],
            0xeeeeee,
        ),
        (
            [width, thickness, DEPTH],
            [0., HEIGHT + thickness / 2., 0.],
            0xeeeeee,
        ),
        (
            [width, HEIGHT, thickness],
            [0., HEIGHT / 2., -(DEPTH + thickness) / 2.],
            0xeeeeee,
        ),
        (
            [thickness, HEIGHT, DEPTH],
            [-(width + thickness) / 2., HEIGHT / 2., 0.],
            0xff2222,
        ),
        (
            [thickness, HEIGHT, DEPTH],
            [(width + thickness) / 2., HEIGHT / 2., 0.],
            0x22ff22,
        ),
    ] {
        let wall = Mesh::new(
            Rc::new(box_geometry(size[0], size[1], size[2], 1, 1, 1)),
            MeshPhysicalNodeMaterial::physical(Color::from_hex(hex), 0.7, 0.),
        );
        wall.borrow_mut().position.set(pos[0], pos[1], pos[2]);
        wall.borrow_mut().receive_shadow = true;
        scene.add(&wall);
        walls.push(wall);
    }
    let count =
        (width * HEIGHT * DEPTH * 0.4 * 0.6 / (4. / 3. * PI * RADIUS.powi(3))).floor() as usize;
    let balls = InstancedMesh::new(
        Rc::new(sphere_geometry(RADIUS, 32, 16)),
        MeshPhysicalNodeMaterial::physical(Color::from_hex(0xffffff), 0.3, 0.1),
        count,
    );
    let colors = [
        0xff4444, 0x44ff44, 0x4488ff, 0xffaa00, 0xff44ff, 0x44ffff, 0xffff44, 0xff8844, 0x8844ff,
        0x44ff88,
    ];
    let mut bodies = Vec::with_capacity(count);
    {
        let mut obj = balls.borrow_mut();
        obj.cast_shadow = true;
        obj.receive_shadow = true;
        let mesh = obj.payload.instanced_mesh_mut().unwrap();
        for i in 0..count {
            mesh.set_color_at(i, &Color::from_hex(colors[i % colors.len()]));
            bodies.push(Ball {
                position: random_position(width, rng, false),
                ..Default::default()
            });
        }
    }
    scene.add(&balls);
    (Pool::new(width, bodies), balls, walls)
}

fn random_position(width: f64, rng: &mut DeterministicRandom, respawn: bool) -> Vector3 {
    let x = (rng.next() - 0.5) * 2. * (width / 2. - RADIUS - 0.1);
    let y = if respawn {
        HEIGHT - RADIUS - rng.next()
    } else {
        RADIUS + rng.next() * (HEIGHT - 2. * RADIUS)
    };
    let z = (rng.next() - 0.5) * 2. * (DEPTH / 2. - RADIUS - 0.1);
    Vector3::new(x, y, z)
}

/// Pointer coordinates are in normalized device space.
pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let mut raycaster = Raycaster::default();
    raycaster.set_from_camera(&Vector2::new(x, y), &*app.camera.borrow());
    let ray = raycaster.ray;
    app.ray_target = ray;
    app.last_move = three_rs::utils::now_ms();
    if ray.direction.z < 0. {
        app.light_target = ray.at((DEPTH / 2. - ray.origin.z) / ray.direction.z);
    }
}
pub fn animate(app: &mut App) {
    let dt = app.timer.update().get_delta().min(1. / 30.);
    let ease = 1. - (-8. * dt).exp();
    app.ray.origin.lerp(&app.ray_target.origin, ease);
    app.ray.direction.lerp(&app.ray_target.direction, ease);
    app.light
        .borrow_mut()
        .position
        .lerp(&app.light_target, ease);
    if app.pointer_down && !app.pool.balls.is_empty() {
        for _ in 0..5 {
            let index = (app.rng.next() * app.pool.balls.len() as f64) as usize;
            let ball = &mut app.pool.balls[index];
            ball.position = random_position(app.pool.width, &mut app.rng, true);
            ball.velocity = Vector3::ZERO;
            ball.spin = Vector3::ZERO;
        }
    }
    if three_rs::utils::now_ms() - app.last_move < 50. {
        for ball in &mut app.pool.balls {
            let closest = app.ray.closest_point_to_point(&ball.position);
            let distance = ball.position.distance_to(&closest);
            if distance < 1.5 {
                let mut dir = ball.position;
                dir.sub(&closest);
                if dir.length_sq() < 0.001 {
                    dir.set(0., 1., 0.);
                }
                ball.velocity
                    .add_scaled_vector(dir.normalize(), 15. * (1. - distance / 1.5));
            }
        }
    }
    app.pool.advance(dt);
    {
        let mut node = app.balls.borrow_mut();
        let mesh = node.payload.instanced_mesh_mut().unwrap();
        let mut matrix = Matrix4::identity();
        for (i, ball) in app.pool.balls.iter().enumerate() {
            matrix.compose(&ball.position, &ball.rotation, &Vector3::new(1., 1., 1.));
            mesh.set_matrix_at(i, &matrix);
        }
        mesh.compute_bounding_sphere();
    }
    app.render_pipeline.render(&mut app.renderer);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.renderer.set_size(width, height);
    let scene = app.scene.borrow();
    for wall in app.walls.drain(..) {
        scene.remove(&wall);
    }
    scene.remove(&app.balls);
    (app.pool, app.balls, app.walls) = rebuild(
        &scene,
        &mut app.camera.borrow_mut(),
        &mut app.rng,
        width / height,
    );
}
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(
    _app: &mut App,
) -> Option<(&mut OrbitControls, RefMut<'_, PerspectiveCamera>)> {
    None
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_postprocessing_ssgi_ballpool.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
