//! Hybrid hardware and compute rasterization of 15,625 glTF helmets. Run
//! `node tools/prepare-rasterizer-ibl.mjs` once with THREE_JS_DIR set. Only
//! Meshoptimizer's meshlet layout is prepared offline. The visibility queue,
//! PBR shading and previous-frame depth pyramid all run on the GPU.
mod cull {
    include!("webgpu_compute_rasterizer/cull.rs");
}
#[path = "webgpu_compute_rasterizer_ibl/display.rs"]
mod display;
#[path = "webgpu_compute_rasterizer_ibl/helmet.rs"]
mod helmet;
#[path = "webgpu_compute_rasterizer_ibl/hzb.rs"]
mod hzb;
mod scan {
    include!("webgpu_compute_rasterizer/scan.rs");
}
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::core::IndirectStorageBufferAttribute;
use three_rs::loaders::UltraHdrLoader;
use three_rs::math::{CoordinateSystem, Matrix4};
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    float, instance_index, instanced_array, texture, uint, uniform_settable, vec3_join,
    StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::renderer::RenderTargetOptions;
use three_rs::{
    Background, DepthTexture, MeshBasicNodeMaterial, ObjectRef, PerspectiveCamera, QuadMesh,
    RenderTarget, Renderer, RendererParameters, Scene, TextureType, Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const COUNT: usize = 15625;
const MAX_WORK: u32 = 2_820_000;
const MAX_HARDWARE: u32 = 100_000;
const TRI_BITS: u32 = 16;
const INST_BITS: u32 = 17;
const TRI_MASK: u32 = (1 << TRI_BITS) - 1;
const INST_MASK: u32 = (1 << INST_BITS) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Software,
    Hardware,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Default,
    Meshlet,
    GeometryNormal,
    NormalMap,
    Uv,
    Roughness,
    Metalness,
    Ao,
    Emissive,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    Xz,
    Xyz,
}

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub mode: Mode,
    pub animation_speed: SettableValue,
    pub pixel_error: SettableValue,
    pub occlusion_bias: SettableValue,
    pub buffers: Buffers,
    pub dispatch: IndirectStorageBufferAttribute,
    pub draw: IndirectStorageBufferAttribute,
    dispatch_args: ComputeFlow,
    draw_args: ComputeFlow,
    screen: Screen,
    timer: Timer,
    settings: Settings,
    volume: SettableValue,
    previous: Option<(Matrix4, Vector3)>,
    previous_matrix: SettableValue,
    previous_camera: SettableValue,
    environment: PmremEnvironment,
}

struct Settings {
    size: NodeRef,
    size_value: SettableValue,
    max_size: NodeRef,
    rate: NodeRef,
    error: NodeRef,
    bias: NodeRef,
    previous_matrix: NodeRef,
    previous_camera: NodeRef,
    volume: NodeRef,
    output: Output,
}
pub struct Buffers {
    geometry: helmet::Geometry,
    world: StorageArray,
    mvp: StorageArray,
    pub work_count: StorageArray,
    work: StorageArray,
    pub hardware: StorageArray,
}

struct Screen {
    target: RenderTarget,
    scene: Scene,
    resolve: ObjectRef,
    hardware: ObjectRef,
    pyramid: hzb::Pyramid,
    quad: QuadMesh,
    view: cull::View,
    projection: NodeRef,
    clear: ComputeFlow,
    cull: ComputeFlow,
    raster: ComputeFlow,
    triangles: StorageArray,
    instances: StorageArray,
}

fn position(volume: &NodeRef) -> NodeRef {
    let i = instance_index();
    let axis = |stride, count| {
        i.div(uint(stride))
            .modulo(uint(count))
            .to_float()
            .sub(f64::from(count / 2))
            .mul(4.)
    };
    let xz = vec3_join(vec![axis(125, 125), float(-1.), axis(1, 125)]);
    let xyz = vec3_join(vec![axis(625, 25), axis(25, 25), axis(1, 25)]);
    volume.greater_than(0.).select(xyz, xz)
}

impl Screen {
    fn new(
        buffers: &Buffers,
        settings: &Settings,
        draw: &IndirectStorageBufferAttribute,
        env: &PmremEnvironment,
        w: u32,
        h: u32,
    ) -> Self {
        let count = w as usize * h as usize;
        let triangles = instanced_array(count, Type::U32);
        let instances = instanced_array(count, Type::U32);
        let clear = scan::clear(buffers, &triangles, &instances);
        let raster = scan::kernel(buffers, settings, &triangles, &instances);
        let mut options = RenderTargetOptions::default();
        options.texture_type = TextureType::HalfFloat;
        let target = RenderTarget::new_with_options(w, h, options).unwrap();
        let depth = DepthTexture::new();
        depth.set_type(TextureType::Float).unwrap();
        target.set_depth_texture(depth.clone());
        let mut blit = MeshBasicNodeMaterial::new();
        blit.color_node = Some(texture(&target.texture()));
        let quad = QuadMesh::new(blit);
        let pyramid = hzb::Pyramid::new(w, h, &depth);
        let (view, cull, projection) = cull::build(
            buffers,
            cull::Params {
                position_node: position(&settings.volume),
                viewport: settings.size.clone(),
                size: settings.size_value.clone(),
                rate: settings.rate.clone(),
                error: settings.error.clone(),
                radius: buffers.geometry.radius,
                errors: &buffers.geometry.errors,
                history: Some(&|center, radius, cot| {
                    pyramid.occluded(center, radius, cot, settings)
                }),
            },
        );
        let mut scene = Scene::new();
        scene.background = Some(Background::Pmrem(env.handle()));
        scene.background_blurriness = 0.5;
        scene.environment = Some(env.handle());
        let hardware = display::hardware(buffers, draw, settings.output);
        let resolve = display::resolve(
            buffers,
            settings,
            &projection,
            &triangles,
            &instances,
            settings.output,
        );
        scene.add(&hardware).add(&resolve);
        Self {
            target,
            scene,
            hardware,
            resolve,
            pyramid,
            quad,
            view,
            projection,
            clear,
            cull,
            raster,
            triangles,
            instances,
        }
    }
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    let mut camera = PerspectiveCamera::new(50., INNER_WIDTH / INNER_HEIGHT, 0.25, 1_000_000.);
    // Like the teapot page, Three culls once before render() switches
    // PerspectiveCamera's initial WebGL clip range to WebGPU.
    camera.coordinate_system = CoordinateSystem::WebGl;
    camera.update_projection_matrix();
    camera.node.borrow_mut().position.set(0., 8., 30.);
    let mut controls = FirstPersonControls::new(&camera.node);
    controls.movement_speed = 10.;
    controls.look_speed = 0.2;
    controls.look_at(&camera.node, &Vector3::new(0., -1., 0.));
    let buffers = Buffers {
        geometry: helmet::Geometry::load(),
        world: instanced_array(COUNT, Type::Mat4),
        mvp: instanced_array(COUNT, Type::Mat4),
        work_count: instanced_array(1, Type::U32),
        work: instanced_array(MAX_WORK as usize, Type::UVec4),
        hardware: instanced_array(MAX_HARDWARE as usize * 2 + 1, Type::U32),
    };
    let hdr = UltraHdrLoader::new()
        .load(
            three_rs::testing::three_js_dir()
                .join("examples/textures/equirectangular/royal_esplanade_2k.hdr.jpg"),
        )
        .unwrap();
    let mut environment = PmremEnvironment::from_equirectangular(&hdr);
    environment.update(&mut renderer).unwrap();
    let (size, size_value) = uniform_settable(Type::Vec2, vec![INNER_WIDTH, INNER_HEIGHT]);
    let (rate, animation_speed) = uniform_settable(Type::F32, vec![1.]);
    let (error, pixel_error) = uniform_settable(Type::F32, vec![3.]);
    let (bias, occlusion_bias) = uniform_settable(Type::F32, vec![0.0008]);
    let (grid, volume) = uniform_settable(Type::F32, vec![0.]);
    let (matrix, previous_matrix) = uniform_settable(Type::Mat4, vec![0.; 16]);
    let (pos, previous_camera) = uniform_settable(Type::Vec3, vec![0.; 3]);
    let settings = Settings {
        size,
        size_value,
        max_size: float(32.),
        rate,
        error,
        bias,
        previous_camera: pos,
        previous_matrix: matrix,
        volume: grid,
        output: Output::Default,
    };
    let count = buffers.work_count.element(uint(0)).min(uint(MAX_WORK));
    let (dispatch, dispatch_args) = scan::arguments(
        "Dispatch",
        &[
            ("nx", count.min(uint(65535))),
            ("ny", count.add(uint(65534)).div(uint(65535))),
            ("nz", uint(1)),
        ],
    );
    let n = buffers.hardware.element(uint(0)).min(uint(MAX_HARDWARE));
    let (draw, draw_args) = scan::arguments(
        "Draw",
        &[
            ("vertexCount", n.mul(uint(3))),
            ("instanceCount", uint(1)),
            ("firstVertex", uint(0)),
            ("firstInstance", uint(0)),
        ],
    );

    let screen = Screen::new(
        &buffers,
        &settings,
        &draw,
        &environment,
        INNER_WIDTH as u32,
        INNER_HEIGHT as u32,
    );
    App {
        renderer,
        camera,
        controls,
        mode: Mode::Both,
        animation_speed,
        pixel_error,
        occlusion_bias,
        buffers,
        dispatch,
        draw,
        dispatch_args,
        draw_args,
        screen,
        timer: Timer::new(),
        settings,
        volume,
        previous: None,
        previous_matrix,
        previous_camera,
        environment,
    }
}

pub fn set_grid(app: &mut App, grid: Grid) {
    let (value, pos, target) = match grid {
        Grid::Xz => (0., Vector3::new(0., 8., 30.), Vector3::new(0., -1., 0.)),
        Grid::Xyz => (1., Vector3::new(2., 2., 40.), Vector3::new(0., 0., 0.)),
    };
    app.volume.set(vec![value]);
    app.camera.node.borrow_mut().position = pos;
    app.controls.look_at(&app.camera.node, &target);
}
pub fn set_output(app: &mut App, output: Output) {
    if app.settings.output == output {
        return;
    }
    app.settings.output = output;
    app.renderer.tone_mapping = if output == Output::Default {
        ToneMapping::AcesFilmic
    } else {
        ToneMapping::None
    };
    let s = &mut app.screen;
    s.scene.remove(&s.hardware).remove(&s.resolve);
    s.hardware = display::hardware(&app.buffers, &app.draw, output);
    s.resolve = display::resolve(
        &app.buffers,
        &app.settings,
        &s.projection,
        &s.triangles,
        &s.instances,
        output,
    );
    s.scene.add(&s.hardware).add(&s.resolve);
}

pub fn visibility(app: &App) -> (&StorageArray, &StorageArray, &StorageArray) {
    (
        &app.screen.triangles,
        &app.screen.instances,
        &app.screen.pyramid.values,
    )
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let camera = &mut app.camera;
    app.controls.update(&camera.node, app.timer.get_delta());
    camera.update_matrix_world();
    let s = &mut app.screen;
    let current = (s.view.update(camera), camera.node.borrow().position);
    let (last, position) = app.previous.replace(current).unwrap_or(current);
    app.previous_matrix.set(last.elements.to_vec());
    app.previous_camera.set(position.to_array().to_vec());
    let renderer = &mut app.renderer;
    renderer.compute(&s.clear).unwrap();
    renderer.compute(&s.cull).unwrap();
    renderer.compute(&app.dispatch_args).unwrap();
    renderer.compute_indirect(&s.raster, &app.dispatch).unwrap();
    renderer.compute(&app.draw_args).unwrap();
    if camera.coordinate_system == CoordinateSystem::WebGl {
        camera.coordinate_system = CoordinateSystem::WebGpu;
        camera.update_projection_matrix();
    }
    s.resolve.borrow_mut().visible = app.mode != Mode::Hardware;
    s.hardware.borrow_mut().visible = app.mode != Mode::Software;
    renderer.set_render_target(Some(s.target.clone()));
    renderer.render(&s.scene, camera);
    for kernel in &s.pyramid.kernels {
        renderer.compute(kernel).unwrap();
    }
    renderer.set_render_target(None);
    renderer.render_quad(&s.quad);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let w = width.max(1.) as u32;
    let h = height.max(1.) as u32;
    app.camera.aspect = f64::from(w) / f64::from(h);
    app.camera.update_projection_matrix();
    app.renderer.set_size(f64::from(w), f64::from(h));
    app.screen.view.size.set(vec![f64::from(w), f64::from(h)]);
    if app.screen.target.size() != (w, h) {
        app.screen = Screen::new(
            &app.buffers,
            &app.settings,
            &app.draw,
            &app.environment,
            w,
            h,
        );
    }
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
        .unwrap_or_else(|| "target/webgpu_compute_rasterizer_ibl.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
