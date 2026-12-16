//! Port of three.js examples/webgpu_compute_texture_3d.html. The compute
//! kernel writes a new volume at initialization and before each frame.

use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::raymarching::raymarching_box;
use three_rs::geometries::sphere_geometry;
use three_rs::materials::Side;
use three_rs::nodes::materialx::mx_noise_vec3;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, break_loop, float, if_then, instance_index, smoothstep, storage_texture_3d, texture_3d,
    texture_store, time, to_const, to_var, uint, uniform_settable, uniform_value, vec3_join, vec3s,
    vec4, vec4_join,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{
    box_geometry, Color, ColorSpace, Data3DTexture, Mesh, MeshBasicNodeMaterial, ObjectRef,
    PerspectiveCamera, Renderer, RendererParameters, Scene, Texture,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const SIZE: u32 = 200;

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
    pub storage_texture: Data3DTexture,
    pub compute_node: ComputeFlow,
}

/// The sky's 1 x 32 canvas. Interpolate the three sRGB stops at pixel centers.
fn sky_texture() -> Texture {
    let stops = [[1., 74., 132.], [5., 97., 160.], [67., 122., 182.]];
    let mut pixels = Vec::with_capacity(32 * 4);
    for row in 0..32 {
        let i = row / 16;
        let t = ((row % 16) as f64 + 0.5) / 16.;
        for (a, b) in stops[i].into_iter().zip(stops[i + 1]) {
            pixels.push((a + (b - a) * t).round() as u8);
        }
        pixels.push(255);
    }
    let texture = Texture::new(1, 32, Some(pixels));
    texture.set_color_space(ColorSpace::Srgb);
    texture
}

pub fn compute_cloud(texture: &Data3DTexture) -> ComputeFlow {
    let id = instance_index();
    let x = to_const(None, id.modulo(uint(SIZE)));
    let y = to_const(None, id.div(uint(SIZE)).modulo(uint(SIZE)));
    let z = to_const(None, id.div(uint(SIZE * SIZE)));
    let coord = to_const(None, vec3_join(vec![x.clone(), y.clone(), z.clone()]));
    let size = f64::from(SIZE);
    let centered = coord.sub(size / 2.).div(size);
    let d = to_const(None, float(1.).sub(centered.length()));
    let noise_coord = coord.mul(float(0.05).div(1.5)).add(time());
    let noise = to_const(Some("noise"), mx_noise_vec3(noise_coord, 1., 0.));
    let data = to_const(Some("data"), noise.mul(&d).mul(d));
    // The page broadcasts just the red channel of the vector-valued noise.
    let rgba = vec4_join(vec![data.x().to(Type::Vec3), float(1.)]);
    let store = texture_store(&storage_texture_3d(texture), vec3_join(vec![x, y, z]), rgba);
    let mut kernel = ComputeFlow::new(vec![store], SIZE.pow(3) as usize);
    kernel.name = Some("computeCloud".into());
    kernel
}

pub fn material(texture: &Data3DTexture) -> (MeshBasicNodeMaterial, Parameters) {
    let (range, range_value) = uniform_settable(Type::F32, vec![0.1]);
    let (threshold, threshold_value) = uniform_settable(Type::F32, vec![0.08]);
    let (opacity, opacity_value) = uniform_settable(Type::F32, vec![0.08]);
    let (steps, steps_value) = uniform_settable(Type::F32, vec![100.]);
    let parameters = Parameters {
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
        let density = to_var(None, volume.sample_r(ray.add(0.5)));
        let opacity_at_ray =
            smoothstep(threshold.sub(&range), threshold.add(&range), &density).mul(&opacity);
        // Only the density tap adds 0.5. Both shading taps use the ray's
        // unshifted coordinates, including the out-of-range samples.
        let shading = volume
            .sample_r(ray.add(vec3s(-0.01)))
            .sub(volume.sample_r(ray.add(vec3s(0.01))));
        let light = shading.mul(4.).add(ray.x().add(ray.y()).mul(0.5)).add(0.3);
        let weight = to_const(None, color.a().one_minus().mul(&density));
        vec![
            density.clone(),
            density.assign(opacity_at_ray),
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
    material.name = "transparentRaymarchingMaterial";
    (material, parameters)
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let scene = Scene::new();
    let mut camera = PerspectiveCamera::new(60., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(0., 1., 1.5);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);

    let mut sky = MeshBasicNodeMaterial::new();
    sky.map = Some(sky_texture());
    sky.side = Side::Back;
    scene.add(&Mesh::new(Rc::new(sphere_geometry(10., 32, 16)), sky));

    // Storage3DTexture defaults to linear filtering and a single mip level.
    let storage_texture = Data3DTexture::storage(SIZE, SIZE, SIZE);
    let compute_node = compute_cloud(&storage_texture);
    let (cloud, parameters) = material(&storage_texture);
    let mesh = Mesh::new(Rc::new(box_geometry(10., 10., 10., 1, 1, 1)), cloud);
    scene.add(&mesh);
    mesh.borrow_mut()
        .set_rotation(0., std::f64::consts::FRAC_PI_2, 0.);
    renderer.start_animation_clock();
    renderer.compute(&compute_node).unwrap();
    App {
        renderer,
        scene,
        camera,
        controls,
        mesh,
        parameters,
        storage_texture,
        compute_node,
    }
}

pub fn animate(app: &mut App) {
    app.renderer.begin_animation_frame();
    app.renderer.compute(&app.compute_node).unwrap();
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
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
        .unwrap_or_else(|| "target/webgpu_compute_texture_3d.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
