//! Port of three.js examples/webgpu_mrt_mask.html. Only the blue sphere
//! and the body of the animated model write to the second attachment.
//! The Gaussian pass blurs that mask before the final composite.

use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::GltfLoader;
use three_rs::materials::{render_output, render_output_in_space, ToneMapping};
use three_rs::nodes::display::{gaussian_blur, GaussianBlurNode, GaussianBlurOptions};
use three_rs::nodes::mrt;
use three_rs::nodes::tsl::{float, output_property, screen_uv, vec4};
use three_rs::{
    pass, sphere_geometry, Background, Color, Mesh, MeshBasicNodeMaterial, Object3D, ObjectRef,
    PassNode, PerspectiveCamera, RenderPipeline, Renderer, RendererParameters, Scene, SpotLight,
    Timer, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub spheres: ObjectRef,
    pub body: ObjectRef,
    pub scene_pass: PassNode,
    pub blur_pass: GaussianBlurNode,
    pub render_pipeline: RenderPipeline,
    mixer: AnimationMixer,
    timer: Timer,
}

pub fn init() -> App {
    let three = three_rs::testing::three_js_dir();

    let mut camera = PerspectiveCamera::new(50.0, INNER_WIDTH / INNER_HEIGHT, 0.01, 100.0);
    camera.node.borrow_mut().position.set(1.0, 2.0, 3.0);

    let mut scene = Scene::new();
    // `scene.backgroundNode = screenUV.y.mix( color( 0x66bbff ), color( 0x4466ff ) )`
    scene.background = Some(Background::Node(
        screen_uv()
            .y()
            .mix(Color::from_hex(0x66bbff), Color::from_hex(0x4466ff))
            .mul(0.05),
    ));
    camera.look_at(&Vector3::new(0.0, 1.0, 0.0));

    let timer = Timer::new();

    // lights
    //
    // `light.power = 2000` is `SpotLight`'s setter for
    // `intensity = power / PI`; the division is here.
    let light = SpotLight::new(Color::from_hex(0xffffff), 2000.0 / PI);
    camera.node.add(&light);
    scene.add(&camera.node);

    let gltf = GltfLoader::load(three.join("examples/models/gltf/Michelle.glb"))
        .expect("three-rs: Michelle.glb loads");

    let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));

    // `object.children[ 0 ].children[ 0 ].material`.
    let body = gltf.scene.children()[0].children()[0].clone();
    {
        let mut body = body.borrow_mut();
        let mesh = body
            .mesh_mut()
            .expect("Michelle's first child's child is a mesh");
        let material = mesh.material.as_mut().expect("a mesh material");
        material.mrt_node = Some(mrt(vec![("mask", output_property().add(1.))]));
    }

    let action = mixer.clip_action(&gltf.animations[0], None, None);
    mixer.play(action);

    scene.add(&gltf.scene);

    // portals

    let geometry = Rc::new(sphere_geometry(0.3, 32, 16));
    let spheres = Object3D::default().into_node();
    scene.add(&spheres);
    for (id, color) in [0x0000ff, 0x00ff00, 0xff0000, 0x00ffff]
        .into_iter()
        .enumerate()
    {
        let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(color), 1., 0.);
        if id == 0 {
            material.mrt_node = Some(mrt(vec![("mask", output_property())]));
        }
        let mesh = Mesh::new(geometry.clone(), material);
        let rotation = (id as f64 * 90.).to_radians();
        mesh.borrow_mut()
            .position
            .set(rotation.cos(), 1., rotation.sin());
        spheres.add(&mesh);
    }

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 0.4;

    let mut controls = OrbitControls::new(&mut camera);
    // The canvas the example renders at, standing in for the element's
    // `clientWidth` / `clientHeight`.
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0.0, 1.0, 0.0);
    controls.update(&mut camera, None);

    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    scene_pass.set_mrt(mrt(vec![
        (
            "output",
            render_output_in_space(
                output_property(),
                ToneMapping::None,
                three_rs::ColorSpace::LinearSrgb,
            ),
        ),
        ("mask", vec4(0., 0., 0., 0.)),
    ]));
    let color = scene_pass.texture_node("output");
    // Register the attachment as a pass dependency before handing its
    // texture to the blur. That ensures the mask is drawn on frame one.
    scene_pass.texture_node("mask");
    let blur_pass = gaussian_blur(
        &scene_pass.texture_named("mask"),
        Some(float(1.)),
        20,
        GaussianBlurOptions::default(),
    );
    let mut render_pipeline = RenderPipeline::new();
    render_pipeline.output_color_transform = false;
    render_pipeline.output_node = Some(render_output(
        color.add(blur_pass.node().mul(0.3)),
        ToneMapping::Neutral,
    ));
    App {
        renderer,
        scene,
        camera,
        controls,
        spheres,
        body,
        scene_pass,
        blur_pass,
        render_pipeline,
        mixer,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let delta = app.timer.get_delta();
    app.mixer.update(delta);
    if !app.controls.is_interacting() {
        let mut group = app.spheres.borrow_mut();
        let r = group.rotation;
        group.set_rotation(r.x, r.y + delta * 0.5, r.z);
    }
    app.blur_pass.render(&mut app.renderer);
    app.render_pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

/// The example's controls, for a host that has a pointer. `None` when the
/// page creates none — the signature is the same for every example so the
/// viewer and the browser shell can drive any of them through one call.
pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

/// The controls and the camera at once, which every one of the controls'
/// event handlers needs: the JS holds the camera as `this.object` and Rust
/// cannot, so `pointer_move` and the rest take it as an argument.
///
/// They are two fields of the same `App`, so borrowing both is sound — but
/// only this module can say so; a host holding `&mut App` and calling
/// [`controls`] and then reaching for the camera cannot. Hence the pair.
pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, std::cell::RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}

fn main() {
    // Pin both clocks to zero, as three.js' `test/e2e/deterministic-injection.js`
    // does to the page, so that the frame this writes is the frame the rung
    // grades no matter how long `init()` took.
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_mrt_mask.png".to_string());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
