//! Port of webgpu_rendertarget_2d-array_3d.html. The quad in the page
//! transfers the same red channel to two textures. Copy array layers directly
//! on the GPU, sampling one target as an array and the other as a 3-D texture.
mod raster {
    include!("shared/raster_text.rs");
}
use std::{
    io::{Cursor, Read},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::core::BufferAttribute;
use three_rs::loaders::{FileData, FileLoader, FontLoader, ResponseType};
use three_rs::materials::Side;
use three_rs::nodes::{
    tsl::{
        attribute, distance, screen_uv, smoothstep, texture, texture_3d_sampled, texture_array,
        vec2, vec3, vec4_join,
    },
    Type,
};
use three_rs::textures::{Data3DTexture, MinFilter, Texture, TextureFilter};
use three_rs::{
    Background, BufferGeometry, Color, Mesh, MeshBasicNodeMaterial, PerspectiveCamera, QuadMesh,
    Renderer, RendererParameters, Scene, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const N: u32 = 109;
const SIDE: u32 = 256;
const STRIDE: usize = (SIDE * SIDE) as usize;
pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    views: [Scene; 4],
    src: Texture,
    array: Texture,
    volume: Data3DTexture,
    pub layers: u32,
    last: f64,
    resident: bool,
    labels: QuadMesh,
}

fn voxels() -> Vec<u8> {
    let path = three_rs::testing::three_js_dir().join("examples/textures/3d/head256x256x109.zip");
    let data = FileLoader::new()
        .set_response_type(ResponseType::ArrayBuffer)
        .load(path)
        .unwrap();
    let FileData::ArrayBuffer(bytes) = data.as_ref() else {
        panic!("expected an array buffer")
    };
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let file = zip.by_name("head256x256x109").unwrap();
    const SIZE: usize = 256 * 256 * 109;
    let mut voxels = Vec::with_capacity(SIZE);
    file.take(SIZE as u64 + 1).read_to_end(&mut voxels).unwrap();
    assert_eq!(voxels.len(), SIZE);
    voxels
}
fn array(data: Vec<u8>) -> Texture {
    let t = Texture::data_array_r8(SIDE, SIDE, N, data);
    t.set_min_filter(MinFilter::Linear);
    t.set_mag_filter(TextureFilter::Linear);
    t
}
fn volume(data: Vec<u8>) -> Data3DTexture {
    let t = Data3DTexture::new(data, SIDE, SIDE, N, wgpu::TextureFormat::R8Unorm);
    t.set_min_filter(MinFilter::Linear);
    t.set_mag_filter(TextureFilter::Linear);
    t.set_needs_update();
    t
}

fn slices(is_array: bool) -> BufferGeometry {
    let mut p = Vec::new();
    let mut uvw = Vec::new();
    let mut idx = Vec::new();
    for i in 0..N {
        let depth = i as f64 / (N - 1) as f64;
        let z = 5.45 * (depth - 0.5);
        for (x, y) in [(-1., 1.), (1., 1.), (-1., -1.), (1., -1.)] {
            p.extend([5. * x, 5. * y, z as f32]);
            uvw.extend([
                0.5 + 0.5 * x,
                0.5 - 0.5 * y,
                if is_array { i as f32 } else { depth as f32 },
            ]);
        }
        idx.extend([0, 2, 1, 2, 3, 1].map(|v| i * 4 + v));
    }
    let mut geo = BufferGeometry::new();
    geo.set_attribute("position", BufferAttribute::new(p, 3));
    geo.set_attribute("uvw", BufferAttribute::new(uvw, 3));
    geo.set_index(&idx);
    geo
}

fn labels(w: usize, h: usize) -> QuadMesh {
    let font = FontLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/fonts/droid/droid_sans_mono_regular.typeface.json"),
        )
        .unwrap();
    let mut pixels = vec![0u8; w * h * 4];
    for (i, text) in [
        "DataArrayTexture",
        "Data3DTexture",
        "RenderTargetArray",
        "RenderTarget3D",
    ]
    .iter()
    .enumerate()
    {
        let left = (w as f64 * 0.02) as usize + (i % 2) * w / 2;
        let bottom = (h - h * i.div_euclid(2) / 2).saturating_sub(h / 50);
        for y in bottom.saturating_sub(26)..bottom {
            for x in left..(left + text.len() * 8 + 20).min(w) {
                pixels[(y * w + x) * 4 + 3] = 178;
            }
        }
        raster::label(
            &font,
            text,
            ((left + 10) as f64, bottom as i32 - 8),
            8.,
            0.,
            w,
            |x, y, f| {
                if y >= 0 && (y as usize) < h {
                    let offset = (y as usize * w + x) * 4;
                    let c = pixels[offset].saturating_add((255. * f).round() as u8);
                    pixels[offset..offset + 4].copy_from_slice(&[c, c, c, 178u8.saturating_add(c)]);
                }
            },
        );
    }
    let mut m = MeshBasicNodeMaterial::new();
    m.transparent = true;
    m.depth_test = false;
    m.depth_write = false;
    let canvas = Texture::new(w as u32, h as u32, Some(pixels));
    canvas.set_flip_y(false);
    canvas.set_generate_mipmaps(false);
    m.color_node = Some(texture(&canvas));
    QuadMesh::new(m)
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.auto_clear = false;
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(-7., 0., 10.);
    camera.look_at(&Vector3::new(0., 0., 0.));
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 1.;
    controls.max_distance = 20.;
    controls.min_azimuth_angle = -std::f64::consts::FRAC_PI_3;
    controls.max_azimuth_angle = std::f64::consts::FRAC_PI_3;
    controls.min_polar_angle = std::f64::consts::FRAC_PI_4;
    controls.max_polar_angle = std::f64::consts::PI / 1.25;
    controls.enable_damping = true;
    let pixels = voxels();
    // The first copy runs immediately. Later layers arrive at 50 ms intervals.
    let mut first = vec![0; pixels.len()];
    first[..STRIDE].copy_from_slice(&pixels[..STRIDE]);
    let src = array(pixels.clone());
    let src3 = volume(pixels);
    let dst = array(first.clone());
    let dst3 = volume(first);
    let geometry = [Rc::new(slices(true)), Rc::new(slices(false))];
    let views = std::array::from_fn(|i| {
        let mut scene = Scene::new();
        let target = i >= 2;
        let center = vec2(
            if i % 2 == 0 { 0.25 } else { 0.75 },
            if target { 0.75 } else { 0.25 },
        );
        let d = smoothstep(0., 0.2, distance(screen_uv().flip_y(), center))
            .pow(0.3)
            .mul(0.1);
        let c = Color::from_hex(if target { 0x212121 } else { 0x616161 });
        scene.background = Some(Background::Node(vec3(c.r, c.g, c.b).sub(d)));
        let uvw = attribute("uvw", Type::Vec3);
        let z = uvw.z();
        let r = if i % 2 == 0 {
            texture_array(if target { &dst } else { &src }, uvw.xy(), z.clone()).x()
        } else {
            texture_3d_sampled(if target { &dst3 } else { &src3 })
                .sample(uvw)
                .x()
        };
        let luminance = if target {
            r.clone()
        } else {
            let f = if i % 2 == 0 { z.div(N as f64) } else { z };
            r.mul(f.mul(r.clone()))
        };
        let alpha = if target { r } else { r.mul(0.25) };
        let mut material = MeshBasicNodeMaterial::new();
        material.side = Side::Double;
        material.transparent = true;
        material.output_node = Some(vec4_join(vec![vec3(1., 1., 1.).mul(luminance), alpha]));
        scene.add(&Mesh::new(geometry[i % 2].clone(), material));
        scene
    });
    App {
        renderer,
        camera,
        controls,
        views,
        src,
        array: dst,
        volume: dst3,
        layers: 1,
        resident: false,
        last: three_rs::utils::now_ms(),
        labels: labels(800, 500),
    }
}

fn transfer(app: &mut App, steps: u32) {
    if steps == 0 {
        return;
    }
    let source = app.src.with_gpu(Clone::clone);
    let destinations = [
        app.array.with_gpu(Clone::clone),
        app.volume.with_gpu(Clone::clone),
    ];
    let mut encoder = app
        .renderer
        .device()
        .create_command_encoder(&Default::default());
    // Copy one layer at a time. On Metal a multi-layer D2 array to D3
    // copy can update the array correctly while leaving volume slices stale.
    for _ in 0..steps.min(N) {
        let origin = wgpu::Origin3d {
            x: 0,
            y: 0,
            z: app.layers,
        };
        let size = wgpu::Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: 1,
        };
        let mut src = source.as_image_copy();
        src.origin = origin;
        for target in &destinations {
            let mut dst = target.as_image_copy();
            dst.origin = origin;
            encoder.copy_texture_to_texture(src, dst, size);
        }
        app.layers = (app.layers + 1) % N;
    }
    app.renderer.queue().submit([encoder.finish()]);
}
pub fn animate(app: &mut App) {
    let now = three_rs::utils::now_ms();
    if app.last.is_finite() && now - app.last >= 50. && app.resident {
        let steps = ((now - app.last) / 50.) as u32;
        transfer(app, steps);
        app.last += f64::from(steps) * 50.;
    }
    app.controls.update(&mut app.camera, None);
    let r = &mut app.renderer;
    let (w, h) = r.size();
    let (hw, hh) = ((w / 2.).floor(), (h / 2.).floor());
    r.set_scissor_test(false);
    r.set_viewport(0., 0., w, h);
    r.clear(true, true);
    r.set_scissor_test(true);
    for (i, view) in app.views.iter().enumerate() {
        let (x, y) = ((i % 2) as f64 * hw, (1 - i / 2) as f64 * hh);
        r.set_scissor(x, y, hw, hh);
        r.set_viewport(x, y, hw, hh);
        r.render_view(view, &mut app.camera);
    }
    r.set_scissor_test(false);
    r.set_viewport(0., 0., w, h);
    r.render_quad(&app.labels);
    app.resident = true;
}
pub fn resize(app: &mut App, w: f64, h: f64) {
    app.renderer.set_size(w, h);
    app.camera.aspect = w / h;
    app.camera.update_projection_matrix();
    app.controls.set_element_size(w, h);
    app.labels = labels(w as usize, h as usize);
}
pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}
pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_rendertarget_2d-array_3d.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
