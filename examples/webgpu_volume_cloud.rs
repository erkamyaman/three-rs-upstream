//! Port of `three.js/examples/webgpu_volume_cloud.html`. A transparent
//! raymarch through a rotating box of noise over an sRGB sky gradient.
//! The inspector's four controls are exposed as live uniforms.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::addons::raymarching::raymarching_box;
use three_rs::geometries::sphere_geometry;
use three_rs::materials::Side;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, break_loop, float, if_then, smoothstep, texture_3d, to_const, to_var, uniform_settable,
    uniform_value, vec3s, vec4, vec4_join,
};
use three_rs::nodes::Type;
use three_rs::{
    box_geometry, Color, ColorSpace, Data3DTexture, Mesh, MeshBasicNodeMaterial, MinFilter,
    ObjectRef, PerspectiveCamera, Renderer, RendererParameters, Scene, Texture, TextureFilter,
    Vector3,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;
const SIZE: u32 = 128;

pub struct Parameters {
    pub range: SettableValue,
    pub threshold: SettableValue,
    pub opacity: SettableValue,
    pub steps: SettableValue,
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub mesh: ObjectRef,
    pub parameters: Parameters,
}

/// The 1 x 32 canvas gradient. Interpolate the sRGB bytes at row centers,
/// leaving the vertical flip to the texture upload as CanvasTexture does.
fn sky_texture() -> Texture {
    let stops = [[1., 74., 132.], [5., 97., 160.], [67., 122., 182.]];
    let mut pixels = Vec::with_capacity(32 * 4);
    for row in 0..32 {
        let i = row / 16;
        let t = ((row % 16) as f64 + 0.5) / 16.;
        for channel in 0..3 {
            let a = stops[i][channel];
            let b = stops[i + 1][channel];
            pixels.push((a + (b - a) * t).round() as u8);
        }
        pixels.push(255);
    }
    let texture = Texture::new(1, 32, Some(pixels));
    texture.set_color_space(ColorSpace::Srgb);
    texture
}

/// Each z slice stores x fastest. The noise stretches along x and z, with
/// the page's squared falloff from the center and Uint8Array truncation.
pub fn volume_data() -> Vec<u8> {
    let perlin = ImprovedNoise::new();
    let size = f64::from(SIZE);
    let mut data = Vec::with_capacity(SIZE.pow(3) as usize);
    for z in 0..SIZE {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
                let d = 1.
                    - Vector3::new(x, y, z)
                        .sub_scalar(size / 2.)
                        .divide_scalar(size)
                        .length();
                let n = perlin.noise(x * 0.05 / 1.5, y * 0.05, z * 0.05 / 1.5);
                data.push(((128. + 128. * n) * d * d) as i32 as u8);
            }
        }
    }
    data
}

pub fn material(texture: &Data3DTexture) -> (MeshBasicNodeMaterial, Parameters) {
    let (range, range_value) = uniform_settable(Type::F32, vec![0.1]);
    let (threshold, threshold_value) = uniform_settable(Type::F32, vec![0.25]);
    let (opacity, opacity_value) = uniform_settable(Type::F32, vec![0.25]);
    let (steps, steps_value) = uniform_settable(Type::F32, vec![100.]);
    let params = Parameters {
        range: range_value,
        threshold: threshold_value,
        opacity: opacity_value,
        steps: steps_value,
    };
    let base = Color::from_hex(0x798aa0);
    let base_color = uniform_value(Type::Vec3, vec![base.r, base.g, base.b]);
    let volume = texture_3d(texture, float(0.));
    let color = to_var(None, vec4(0., 0., 0., 0.));
    let mut flow = vec![color.clone()];
    flow.extend(raymarching_box(&steps, |ray, _| {
        let sample = volume.sample_r(ray.add(0.5));
        let density =
            smoothstep(threshold.sub(&range), threshold.add(&range), sample).mul(&opacity);
        // Only density uses the +0.5 shift. The page's two shading samples
        // use the unshifted ray position, including out-of-range coordinates.
        let shading = volume
            .sample_r(ray.add(vec3s(-0.01)))
            .sub(volume.sample_r(ray.add(vec3s(0.01))));
        let light = shading.mul(3.).add(ray.x().add(ray.y()).mul(0.25)).add(0.2);
        let weight = to_const(None, color.a().one_minus().mul(density));
        vec![
            color.rgb().add_assign(weight.mul(light)),
            color.a().add_assign(weight),
            if_then(color.a().greater_than_equal(0.95), vec![break_loop()]),
        ]
    }));
    let cloud = vec4_join(vec![color.rgb().add(base_color), color.a()]);
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(block(flow, cloud));
    material.side = Side::Back;
    material.transparent = true;
    (material, params)
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let scene = Scene::new();
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.z = 1.5;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);

    let mut sky = MeshBasicNodeMaterial::new();
    sky.map = Some(sky_texture());
    sky.side = Side::Back;
    scene.add(&Mesh::new(Rc::new(sphere_geometry(10., 32, 16)), sky));

    let texture = Data3DTexture::new(
        volume_data(),
        SIZE,
        SIZE,
        SIZE,
        wgpu::TextureFormat::R8Unorm,
    );
    texture.set_min_filter(MinFilter::Linear);
    texture.set_mag_filter(TextureFilter::Linear);
    texture.set_needs_update();
    let (cloud, parameters) = material(&texture);
    let mesh = Mesh::new(Rc::new(box_geometry(1., 1., 1., 1, 1, 1)), cloud);
    scene.add(&mesh);
    App {
        renderer,
        scene,
        camera,
        controls,
        mesh,
        parameters,
    }
}

pub fn animate(app: &mut App) {
    let y = -three_rs::utils::now_ms() / 7500.;
    app.mesh.borrow_mut().set_rotation(0., y, 0.);
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_volume_cloud.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
