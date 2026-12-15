//! Port of three.js/examples/webgpu_backdrop_water.html. The surface samples
//! both the opaque color and depth buffers. The refracted tap falls back to
//! the current pixel when the displaced sample is in front of the water.

use std::cell::{RefCell, RefMut};
use std::f64::consts::{PI, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::geometries::{cylinder_geometry, icosahedron_geometry};
use three_rs::loaders::{GltfLoader, TextureLoader};
use three_rs::nodes::display::{
    gaussian_blur, viewport_depth_texture_at, viewport_linear_depth, viewport_shared_texture,
    viewport_shared_texture_at, GaussianBlurNode, GaussianBlurOptions,
};
use three_rs::nodes::node::FnDef;
use three_rs::nodes::tsl::{
    block, call, distance, float, int, linear_depth, linear_depth_of, loop_options, normal_world,
    object_position, position_world, screen_uv, shader_fn, time, to_const, to_var,
    triplanar_texture, vec2, vec2_join, vec3, vec3_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::testing::DeterministicRandom;
use three_rs::textures::Wrapping;
use three_rs::{
    box_geometry, pass, Background, Color, ColorSpace, DirectionalLight, Fog, HemisphereLight,
    Mesh, MeshBasicNodeMaterial, MeshStandardNodeMaterial, Object3D, ObjectRef, PassNode,
    PerspectiveCamera, RenderPipeline, Renderer, RendererParameters, Scene, Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

// The page uses object.id as a wave phase. The pinned JS creates IDs 16..115
// here, before the asynchronous model load. Rust IDs depend on earlier scenes.
const FIRST_ICE_ID: usize = 16;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub floor_position: f64,
    pub floor: ObjectRef,
    pub water: ObjectRef,
    pub objects: ObjectRef,
    pub model: ObjectRef,
    pub mixer: AnimationMixer,
    pub scene_pass: PassNode,
    pub blur_pass: GaussianBlurNode,
    pub render_pipeline: RenderPipeline,
    timer: Timer,
}

/// The two layout functions in addons/tsl/math/voronoiNoise.js share the
/// same feature-point search. Two dimensions visit nine cells, three visit 27.
fn voronoi(volume: bool) -> Rc<FnDef> {
    let ty = if volume { Type::Vec3 } else { Type::Vec2 };
    let hash = shader_fn(None, vec![("p", ty)], ty, move |args| {
        let p = &args[0];
        let dots = if volume {
            vec3_join(vec![
                p.dot(vec3(127.1, 311.7, 74.7)),
                p.dot(vec3(269.5, 183.3, 246.1)),
                p.dot(vec3(113.5, 271.9, 124.6)),
            ])
        } else {
            vec2_join(vec![p.dot(vec2(127.1, 311.7)), p.dot(vec2(269.5, 183.3))])
        };
        dots.sin().mul(18.5453).fract()
    });
    shader_fn(
        None,
        vec![("p", ty), ("time", Type::F32)],
        Type::F32,
        move |args| {
            let n = to_const(None, args[0].floor());
            let f = to_const(None, args[0].fract());
            let min_dist = to_var(None, float(8.));
            let tap = |offset: NodeRef| {
                let cell = to_const(None, offset);
                let o = to_const(None, call(&hash, vec![n.add(cell.clone())]));
                let point = args[1].add(o.mul(TAU)).sin().mul(0.5).add(0.5);
                let r = to_const(None, cell.sub(f.clone()).add(point));
                vec![min_dist.assign(min_dist.min(r.dot(r.clone())))]
            };
            let cells = loop_options("x", Type::I32, int(-1), int(1), "<=", |x| {
                vec![loop_options("y", Type::I32, int(-1), int(1), "<=", |y| {
                    if volume {
                        vec![loop_options("z", Type::I32, int(-1), int(1), "<=", |z| {
                            tap(vec3_join(vec![x.to_float(), y.to_float(), z.to_float()]))
                        })]
                    } else {
                        tap(vec2_join(vec![x.to_float(), y.to_float()]))
                    }
                })]
            });
            block(vec![min_dist.clone(), cells], min_dist)
        },
    )
}

fn water_material(t: NodeRef) -> MeshBasicNodeMaterial {
    let noise = voronoi(false);
    let uv = position_world().xz();
    let intensity =
        call(&noise, vec![uv.mul(6.), t.clone()]).mul(call(&noise, vec![uv.mul(3.), t]));
    let water = intensity
        .mul(1.4)
        .mix(Color::from_hex(0x0487e2), Color::from_hex(0x74ccf4));
    let depth = linear_depth();
    let depth_effect = viewport_linear_depth()
        .sub(depth.clone())
        .remap_clamp(-0.002, 0.04, 0., 1.);
    let refracted = screen_uv().add(vec2_join(vec![float(0.), intensity.mul(0.1)]));
    let offset_depth = linear_depth_of(viewport_depth_texture_at(refracted.clone())).sub(depth);
    let refraction = offset_depth.remap_clamp(0., 0.1, 0., 1.);
    let sample_uv = offset_depth.less_than(0.).select(screen_uv(), refracted);
    let sample = viewport_shared_texture_at(sample_uv).mul(refraction.mix(1., water.clone()));
    MeshBasicNodeMaterial {
        color_node: Some(water),
        backdrop_node: Some(
            depth_effect
                .mix(viewport_shared_texture(), sample)
                .mul(Color::from_hex(0xd3ebf8)),
        ),
        backdrop_alpha_node: Some(refraction.one_minus()),
        transparent: true,
        ..Default::default()
    }
}

fn floating_ice(ice: NodeRef) -> ObjectRef {
    let geometry = Rc::new(icosahedron_geometry(1., 3));
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(ice);
    let objects = Object3D::default().into_node();
    let mut random = DeterministicRandom::new();
    for i in 0..100 {
        let mesh = Mesh::new(geometry.clone(), material.clone());
        // The JS division in y = i / column is fractional, including within a row.
        mesh.borrow_mut()
            .position
            .set(f64::from(i % 10) * 3.5, 0., f64::from(i) / 10. * 3.5);
        mesh.borrow_mut()
            .set_rotation(random.next(), random.next(), random.next());
        objects.add(&mesh);
    }
    objects.borrow_mut().position.set(-15.75, -1., -17.5);
    objects
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 30.);
    camera.node.borrow_mut().position.set(3., 2., 4.);
    camera.look_at(&Vector3::new(0., 1., 0.));
    let mut scene = Scene::new();
    let blue = Color::from_hex(0x0487e2);
    let sky = Color::from_hex(0x74ccf4);
    scene.fog = Some(Fog::new(blue, 7., 25.).into());
    scene.background = Some(Background::Node(
        normal_world().y().mix(blue, Color::from_hex(0x0066ff)),
    ));
    let sun = DirectionalLight::new(Color::from_hex(0xffe499), 5.);
    {
        let mut light = sun.borrow_mut();
        light.position.set(0.5, 3., 0.5);
        light.cast_shadow = true;
        let shadow = light.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(512., 512.);
        shadow.camera.set_near(0.5);
        shadow.camera.set_far(15.);
        shadow.camera.set_bounds(-1.5, 1.5, 1.5, -1.5);
        shadow.bias = -0.001;
    }
    scene.add(&sun);
    scene.add(&HemisphereLight::new(sky, Color::from_hex(0), 1.));
    scene.add(&HemisphereLight::new(Color::from_hex(0x333366), sky, 5.));
    let timer = Timer::new();

    let assets = three_rs::testing::three_js_dir().join("examples");
    let diffuse = TextureLoader::new()
        .load(assets.join("textures/water.jpg"))
        .unwrap();
    diffuse.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
    diffuse.set_color_space(ColorSpace::NoColorSpace);
    let ice = triplanar_texture(&diffuse, None, None, float(1.))
        .add(Color::from_hex(0x0066ff))
        .mul(0.8);
    let objects = floating_ice(ice.clone());
    scene.add(&objects);
    let t = time().mul(0.8);
    let water = Mesh::new(
        Rc::new(box_geometry(50., 0.001, 50., 1, 1, 1)),
        water_material(t.clone()),
    );
    scene.add(&water);

    let fade = normal_world().y().mix(
        distance(position_world().y(), float(0.))
            .one_minus()
            .saturate(),
        0.,
    );
    let noise = call(&voronoi(true), vec![position_world().mul(6.), t]);
    let mut pillar = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    pillar.color_node = Some(fade.mix(ice.clone(), ice.add(noise)));
    let floor = Mesh::new(Rc::new(cylinder_geometry(1.1, 1.1, 10., 32)), pillar);
    floor.borrow_mut().position.y = -5.;
    floor.borrow_mut().receive_shadow = true;
    scene.add(&floor);

    let gltf = GltfLoader::load(assets.join("models/gltf/Michelle.glb")).expect("Michelle.glb");
    let model = gltf.scene.clone();
    model.traverse(&mut |node| {
        let mut object = node.borrow_mut();
        if object.is_mesh() {
            object.cast_shadow = true;
            object.receive_shadow = true;
        }
    });
    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);
    scene.add(&model);

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 10.;
    controls.max_polar_angle = PI * 0.9;
    controls.auto_rotate = true;
    controls.auto_rotate_speed = 1.;
    controls.target.set(0., 0.2, 0.);
    controls.update(&mut camera, None);

    let water_mask = object_position(&camera.node)
        .y()
        .greater_than(screen_uv().y().sub(0.5).mul(camera.near));
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    scene_pass.texture_node("output");
    let depth = scene_pass.linear_depth_node("depth");
    let direction = water_mask.select(depth.remap_clamp(0.3, 0.5, 0., 1.), depth.mul(5.));
    let blur_pass = gaussian_blur(
        &scene_pass.texture(),
        Some(direction),
        4,
        GaussianBlurOptions::default(),
    );
    let vignette = distance(screen_uv(), float(0.5))
        .mul(1.35)
        .saturate()
        .one_minus();
    let image = blur_pass.node();
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_node =
        Some(water_mask.select(image.clone(), image.mul(sky).mul(vignette)));
    App {
        renderer,
        scene,
        camera,
        controls,
        objects,
        floor_position: 0.2,
        floor,
        water,
        model,
        mixer,
        scene_pass,
        blur_pass,
        render_pipeline,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.controls.update(&mut app.camera.borrow_mut(), None);
    let delta = app.timer.get_delta();
    app.floor.borrow_mut().position.y = app.floor_position - 5.;
    app.mixer.update(delta);
    app.model.borrow_mut().position.y = app.floor_position;
    for (index, object) in app.objects.borrow().children.iter().enumerate() {
        let mut object = object.borrow_mut();
        object.position.y = (app.timer.get_elapsed() + (FIRST_ICE_ID + index) as f64).sin() * 0.3;
        let r = object.rotation;
        object.set_rotation(r.x, r.y + delta * 0.3, r.z);
    }
    app.blur_pass.render(&mut app.renderer);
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
        .unwrap_or_else(|| "target/webgpu_backdrop_water.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
