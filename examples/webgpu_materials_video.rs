//! Port of webgpu_materials_video. The wall shares one decoded texture.
//! The native viewer streams the bundled Sintel trailer through FFmpeg, starting
//! at 3 s like the original play handler. Playback is muted and loops to 0 s.
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::box_geometry;
use three_rs::math::ColorSpace;
use three_rs::testing::DeterministicRandom;
use three_rs::textures::{MinFilter, Texture};
use three_rs::utils::{date_now_ms, now_ms};
use three_rs::{
    Color, DirectionalLight, Mesh, MeshPhongNodeMaterial, ObjectRef, PerspectiveCamera, Renderer,
    RendererParameters, Scene, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const COLS: usize = 20;
const ROWS: usize = 10;
const WIDTH: u32 = 480;
const HEIGHT: u32 = 204;
const BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

struct Movie {
    process: Child,
    start_ms: Option<f64>,
    next: u64,
}

impl Movie {
    fn open(trailer: &std::path::Path) -> std::io::Result<Self> {
        let process = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-stream_loop",
                "-1",
                "-ss",
                "3",
                "-threads",
                "1",
                "-i",
            ])
            .arg(trailer)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-vf",
                "scale=480:204",
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            process,
            start_ms: None,
            next: 0,
        })
    }

    fn update(&mut self, texture: &Texture, ms: f64) -> std::io::Result<()> {
        let origin = self.start_ms.get_or_insert(ms);
        let frame = ((ms - *origin) * 24. / 1000.) as u64;
        if frame < self.next {
            return Ok(());
        }
        // Discard late frames without uploading them. Treat a long pause as
        // a suspended player rather than blocking for minutes on the UI thread.
        let last = frame.min(self.next + 5);
        if last < frame {
            *origin = ms - last as f64 * 1000. / 24.;
        }
        let mut pixels = vec![0; BYTES];
        while self.next <= last {
            self.process
                .stdout
                .as_mut()
                .unwrap()
                .read_exact(&mut pixels)?;
            self.next += 1;
        }
        texture.set_data(pixels);
        Ok(())
    }
}

impl Drop for Movie {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

struct Tile {
    mesh: ObjectRef,
    hue: f64,
    saturation: f64,
    dx: f64,
    dy: f64,
}
pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub texture: Texture,
    pending: Option<std::path::PathBuf>,
    movie: Option<Movie>,
    tiles: Vec<Tile>,
    mouse: (f64, f64),
    pub counter: u32,
}

pub fn init() -> App {
    let mut app = from_frame(vec![0; BYTES]);
    let trailer = three_rs::testing::three_js_dir().join("examples/textures/sintel.mp4");
    three_rs::io::record_stream(&trailer);
    app.pending = Some(trailer);
    app
}

pub fn from_frame(pixels: Vec<u8>) -> App {
    let camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 1., 10000.);
    camera.node.borrow_mut().position.z = 500.;
    let scene = Scene::new();
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 7.);
    light.borrow_mut().position.set(0.5, 1., 1.).normalize();
    scene.add(&light);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let texture = Texture::new(WIDTH, HEIGHT, Some(pixels));
    texture.set_color_space(ColorSpace::Srgb);
    texture.set_generate_mipmaps(false);
    texture.set_min_filter(MinFilter::Linear);
    let (sx, sy) = (WIDTH as f64 / COLS as f64, HEIGHT as f64 / ROWS as f64);
    let mut random = DeterministicRandom::new();
    let mut tiles = Vec::with_capacity(COLS * ROWS);
    for i in 0..COLS {
        for j in 0..ROWS {
            let (x, y) = (i as f64, j as f64);
            let mut geometry = box_geometry(sx, sy, sx, 1, 1, 1);
            let uv = geometry.get_attribute_mut("uv").unwrap();
            for v in 0..uv.count() {
                uv.set_xy(
                    v,
                    (uv.get_x(v) + x) / COLS as f64,
                    (uv.get_y(v) + y) / ROWS as f64,
                );
            }
            let hue = x / COLS as f64;
            let saturation = 1. - y / ROWS as f64;
            let mut mat = MeshPhongNodeMaterial::phong(Color::from_hex(0xffffff));
            mat.map = Some(texture.clone());
            mat.color
                .set_hsl(hue, saturation, 0.5, ColorSpace::LinearSrgb);
            let mesh = Mesh::new(Rc::new(geometry), mat);
            mesh.borrow_mut().position.set(
                (x - COLS as f64 / 2.) * sx,
                (y - ROWS as f64 / 2.) * sy,
                0.,
            );
            scene.add(&mesh);
            tiles.push(Tile {
                mesh,
                hue,
                saturation,
                dx: 0.001 * (0.5 - random.next()),
                dy: 0.001 * (0.5 - random.next()),
            });
        }
    }
    App {
        renderer,
        camera,
        scene,
        texture,
        pending: None,
        movie: None,
        tiles,
        mouse: (0., 0.),
        counter: 1,
    }
}

pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    let (w, h) = app.renderer.size();
    app.mouse = (x - w / 2., (y - h / 2.) * 0.3);
}

pub fn animate(app: &mut App) {
    if let Some(path) = app.pending.take() {
        app.movie = Some(Movie::open(&path).expect("webgpu_materials_video needs ffmpeg on PATH"));
    }
    if let Some(movie) = &mut app.movie {
        movie
            .update(&app.texture, now_ms())
            .expect("decoding the Sintel video frame");
    }
    {
        let p = &mut app.camera.node.borrow_mut().position;
        p.x += (app.mouse.0 - p.x) * 0.05;
        p.y += (-app.mouse.1 - p.y) * 0.05;
    }
    app.camera.look_at(&Vector3::new(0., 0., 0.));
    let time = date_now_ms() * 0.00005;
    for tile in &mut app.tiles {
        let mut mesh = tile.mesh.borrow_mut();
        let h = 360. * (tile.hue + time) % 360. / 360.;
        mesh.payload.material_mut().unwrap().color.set_hsl(
            h,
            tile.saturation,
            0.5,
            ColorSpace::LinearSrgb,
        );
        if app.counter % 1000 > 200 {
            let r = mesh.rotation;
            mesh.set_rotation(r.x + 10. * tile.dx, r.y + 10. * tile.dy, r.z);
            mesh.position.x -= 150. * tile.dx;
            mesh.position.y += 150. * tile.dy;
            mesh.position.z += 300. * tile.dx;
        }
        if app.counter.is_multiple_of(1000) {
            tile.dx = -tile.dx;
            tile.dy = -tile.dy;
        }
    }
    app.counter = app.counter % 1000 + 1;
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(_app: &mut App) -> Option<&mut OrbitControls> {
    None
}

pub fn controls_and_camera(_app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

pub fn tile_position(app: &App, index: usize) -> Vector3 {
    app.tiles[index].mesh.borrow().position
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_materials_video.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
