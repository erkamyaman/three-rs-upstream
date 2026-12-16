//! webgpu_lensflares. Composite five ghosts per source in linear light.
//! Instead of drawing a temporary magenta quad into the scene and restoring
//! it, sample the resolved depth at the same nine positions in its 16 px box.
use std::{cell::RefCell, rc::Rc};
use three_rs::addons::controls::{FlyControls, OrbitControls};
use three_rs::geometries::box_geometry;
use three_rs::nodes::{
    node::SettableValue,
    tsl::{float, screen_uv, texture_uv, uniform_settable, vec2, vec3, vec4_join},
    Type,
};
use three_rs::testing::DeterministicRandom;
use three_rs::{
    pass, Color, ColorSpace, DirectionalLight, Fog, Mesh, MeshPhongNodeMaterial, ObjectRef,
    PassNode, PerspectiveCamera, PointLight, RenderPipeline, Renderer, RendererParameters, Scene,
    TextureLoader, Timer,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: FlyControls,
    pub lights: Vec<ObjectRef>,
    pub enabled: bool,
    pub scene: Rc<RefCell<Scene>>,
    pub scene_pass: PassNode,
    sources: Vec<SettableValue>,
    viewport: SettableValue,
    timer: Timer,
    pipeline: RenderPipeline,
}

fn hsl(h: f64, s: f64, l: f64, cs: ColorSpace) -> Color {
    let mut c = Color::from_hex(0xffffff);
    c.set_hsl(h, s, l, cs);
    c
}
pub fn init() -> App {
    let camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 15000.);
    camera.node.borrow_mut().position.z = 250.;
    let mut scene = Scene::new();
    let sky = hsl(0.51, 0.4, 0.01, ColorSpace::Srgb);
    scene.set_background(sky);
    scene.fog = Some(Fog::new(sky, 3500., 15000.).into());
    let geometry = Rc::new(box_geometry(250., 250., 250., 1, 1, 1));
    let mut mat = MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
    mat.specular = Color::from_hex(0xffffff);
    mat.shininess = 50.;
    let mut rng = DeterministicRandom::new();
    for _ in 0..3000 {
        let mesh = Mesh::new(geometry.clone(), mat.clone());
        {
            let mut obj = mesh.borrow_mut();
            let mut coord = || 8000. * (2. * rng.next() - 1.);
            obj.position.set(coord(), coord(), coord());
            let mut angle = || rng.next() * std::f64::consts::PI;
            obj.set_rotation(angle(), angle(), angle());
            obj.matrix_auto_update = false;
            obj.update_matrix();
        }
        scene.add(&mesh);
    }
    let sun = DirectionalLight::new(hsl(0.1, 0.7, 0.5, ColorSpace::LinearSrgb), 0.15);
    sun.borrow_mut().position.set(0., -1., 0.);
    scene.add(&sun);
    let root = three_rs::testing::three_js_dir().join("examples/textures/lensflare");
    let mut lights = Vec::new();
    let mut tints = Vec::new();
    for (h, s, l, x, y) in [
        (0.55, 0.95, 0.6, 5000., 0.),
        (0.1, 0.85, 0.65, 0., 0.),
        (0.995, 0.5, 0.95, 5000., 5000.),
    ] {
        let mut tint = hsl(h, s, l, ColorSpace::LinearSrgb);
        let light = PointLight::new(tint, 1.5, 2000.);
        light.borrow_mut().position.set(x, y, -1000.);
        light.borrow_mut().light_mut().unwrap().decay = 0.;
        scene.add(&light);
        lights.push(light);
        tint.convert_srgb_to_linear();
        tints.push(tint);
    }
    let textures = [0, 3].map(|i| {
        let tex = TextureLoader::new()
            .load(root.join(format!("lensflare{i}.png")))
            .unwrap();
        tex.set_color_space(ColorSpace::Srgb);
        tex.set_flip_y(false);
        tex
    });
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let scene_pass = pass(scene.clone(), camera.clone());
    let mut rgb = scene_pass.texture_node("output").rgb();
    let mut sources = Vec::new();
    let (size, viewport) = uniform_settable(Type::Vec2, vec![INNER_WIDTH, INNER_HEIGHT]);
    for c in tints {
        let (pos, source) = uniform_settable(Type::Vec4, vec![0.; 4]);
        sources.push(source);
        let mut visible = float(0.);
        for dy in [-6., 0., 6.] {
            for dx in [-6., 0., 6.] {
                let tap = pos.xy().add(vec2(dx, dy).div(size.clone()));
                let depth = scene_pass.depth_texture_node_at(tap);
                visible = visible.add(pos.z().less_than_equal(depth).select(1., 0.));
            }
        }
        let fraction = visible.div(9.);
        // The marker is magenta. Three multiplies its average red and blue
        // components and the inverse of its green component.
        let alpha = fraction.mul(fraction.clone()).mul(pos.w());
        for (id, diameter, distance) in [
            (0, 700., 0.),
            (1, 60., 0.6),
            (1, 70., 0.7),
            (1, 120., 0.9),
            (1, 70., 1.),
        ] {
            let center = pos
                .xy()
                .sub(0.5)
                .mul(vec2(1. - 2. * distance, 1. + 2. * distance))
                .add(0.5);
            let uv = screen_uv()
                .sub(center)
                .mul(size.clone())
                .div(diameter)
                .add(0.5);
            let inside = uv
                .x()
                .min(uv.y())
                .greater_than_equal(0.)
                .and(uv.x().max(uv.y()).less_than_equal(1.));
            let texel = texture_uv(&textures[id], uv);
            let tint = if id == 0 {
                vec3(c.r, c.g, c.b)
            } else {
                vec3(1., 1., 1.)
            };
            let light = texel.rgb().mul(tint).mul(texel.a()).mul(alpha.clone());
            rgb = rgb.add(inside.select(light, vec3(0., 0., 0.)));
        }
    }
    let mut pipeline = RenderPipeline::new();
    pipeline.output_node = Some(vec4_join(vec![rgb, float(1.)]));
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut controls = FlyControls::new();
    controls.movement_speed = 2500.;
    controls.roll_speed = std::f64::consts::PI / 6.;
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        camera,
        controls,
        lights,
        scene,
        scene_pass,
        sources,
        viewport,
        timer: Timer::new(),
        pipeline,
        enabled: true,
    }
}
pub fn animate(app: &mut App) {
    let (w, h) = app.renderer.size();
    let mut cam = app.camera.borrow_mut();
    app.timer.update();
    app.controls.update(&cam.node, app.timer.get_delta());
    cam.update_matrix_world();
    for (light, input) in app.lights.iter().zip(&app.sources) {
        let mut p = light.borrow().position;
        p.project(&*cam);
        let (x, y) = (0.5 + 0.5 * p.x, 0.5 - 0.5 * p.y);
        let within = app.enabled
            && (0.0..=1.).contains(&p.z)
            && x * w >= 8.
            && (1. - x) * w >= 8.
            && y * h >= 8.
            && (1. - y) * h >= 8.;
        input.set(if within {
            vec![x, y, p.z, 1.]
        } else {
            vec![0.; 4]
        });
    }
    drop(cam);
    app.pipeline.render(&mut app.renderer);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut cam = app.camera.borrow_mut();
    cam.aspect = width / height;
    cam.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
    app.viewport.set(vec![width, height]);
}
pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_lensflares.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
