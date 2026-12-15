//! Port of three.js/examples/webgpu_hdr.html. The brush and afterimage are
//! half-float linear targets. The native viewer presents an SDR preview.
//! An HDR-aware host can consume the unclipped composite at history.target().
use std::{cell::RefCell, rc::Rc};
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{Font, FontLoader};
use three_rs::materials::Blending;
use three_rs::nodes::display::{after_image, AfterImageNode};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{length, mix, texture_uv, uniform_settable, uv, vec3s};
use three_rs::nodes::Type;
use three_rs::{
    pass, plane_geometry, Color, Mesh, MeshBasicNodeMaterial, ObjectRef, OrthographicCamera,
    PerspectiveCamera, RenderPipeline, Renderer, RendererParameters, Scene, Texture,
};

mod labels {
    include!("shared/raster_text.rs");
}

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<OrthographicCamera>>,
    pub brush: ObjectRef,
    // Texture update hooks hold a weak reference to this pass.
    pub scene_pass: three_rs::PassNode,
    pub history: AfterImageNode,
    pub pipeline: RenderPipeline,
    pub intensity: SettableValue,
    pub hardness: SettableValue,
    pub radius: SettableValue,
    pub decay: SettableValue,
    pub show_highlights: bool,
    font: Font,
}

fn warning(font: &Font, w: usize, h: usize) -> Texture {
    let lines = [
        "This viewer uses an SDR surface.",
        "Bright areas can look solid white.",
        "",
        "Press H to see the brush highlights.",
        "Move the pointer to paint a trail.",
        "Press H again for the original exposure.",
    ];
    let mut pixels = vec![0u8; w * h * 4];
    let margin = w.saturating_sub(400) / 2;
    for y in 55..166.min(h) {
        for x in margin..w - margin {
            pixels[(y * w + x) * 4 + 3] = 255;
        }
    }
    for (i, s) in lines.iter().enumerate() {
        let advance = 6.62_f64.min(w as f64 / (s.len() + 1) as f64);
        labels::label(
            font,
            s,
            (
                (w as f64 - s.len() as f64 * advance) * 0.5,
                82 + 13 * i as i32,
            ),
            advance,
            0.2,
            w,
            |x, y, coverage| {
                if (0..h as i32).contains(&y) {
                    let p = (y as usize * w + x) * 4;
                    let v = pixels[p].saturating_add((coverage * 255.) as u8);
                    pixels[p..p + 3].fill(v);
                }
            },
        );
    }
    Texture::data_rgba8(w as u32, h as u32, pixels)
}

fn preview(
    history: &AfterImageNode,
    font: &Font,
    w: usize,
    h: usize,
    highlights: bool,
) -> RenderPipeline {
    let mut pipeline = RenderPipeline::new();
    if highlights {
        // Scale the preview only. Keep the full linear value in history.
        pipeline.output_node = Some(history.node().rgb().sub(1.).max(0.).mul(0.25));
        return pipeline;
    }
    let message = texture_uv(&warning(font, w, h), uv());
    pipeline.output_node = Some(mix(history.node().rgb(), message.rgb(), message.w()));
    pipeline
}

pub fn init() -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let camera = Rc::new(RefCell::new(OrthographicCamera::new(
        0.,
        INNER_WIDTH,
        INNER_HEIGHT,
        0.,
        1.,
        2.,
    )));
    camera.borrow_mut().object.position.z = 1.;
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0xffffff));
    let (energy, intensity) = uniform_settable(Type::F32, vec![4.]);
    let (hard, hardness) = uniform_settable(Type::F32, vec![0.4]);
    let (size, radius) = uniform_settable(Type::F32, vec![0.5]);
    let (damp, decay) = uniform_settable(Type::F32, vec![0.985]);
    let a = length(uv().sub(0.5))
        .div(size)
        .clamp(0., 1.)
        .one_minus()
        .pow(hard.mul(8.).add(1.));
    let mut material = MeshBasicNodeMaterial::new();
    material.transparent = true;
    material.depth_test = false;
    material.depth_write = false;
    material.blending = Blending::Additive;
    material.color_node = Some(vec3s(1.).mul(energy).mul(a.clone()));
    material.opacity_node = Some(a);
    let brush = Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material);
    brush.borrow_mut().scale.set(300., 300., 1.);
    scene.add(&brush);
    let scene_pass = pass(Rc::new(RefCell::new(scene)), camera.clone());
    let history = after_image(&scene_pass.texture(), damp);
    let font = FontLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/fonts/droid/droid_sans_mono_regular.typeface.json"),
        )
        .unwrap();
    let pipeline = preview(
        &history,
        &font,
        INNER_WIDTH as usize,
        INNER_HEIGHT as usize,
        false,
    );
    App {
        renderer,
        camera,
        brush,
        scene_pass,
        history,
        pipeline,
        intensity,
        hardness,
        radius,
        decay,
        show_highlights: false,
        font,
    }
}

pub fn toggle_highlights(app: &mut App) {
    app.show_highlights = !app.show_highlights;
    let (w, h) = app.renderer.drawing_buffer_size();
    app.pipeline = preview(
        &app.history,
        &app.font,
        w as usize,
        h as usize,
        app.show_highlights,
    );
}

pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    app.brush
        .borrow_mut()
        .position
        .set(x, app.camera.borrow().top - y, 0.);
}
pub fn animate(app: &mut App) {
    app.history.render(&mut app.renderer);
    app.pipeline.render(&mut app.renderer);
}
pub fn resize(app: &mut App, w: f64, h: f64) {
    app.renderer.set_size(w, h);
    let mut camera = app.camera.borrow_mut();
    camera.right = w;
    camera.top = h;
    camera.update_projection_matrix();
    app.pipeline = preview(
        &app.history,
        &app.font,
        w as usize,
        h as usize,
        app.show_highlights,
    );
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
        .unwrap_or_else(|| "target/webgpu_hdr.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
