//! Port of three.js/examples/webgpu_centroid_sampling.html. Adjacent faces
//! use opposing UV directions at the boundaries of a four-colour atlas.
//! The same scene is rasterized twice, once per canvas sample count.
//!
//! `cargo run --example webgpu_centroid_sampling -- target/centroid.png --sampling centroid`

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::nodes::tsl::{
    screen_coordinate, screen_size, texture_load, texture_uv, to_varying_with_interpolation, uv,
    vec2_join, vec4, Interpolation,
};
use three_rs::nodes::NodeRef;
use three_rs::renderer::RenderTargetOptions;
use three_rs::testing::DeterministicRandom;
use three_rs::textures::Wrapping;
use three_rs::{
    BufferGeometry, ColorSpace, Mesh, MeshBasicNodeMaterial, MinFilter, ObjectRef,
    PerspectiveCamera, QuadMesh, RenderTarget, Renderer, RendererParameters, Scene, Texture,
    TextureFilter, TextureType,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling {
    Normal,
    Centroid,
    Sample,
    FlatFirst,
    FlatEither,
}

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub faces: Vec<ObjectRef>,
    pub targets: [RenderTarget; 2],
    pub sampling: Sampling,
    atlas: Texture,
    composite: QuadMesh,
}

// Canvas rows start at the top. Texture::new, like CanvasTexture, flips Y
// on upload. CSS "green" is #008000.
fn atlas_texture() -> Texture {
    let mut pixels = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16 {
        for x in 0..16 {
            let rgb = match (x < 8, y < 8) {
                (true, true) => [255, 0, 0],
                (false, true) => [0, 128, 0],
                (true, false) => [0, 0, 255],
                (false, false) => [255, 255, 0],
            };
            pixels.extend(rgb);
            pixels.push(255);
        }
    }
    let map = Texture::new(16, 16, Some(pixels));
    map.set_color_space(ColorSpace::Srgb);
    map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat);
    map.set_mag_filter(TextureFilter::Nearest);
    map.set_min_filter(MinFilter::Nearest);
    map
}

fn face_geometry(face: usize) -> BufferGeometry {
    const UVS: [[f32; 8]; 4] = [
        [0., 1., 0.5, 1., 0.5, 0.5, 0., 0.5],
        [1., 1., 0.5, 1., 0.5, 0.5, 1., 0.5],
        [0., 0., 0.5, 0., 0.5, 0.5, 0., 0.5],
        [1., 0., 0.5, 0., 0.5, 0.5, 1., 0.5],
    ];
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute(
        "position",
        BufferAttribute::new(vec![-1., -1., 0., 1., -1., 0., 1., 1., 0., -1., 1., 0.], 3),
    );
    geometry.set_index(&[0, 1, 2, 2, 3, 0]);
    geometry.set_attribute("uv", BufferAttribute::new(UVS[face].to_vec(), 2));
    geometry
}

fn color_node(map: &Texture, mode: Sampling) -> NodeRef {
    let interpolation = match mode {
        Sampling::Normal => return texture_uv(map, uv()).rgb(),
        Sampling::Centroid => Interpolation::PerspectiveCentroid,
        Sampling::Sample => Interpolation::PerspectiveSample,
        Sampling::FlatFirst => Interpolation::FlatFirst,
        Sampling::FlatEither => Interpolation::FlatEither,
    };
    let test_uv = to_varying_with_interpolation(Some("testUV"), uv(), interpolation);
    texture_uv(map, test_uv).rgb()
}

/// The inspector's sampling selector changes the varying, keeping the
/// existing geometry, atlas, camera and both canvas attachments.
pub fn set_sampling(app: &mut App, mode: Sampling) {
    if mode == app.sampling {
        return;
    }
    let color = color_node(&app.atlas, mode);
    for face in &app.faces {
        let mut object = face.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        material.color_node = Some(color.clone());
        material.set_needs_update();
    }
    app.sampling = mode;
}

const HEADER: usize = 24;
const LABEL_WIDTH: usize = 192;

// The two HTML captions survive the upstream test's clean-page step. Use
// a small monospaced stroke alphabet so labels work without a system font.
fn glyph(letter: u8) -> &'static [&'static [(u8, u8)]] {
    match letter {
        b'a' => &[
            &[(1, 4), (3, 3), (5, 3), (6, 4), (6, 9)],
            &[(6, 5), (2, 6), (1, 7), (1, 8), (2, 9), (4, 9), (6, 8)],
        ],
        b'b' => &[
            &[(1, 0), (1, 9)],
            &[
                (1, 4),
                (3, 3),
                (5, 3),
                (6, 5),
                (6, 7),
                (5, 9),
                (3, 9),
                (1, 8),
            ],
        ],
        b'd' => &[
            &[(6, 0), (6, 9)],
            &[
                (6, 4),
                (4, 3),
                (2, 3),
                (1, 5),
                (1, 7),
                (2, 9),
                (4, 9),
                (6, 8),
            ],
        ],
        b'e' => &[&[
            (1, 6),
            (6, 6),
            (6, 5),
            (5, 3),
            (3, 3),
            (1, 5),
            (1, 7),
            (3, 9),
            (5, 9),
            (6, 8),
        ]],
        b'g' => &[
            &[(6, 3), (6, 10), (5, 12), (2, 12), (1, 11)],
            &[
                (6, 4),
                (4, 3),
                (2, 3),
                (1, 5),
                (1, 7),
                (2, 9),
                (4, 9),
                (6, 8),
            ],
        ],
        b'i' => &[
            &[(1, 3), (4, 3), (4, 9)],
            &[(1, 9), (6, 9)],
            &[(4, 0), (4, 1)],
        ],
        b'l' => &[&[(1, 0), (4, 0), (4, 8), (5, 9), (6, 9)]],
        b'n' => &[&[(1, 9), (1, 3)], &[(1, 5), (3, 3), (5, 3), (6, 4), (6, 9)]],
        b's' => &[&[
            (6, 4),
            (5, 3),
            (2, 3),
            (1, 4),
            (2, 5),
            (5, 6),
            (6, 7),
            (6, 8),
            (5, 9),
            (2, 9),
            (1, 8),
        ]],
        b't' => &[&[(3, 1), (3, 8), (4, 9), (6, 9)], &[(1, 3), (6, 3)]],
        _ => &[],
    }
}

fn caption(text: &str) -> Texture {
    let mut data = vec![0; LABEL_WIDTH * HEADER * 4];
    let advance = 13.0 * 0.6;
    let start = (LABEL_WIDTH as f64 - advance * text.len() as f64) / 2.;
    for (i, letter) in text.bytes().enumerate() {
        let origin = start + i as f64 * advance;
        for stroke in glyph(letter) {
            for line in stroke.windows(2) {
                let (x, y) = (line[0].0 as f64, line[0].1 as f64);
                let (dx, dy) = (line[1].0 as f64 - x, line[1].1 as f64 - y);
                for row in 5..20 {
                    for col in origin as usize..(origin as usize + 9).min(LABEL_WIDTH) {
                        let px = col as f64 + 0.5 - origin - x;
                        let py = row as f64 - 6. - y;
                        let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                        let dist = (px - t * dx).hypot(py - t * dy);
                        let ink = ((1.15 - dist).clamp(0., 1.) * 255.) as u8;
                        let k = (row * LABEL_WIDTH + col) * 4;
                        let tone = data[k].max(ink);
                        data[k..k + 4].copy_from_slice(&[tone, tone, tone, 255]);
                    }
                }
            }
        }
    }
    let map = Texture::data_rgba8(LABEL_WIDTH as u32, HEADER as u32, data);
    map.set_color_space(ColorSpace::Srgb);
    map
}

// Each canvas has its own full-height projection. The CSS line box sits
// above it and overflow is clipped at the bottom and right of the window.
fn composite(targets: &[RenderTarget; 2]) -> QuadMesh {
    let pixel = screen_coordinate().floor();
    let half = screen_size().x().div(2.).floor();
    let right = pixel.x().greater_than(half.clone());
    let x = right.select(pixel.x().sub(half.clone()).sub(1.), pixel.x());
    let local = vec2_join(vec![
        x.min(half.sub(1.).max(0.)),
        pixel.y().sub(HEADER as f64).max(0.),
    ]);
    let canvases = right.select(
        texture_load(&targets[1].texture(), local.clone()),
        texture_load(&targets[0].texture(), local),
    );
    let title_pos = vec2_join(vec![
        x.sub(half.div(2.).floor())
            .add((LABEL_WIDTH / 2) as f64)
            .clamp(0., (LABEL_WIDTH - 1) as f64),
        pixel.y().min((HEADER - 1) as f64),
    ]);
    let labels = right.select(
        texture_load(&caption("antialiasing enabled"), title_pos.clone()),
        texture_load(&caption("antialiasing disabled"), title_pos),
    );
    let panel = pixel.y().less_than(HEADER as f64).select(labels, canvases);
    let mut material = MeshBasicNodeMaterial::new();
    // Retain the resolve's fractional alpha through the final sRGB transform.
    material.fragment_node = Some(pixel.x().equal(half).select(vec4(0., 0., 0., 1.), panel));
    QuadMesh::new(material)
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.info_mut().auto_reset = false;
    let camera = PerspectiveCamera::new(60., (INNER_WIDTH / 2.) / INNER_HEIGHT, 1., 2100.);
    camera.node.borrow_mut().position.z = 50.;
    let scene = Scene::new();
    let atlas = atlas_texture();
    let sampling = Sampling::Normal;
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(color_node(&atlas, sampling));
    let mut random = DeterministicRandom::new();
    let mut faces = Vec::with_capacity(100);
    for x in -5..5 {
        for y in -5..5 {
            let geometry = face_geometry((random.next() * 4.) as usize);
            let mesh = Mesh::new(Rc::new(geometry), material.clone());
            mesh.borrow_mut()
                .position
                .set(f64::from(x * 2), f64::from(y * 2), 0.);
            scene.add(&mesh);
            faces.push(mesh);
        }
    }
    let targets = [1, 4].map(|samples| {
        let mut options = RenderTargetOptions::default();
        options.texture_type = TextureType::HalfFloat;
        options.samples = samples;
        RenderTarget::new_with_options((INNER_WIDTH / 2.) as u32, INNER_HEIGHT as u32, options)
            .unwrap()
    });
    let composite = composite(&targets);
    App {
        renderer,
        camera,
        scene,
        faces,
        targets,
        sampling,
        atlas,
        composite,
    }
}

pub fn animate(app: &mut App) {
    app.renderer.info_mut().reset();
    for target in &app.targets {
        app.renderer.set_render_target(Some(target.clone()));
        app.renderer.render(&app.scene, &mut app.camera);
    }
    app.renderer.set_render_target(None);
    app.renderer.render_quad(&app.composite);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let width = width.max(1.);
    let height = height.max(1.);
    app.renderer.set_size(width, height);
    app.camera.aspect = (width / 2.) / height;
    app.camera.update_projection_matrix();
    for target in &app.targets {
        target.set_size(((width / 2.) as u32).max(1), height as u32);
    }
}

pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    const USAGE: &str = "webgpu_centroid_sampling [output.png] [--sampling normal|centroid|sample|flat-first|flat-either]";
    let mut args = std::env::args().skip(1);
    let mut output = None;
    let mut sampling = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return;
            }
            "--sampling" if sampling.is_none() => {
                sampling = Some(match args.next().as_deref() {
                    Some("normal") => Sampling::Normal,
                    Some("centroid") => Sampling::Centroid,
                    Some("sample") => Sampling::Sample,
                    Some("flat-first") => Sampling::FlatFirst,
                    Some("flat-either") => Sampling::FlatEither,
                    _ => {
                        eprintln!("Invalid or missing sampling mode. Usage: {USAGE}");
                        std::process::exit(2);
                    }
                });
            }
            path if !path.starts_with('-') && output.is_none() => output = Some(arg),
            _ => {
                eprintln!("Unexpected argument {arg}. Usage: {USAGE}");
                std::process::exit(2);
            }
        }
    }
    let path = output.unwrap_or_else(|| "target/webgpu_centroid_sampling.png".to_owned());
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    set_sampling(&mut app, sampling.unwrap_or(Sampling::Normal));
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
