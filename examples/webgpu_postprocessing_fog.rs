//! Port of `three.js/examples/webgpu_postprocessing_fog.html`. The scene's
//! full-resolution depth guides both a reduced-resolution cloud raymarch and
//! the joint bilateral filter that reconstructs it at the output resolution.

use std::{cell::RefCell, rc::Rc};
use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::PlyLoader;
use three_rs::nodes::display::{
    gaussian_blur, rtt, GaussianBlurNode, GaussianBlurOptions, RttNode,
};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, color, exp, float, fwidth, get_view_position, interleaved_gradient_noise, loop_n, mix,
    mod_float, pass_depth_texture_uv, position_world, screen_coordinate, screen_uv, smoothstep,
    texture_3d_sampled, to_const, to_var, uniform_settable, vec2, vec3, vec3_join, vec4_join,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::textures::Wrapping;
use three_rs::{
    pass, plane_geometry, Color, Data3DTexture, DepthTexture, DirectionalLight, HemisphereLight,
    Mesh, MeshBasicNodeMaterial, MinFilter, ObjectRef, PassNode, PerspectiveCamera, RenderPipeline,
    Renderer, RendererParameters, Scene, ShadowCamera, TextureFilter, Timer, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const SIZE: u32 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    JointBilateral,
    Gaussian,
    Raw,
}

pub struct App {
    pub renderer: Renderer,
    pub scene: Rc<RefCell<Scene>>,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub controls: OrbitControls,
    pub lucy: ObjectRef,
    pub ground: ObjectRef,
    pub scene_pass: PassNode,
    pub low_res_fog: RttNode,
    pub render_pipeline: RenderPipeline,
    pub cloud_speed: f64,
    pub steps: SettableValue,
    pub fog_density: SettableValue,
    pub height_falloff: SettableValue,
    pub fog_height: SettableValue,
    pub cloud_scale: SettableValue,
    pub cloud_threshold: SettableValue,
    pub max_ray_dist: SettableValue,
    pub range_near: SettableValue,
    pub range_far: SettableValue,
    pub spatial_sigma: SettableValue,
    pub depth_sensitivity: SettableValue,
    pub blur_radius: SettableValue,
    resolution_scale: SettableValue,
    camera_world: SettableValue,
    inverse_projection: SettableValue,
    camera_position: SettableValue,
    cloud_time: SettableValue,
    timer: Timer,
    jbu: NodeRef,
    gaussian: GaussianBlurNode,
    filter: Filter,
}

// Original four-iteration triangular noise. Keep f64 arithmetic until the
// Uint8Array write so the source volume is identical to the JS texture.
fn tri(x: f64) -> f64 {
    (((x % 1. + 1.) % 1.) - 0.5).abs()
}

fn tri_noise(x: f64, y: f64, z: f64) -> f64 {
    let mut p = [x, y, z];
    let mut base = p;
    let mut factor = 1.4;
    let mut sum = 0.;
    for _ in 0..4 {
        let [x, y, z] = base.map(|v| 2. * v);
        let delta = [tri(z + tri(y)), tri(z + tri(x)), tri(y + tri(x))];
        for i in 0..3 {
            p[i] = (p[i] + delta[i]) * 1.2;
            base[i] = base[i] * 1.8 + 0.14;
        }
        factor *= 1.5;
        sum += tri(p[2] + tri(p[0] + tri(p[1]))) / factor;
    }
    sum
}

pub fn volume_data() -> Vec<u8> {
    let mut data = Vec::with_capacity(SIZE.pow(3) as usize);
    for z in 0..SIZE {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let [u, v, w] = [x, y, z].map(|i| f64::from(i) / f64::from(SIZE));
                let n1 = tri_noise(u * 4., v * 4., w * 4.);
                let n2 = tri_noise(u * 8. + 1.7, v * 8. + 0.9, w * 8. + 2.5) * 0.45;
                data.push(((n1 + n2) * 1.15 * 255.).clamp(0., 255.).floor() as u8);
            }
        }
    }
    data
}

fn grid_coverage(coord: &NodeRef, width: f64) -> NodeRef {
    let deriv = fwidth(coord).max(0.0001);
    let distance = float(0.5).sub(coord.fract().sub(0.5).abs()).div(deriv);
    smoothstep(width, 0., distance.x()).max(smoothstep(width, 0., distance.y()))
}

fn grid() -> NodeRef {
    let p = position_world().xz();
    let cell = p.floor();
    let checker = mod_float(cell.x().add(cell.y()), 2.).abs();
    let tile = checker
        .greater_than(0.5)
        .select(color(0x3b3e46), color(0x33363d));
    let fine = mix(tile, color(0x4d515c), grid_coverage(&p.mul(5.), 0.9));
    let major = mix(fine, color(0xdedede), grid_coverage(&p, 1.4));
    let corner = p.sub(p.round()).abs();
    let deriv = fwidth(p).max(0.0001);
    let h = smoothstep(0.08, 0.07, corner.x()).mul(smoothstep(deriv.y().mul(1.5), 0., corner.y()));
    let v = smoothstep(0.08, 0.07, corner.y()).mul(smoothstep(deriv.x().mul(1.5), 0., corner.x()));
    mix(major, color(0xffffff), h.max(v))
}

fn scene() -> (Scene, ObjectRef, ObjectRef) {
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(0xffffff));
    let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(color(0x999999));
    let ground = Mesh::new(Rc::new(plane_geometry(200., 200., 1, 1)), material);
    {
        let mut object = ground.borrow_mut();
        object.position.y = -1.;
        object.set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
        object.receive_shadow = true;
    }
    scene.add(&ground);

    let path = three_rs::testing::three_js_dir().join("examples/models/ply/binary/Lucy100k.ply");
    let mut geometry = PlyLoader::new().load(path).unwrap();
    geometry.scale(0.0024, 0.0024, 0.0024);
    geometry.compute_vertex_normals();
    let lucy = Mesh::new(
        Rc::new(geometry),
        MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 0.3, 0.05),
    );
    {
        let mut object = lucy.borrow_mut();
        object.set_rotation(0., -std::f64::consts::FRAC_PI_2, 0.);
        object.position.y = 0.8;
        object.cast_shadow = true;
        object.receive_shadow = true;
    }
    scene.add(&lucy);
    scene.add(&HemisphereLight::new(
        Color::from_hex(0xffffff),
        Color::from_hex(0x8d8d8d),
        0.5,
    ));
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 2.5);
    {
        let mut object = light.borrow_mut();
        object.position.set(5., 10., 5.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(1024., 1024.);
        if let ShadowCamera::Orthographic(camera) = &mut shadow.camera {
            camera.near = 1.;
            camera.far = 25.;
            camera.left = -3.;
            camera.right = 3.;
            camera.top = 3.;
            camera.bottom = -3.;
            camera.update_projection_matrix();
        }
    }
    scene.add(&light);
    (scene, ground, lucy)
}

// Camera matrices belong to the scene camera, not to either screen quad.
struct View {
    depth: DepthTexture,
    inverse: NodeRef,
    world: NodeRef,
    position: NodeRef,
}

impl View {
    fn unproject(&self, uv: NodeRef) -> NodeRef {
        let depth = pass_depth_texture_uv(&self.depth, uv.clone());
        get_view_position(uv, depth, self.inverse.clone())
    }

    fn distance_z(&self, uv: NodeRef) -> NodeRef {
        self.unproject(uv).z().negate().max(0.001)
    }
}

struct Clouds {
    steps: NodeRef,
    density: NodeRef,
    falloff: NodeRef,
    height: NodeRef,
    scale: NodeRef,
    threshold: NodeRef,
    max_dist: NodeRef,
    time: NodeRef,
    near: NodeRef,
    far: NodeRef,
}

fn volumetric_fog(view: &View, clouds: Clouds) -> NodeRef {
    let noise = Data3DTexture::new(
        volume_data(),
        SIZE,
        SIZE,
        SIZE,
        wgpu::TextureFormat::R8Unorm,
    );
    noise.set_min_filter(MinFilter::Linear);
    noise.set_mag_filter(TextureFilter::Linear);
    noise.set_wrapping(Wrapping::Repeat, Wrapping::Repeat, Wrapping::Repeat);
    noise.set_needs_update();
    let volume = texture_3d_sampled(&noise);

    let target = view
        .world
        .mul(vec4_join(vec![view.unproject(screen_uv()), float(1.)]))
        .xyz();
    let ray = to_const(None, target.sub(&view.position));
    let distance = to_const(None, ray.length());
    let dir = to_const(None, ray.normalize());
    // Intersect the cloud slab with the visible segment of this ray.
    let dy = to_const(
        None,
        dir.y()
            .greater_than_equal(0.)
            .select(dir.y().max(0.00001), dir.y().min(-0.00001)),
    );
    let t0 = float(-1.).sub(view.position.y()).div(&dy);
    let t1 = float(-1.)
        .add(&clouds.height)
        .sub(view.position.y())
        .div(dy);
    let start = to_const(None, t0.min(&t1).max(0.));
    let end = t0.max(t1).min(&distance).min(start.add(&clouds.max_dist));
    let step_size = to_const(None, end.sub(&start).max(0.).div(&clouds.steps));
    let step = to_const(None, dir.mul(&step_size));
    let jitter = interleaved_gradient_noise(screen_coordinate());
    let pos = to_var(
        None,
        view.position.add(dir.mul(start)).add(step.mul(jitter)),
    );
    let sum = to_var(None, float(0.));
    let march = loop_n("i", clouds.steps.to(Type::I32), |_| {
        let t = &clouds.time;
        let p = to_var(None, pos.mul(&clouds.scale));
        let wind1 = vec3_join(vec![t.mul(0.3), t.mul(0.05), t.mul(0.2)]);
        let n1 = volume.sample(p.add(wind1)).x();
        let wind2 = vec3_join(vec![t.negate().mul(0.15), t.mul(0.1), t.mul(0.08)]);
        let p2 = p
            .mul(2.2)
            .add(vec3(1.7, 0.9, 2.5))
            .add(wind2)
            .add(n1.mul(0.5));
        let n2 = volume.sample(p2).x().mul(0.5);
        let h = pos.y().sub(-1.).div(clouds.height.max(0.01));
        let factor = h.one_minus().saturate().pow(&clouds.falloff);
        let density = n1.add(n2).sub(&clouds.threshold).max(0.).mul(factor);
        vec![
            sum.add_assign(density.mul(&step_size).mul(&clouds.density)),
            pos.add_assign(&step),
        ]
    });
    let cloud = exp(sum.negate()).one_minus();
    let range = distance
        .sub(&clouds.near)
        .div(clouds.far.sub(&clouds.near).max(0.001))
        .saturate();
    block(vec![pos, sum, march], cloud.max(range))
}

fn joint_bilateral(
    view: &View,
    low: &RttNode,
    scale: NodeRef,
    sigma: NodeRef,
    sensitivity: NodeRef,
) -> NodeRef {
    // The guide is high-resolution view-space depth, even at neighboring
    // low-resolution fog taps. The original builds a fixed 5 x 5 kernel.
    let center = to_const(None, view.distance_z(screen_uv()));
    let texel = to_const(None, fwidth(screen_uv()).div(scale));
    let spatial = to_const(None, float(-0.5).div(sigma.mul(&sigma).max(0.01)));
    let depth = to_const(None, sensitivity.mul(&sensitivity).mul(-0.5));
    let sum = to_var(None, float(0.));
    let weights = to_var(None, float(0.));
    let mut flow = vec![sum.clone(), weights.clone()];
    for y in -2..=2 {
        for x in -2..=2 {
            let offset = vec2(x, y);
            let dist_sq = offset.x().mul(offset.x()).add(offset.y().mul(offset.y()));
            let coord = to_const(None, screen_uv().add(offset.mul(&texel)));
            let delta = to_const(
                None,
                view.distance_z(coord.clone())
                    .sub(&center)
                    .div(center.max(0.1)),
            );
            let weight = to_const(
                None,
                exp(dist_sq.mul(&spatial)).mul(exp(delta.mul(&delta).mul(&depth))),
            );
            flow.push(sum.add_assign(low.sample(coord).mul(&weight)));
            flow.push(weights.add_assign(weight));
        }
    }
    block(flow, sum.div(weights.max(0.0001)))
}

fn scalar(value: f64) -> (NodeRef, SettableValue) {
    uniform_settable(Type::F32, vec![value])
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(40., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(10., 4., 1.);
    let (scene, ground, lucy) = scene();
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 1.;

    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 2.;
    controls.max_distance = 20.;
    controls.max_polar_angle = std::f64::consts::FRAC_PI_2;
    controls.target.set(0., 1., 0.);
    controls.enable_damping = true;
    controls.update(&mut camera, None);

    let camera = Rc::new(RefCell::new(camera));
    let scene = Rc::new(RefCell::new(scene));
    let scene_pass = pass(scene.clone(), camera.clone());
    let (world, camera_world) = uniform_settable(Type::Mat4, vec![0.; 16]);
    let (inverse, inverse_projection) = uniform_settable(Type::Mat4, vec![0.; 16]);
    let (position, camera_position) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let view = View {
        depth: scene_pass.depth_texture(),
        world,
        inverse,
        position,
    };

    let (res, resolution_scale) = scalar(0.4);
    let (march_steps, steps) = scalar(16.);
    let (density, fog_density) = scalar(1.05);
    let (falloff, height_falloff) = scalar(1.2);
    let (height, fog_height) = scalar(3.5);
    let (scale, cloud_scale) = scalar(0.019);
    let (threshold, cloud_threshold) = scalar(0.66);
    let (max_dist, max_ray_dist) = scalar(70.);
    let (sigma, spatial_sigma) = scalar(1.2);
    let (sensitivity, depth_sensitivity) = scalar(30.);
    let (radius, blur_radius) = scalar(0.5);
    let (time, cloud_time) = scalar(0.);
    let (near, range_near) = scalar(62.5);
    let (far, range_far) = scalar(100.);
    let clouds = Clouds {
        steps: march_steps,
        density,
        falloff,
        height,
        scale,
        threshold,
        max_dist,
        time,
        near,
        far,
    };
    let mut low_res_fog = rtt(volumetric_fog(&view, clouds));
    low_res_fog
        .texture()
        .set_format(wgpu::TextureFormat::R8Unorm);
    low_res_fog.set_resolution_scale(0.4);
    let jbu = joint_bilateral(&view, &low_res_fog, res, sigma, sensitivity);
    let gaussian = gaussian_blur(
        &low_res_fog.texture(),
        Some(radius),
        4,
        GaussianBlurOptions::default(),
    );

    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        lucy,
        ground,
        scene_pass,
        low_res_fog,
        render_pipeline: RenderPipeline::new(),
        cloud_speed: 0.04,
        steps,
        fog_density,
        height_falloff,
        fog_height,
        cloud_scale,
        cloud_threshold,
        max_ray_dist,
        range_near,
        range_far,
        spatial_sigma,
        depth_sensitivity,
        blur_radius,
        resolution_scale,
        camera_world,
        inverse_projection,
        camera_position,
        cloud_time,
        timer: Timer::new(),
        jbu,
        gaussian,
        filter: Filter::JointBilateral,
    };
    app.set_filter(Filter::JointBilateral);
    app
}

impl App {
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        let fog = match filter {
            Filter::JointBilateral => self.jbu.clone(),
            Filter::Gaussian => self.gaussian.node().rgb(),
            Filter::Raw => self.low_res_fog.sample(screen_uv()),
        };
        self.render_pipeline.output_node = Some(mix(
            self.scene_pass.texture_node("output").rgb(),
            color(0xffffff),
            fog,
        ));
    }

    pub fn set_resolution_scale(&mut self, scale: f64) {
        self.low_res_fog.set_resolution_scale(scale);
        self.resolution_scale.set(vec![scale]);
    }

    pub fn set_grid(&mut self, visible: bool) {
        let mut ground = self.ground.borrow_mut();
        let material = ground.mesh_mut().unwrap().material.as_mut().unwrap();
        material.color_node = Some(if visible { grid() } else { color(0x999999) });
        material.set_needs_update();
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.cloud_time.set(vec![
        app.cloud_time.get()[0] + app.timer.get_delta() * app.cloud_speed,
    ]);
    {
        let mut camera = app.camera.borrow_mut();
        app.controls.update(&mut camera, None);
        camera.update_matrix_world();
        let object = camera.node.borrow();
        app.camera_world.set(object.matrix_world.elements.to_vec());
        app.inverse_projection
            .set(camera.projection_matrix_inverse.elements.to_vec());
        let p = object.position;
        app.camera_position.set(vec![p.x, p.y, p.z]);
    }
    if app.filter == Filter::Gaussian {
        app.gaussian.render(&mut app.renderer);
    }
    app.render_pipeline.render(&mut app.renderer);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.controls.set_element_size(width, height);
    app.renderer.set_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(
    app: &mut App,
) -> Option<(&mut OrbitControls, std::cell::RefMut<'_, PerspectiveCamera>)> {
    Some((&mut app.controls, app.camera.borrow_mut()))
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_postprocessing_fog.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
