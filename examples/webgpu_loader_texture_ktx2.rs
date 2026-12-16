//! Three.js WebGPU KTX2 format gallery. Each visible sample has its own
//! viewport and scissor. Label layout follows the page's 13px em sizing.
//! The native viewer uses the pinned Droid font instead of browser CSS.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{Font, FontLoader};
use three_rs::nodes::tsl::texture;
use three_rs::{
    plane_geometry, Color, ColorSpace, Ktx2Loader, Mesh, MeshBasicNodeMaterial, PerspectiveCamera,
    QuadMesh, Renderer, RendererParameters, Scene, Texture,
};
mod labels {
    include!("shared/raster_text.rs");
}

pub const DPR: f64 = 1.;
pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;

const GROUPS: [(&str,&str,&[&str]);3]=[
    ("Uncompressed","Uncompressed formats (rgba8, rgba16, rgba32) load as THREE.DataTexture objects. Lossless, easy to read/write, uncompressed on GPU, optionally compressed over the network.",
        &["rgba8","rgba8_linear","rgba16_linear","rgba32_linear","rgb9e5_linear","r11g11b10_linear"]),
    ("Compressed","Compressed formats (ASTC, BCn, ...) load as THREE.CompressedTexture objects, reducing memory cost. Requires native support on the device GPU: no single compressed format is supported on every device.",
        &["astc4x4","etc1","etc2","bc1","bc3","bc4","bc5","bc7"]),
    ("Universal","Basis Universal textures are specialized intermediate formats supporting fast runtime transcoding into other GPU texture compression formats. After transcoding, universal textures can be used on any device at reduced memory cost.",
        &["etc1s","uastc"]),
];

pub struct Sample {
    pub file: String,
    pub state: String,
    pub scene: Option<Scene>,
    x: i32,
    y: i32,
}

pub struct App {
    pub renderer: Renderer,
    pub samples: Vec<Sample>,
    pub camera: PerspectiveCamera,
    pub scroll: i32,
    font: Font,
    canvas: QuadMesh,
    labels: Option<Texture>,
    width: i32,
    height: i32,
    max_scroll: i32,
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let root = three_rs::testing::three_js_dir().join("examples");
    let font = FontLoader::new()
        .load(root.join("fonts/droid/droid_sans_mono_regular.typeface.json"))
        .unwrap();
    let loader = Ktx2Loader::new().detect_support(&renderer);
    let mut plate = plane_geometry(1., 1., 1, 1);
    let uv = plate.get_attribute_mut("uv").unwrap();
    for i in 0..uv.count() {
        uv.set_y(i, 1. - uv.get_y(i));
    }
    let geometry = Rc::new(plate);
    let mut samples = Vec::new();
    for name in GROUPS.iter().flat_map(|g| g.2) {
        let file = format!("2d_{name}.ktx2");
        let mut sample = Sample {
            file,
            state: "unsupported".into(),
            scene: None,
            x: 0,
            y: 0,
        };
        // Each file loads independently. A BC-only device can still display
        // uncompressed and transcoded formats if ASTC or ETC is unavailable.
        match loader
            .load(root.join("textures/ktx2").join(&sample.file))
            .and_then(|k| k.into_texture())
        {
            Ok(map)
                if renderer
                    .features()
                    .contains(map.format().required_features()) =>
            {
                let mut material = MeshBasicNodeMaterial::new();
                material.color_node = Some(texture(&map));
                let scene = Scene::new();
                scene.add(&Mesh::new(geometry.clone(), material));
                sample.state = format!(
                    "colorSpace: {}",
                    match map.color_space() {
                        ColorSpace::LinearSrgb => "srgb-linear",
                        ColorSpace::Srgb => "srgb",
                        _ => "",
                    }
                );
                sample.scene = Some(scene);
            }
            Err(e) => {
                sample.state = "load failed".into();
                eprintln!("{}: {e}", sample.file);
            }
            _ => {}
        }
        samples.push(sample);
    }
    let camera = PerspectiveCamera::new(50., 1., 1., 10.);
    camera.node.borrow_mut().position.z = 2.;
    let mut app = App {
        renderer,
        samples,
        camera,
        font,
        scroll: 0,
        max_scroll: 0,
        width: INNER_WIDTH as i32,
        height: INNER_HEIGHT as i32,
        labels: None,
        canvas: QuadMesh::new(MeshBasicNodeMaterial::new()),
    };
    layout(&mut app);
    app
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for word in text.split_whitespace() {
        if !row.is_empty() && row.len() + word.len() + 1 > width {
            rows.push(std::mem::take(&mut row));
        }
        if !row.is_empty() {
            row.push(' ');
        }
        row.push_str(word);
    }
    // The page uses text-wrap: pretty. Keep two words on the final line
    // when the previous line can spare one without overflowing the measure.
    if !row.contains(' ') {
        if let Some(prev) = rows.last_mut() {
            if let Some((prefix, last)) = prev.rsplit_once(' ') {
                if last.len() + row.len() < width {
                    row = format!("{last} {row}");
                    *prev = prefix.to_owned();
                }
            }
        }
    }
    rows.push(row);
    rows
}

fn layout(app: &mut App) {
    let w = app.width;
    let h = app.height;
    let cols = ((w - 26) / 252).max(1);
    let line_width = ((w - 26).clamp(8, 650) as f64 / 7.82) as usize;
    let mut headings = Vec::new();
    let mut top = 39;
    let mut index = 0;
    for (title, description, files) in GROUPS {
        let lines = wrap(description, line_width);
        let baseline = top + 47;
        top += 108 + 24 * lines.len() as i32;
        headings.push((baseline, title, lines));
        for i in 0..files.len() as i32 {
            let sample = &mut app.samples[index];
            sample.x = 39 + (i % cols) * 252;
            sample.y = top + (i / cols) * 307;
            index += 1;
        }
        top += ((files.len() as i32 + cols - 1) / cols) * 307 - 13;
    }
    app.max_scroll = (top - h).max(0);
    app.scroll = app.scroll.clamp(0, app.max_scroll);
    let mut bg = vec![255u8; w as usize * h as usize];
    // Approximate the page's CSS card shadow outside each swatch.
    for sample in &app.samples {
        let left = sample.x - 13;
        let top = sample.y - 13 - app.scroll;
        for y in (top - 4).max(0)..(top + 287).min(h) {
            for x in (left - 4).max(0)..(left + 232).min(w) {
                if (left..left + 226).contains(&x) && (top..top + 281).contains(&y) {
                    continue;
                }
                let dx = (left + 1 - x).max(x - left - 226).max(0);
                let dy = (top + 2 - y).max(y - top - 282).max(0);
                let d2 = (dx * dx + dy * dy) as f64;
                bg[(y * w + x) as usize] = 255 - (36. * (-d2 / 8.).exp()) as u8;
            }
        }
    }
    let mut line = |s: &str, x: i32, y: i32, advance: f64, tone: u8| {
        let baseline = y - app.scroll;
        if baseline < -6 || baseline >= h + 26 {
            return;
        }
        labels::label(
            &app.font,
            s,
            (x as f64, baseline),
            advance,
            if advance > 10. { 1. } else { 0.3 },
            w as usize,
            |col, row, fill| {
                if (0..h).contains(&row) {
                    let px = &mut bg[row as usize * w as usize + col];
                    *px = px
                        .saturating_sub(((255 - tone) as f64 * fill) as u8)
                        .max(tone);
                }
            },
        );
    };
    for (y, title, lines) in headings {
        line(title, 13, y, 11.7, 68);
        for (r, s) in lines.iter().enumerate() {
            line(s, 13, y + 38 + 24 * r as i32, 7.82, 68);
        }
    }
    for s in &app.samples {
        line(&format!("file: {}", s.file), s.x, s.y + 223, 6.7, 136);
        line(&s.state, s.x, s.y + 247, 6.7, 136);
    }
    let pixels = bg.into_iter().flat_map(|x| [x, x, x, 255]).collect();
    if let Some(map) = &app.labels {
        if map.size() == (w as u32, h as u32) {
            map.set_data(pixels);
            return;
        }
    }
    let map = Texture::data_rgba8(w as u32, h as u32, pixels);
    map.set_color_space(ColorSpace::Srgb);
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(texture(&map).rgb());
    app.canvas = QuadMesh::new(material);
    app.labels = Some(map);
}

pub fn scroll_by(app: &mut App, pixels: i32) {
    let next = app.scroll.saturating_add(pixels).clamp(0, app.max_scroll);
    if app.scroll != next {
        app.scroll = next;
        layout(app);
    }
}

pub fn animate(app: &mut App) {
    let r = &mut app.renderer;
    r.set_scissor_test(false);
    r.set_viewport(0., 0., app.width as f64, app.height as f64);
    r.set_clear_color(Color::from_hex(0xffffff), 1.);
    r.render_quad(&app.canvas);
    r.set_clear_color(Color::from_hex(0xe0e0e0), 1.);
    r.set_scissor_test(true);
    for sample in &app.samples {
        let y = sample.y - app.scroll;
        if y < 0 || y + 200 > app.height || sample.x + 200 > app.width {
            continue;
        }
        if let Some(scene) = &sample.scene {
            r.set_viewport(sample.x as f64, y as f64, 200., 200.);
            r.set_scissor(sample.x as f64, y as f64, 200., 200.);
            r.render(scene, &mut app.camera);
        }
    }
    r.set_scissor_test(false);
}
pub fn resize(app: &mut App, w: f64, h: f64) {
    app.width = (w as i32).max(1);
    app.height = (h as i32).max(1);
    app.renderer.set_size(app.width as f64, app.height as f64);
    layout(app);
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
        .unwrap_or_else(|| "target/webgpu_loader_texture_ktx2.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
