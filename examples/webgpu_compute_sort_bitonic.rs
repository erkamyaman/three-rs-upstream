//! Two GPU bitonic sorts, following three.js/examples/webgpu_compute_sort_bitonic.html.
//! The left side batches comparisons in workgroup memory. The right side
//! issues a separate global pass for each comparison stage. Both keep the
//! shuffled keys on the GPU to restart their independent animation loops.
use std::rc::Rc;
use three_rs::addons::bitonic_sort::{
    get_bitonic_disperse_indices, get_bitonic_flip_indices, BitonicSort,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::texture;
use three_rs::nodes::tsl::{
    block, float, if_else, if_then, instance_index, instanced_array, storage_data, to_var, uint,
    uniform_settable, uv, vec3_join, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::renderer::RenderTargetOptions;
use three_rs::testing::DeterministicRandom;
use three_rs::utils::now_ms;
use three_rs::{
    plane_geometry, Color, Mesh, MeshBasicNodeMaterial, OrthographicCamera, PerspectiveCamera,
    Renderer, RendererParameters, Scene,
};
use three_rs::{QuadMesh, RenderTarget, TextureFilter, TextureType};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
const GRID: u32 = 128;
pub const SIZE: usize = (GRID * GRID) as usize;
const FLIP: u32 = 3;
const DISPERSE: u32 = 4;

pub struct App {
    pub renderer: Renderer,
    pub canvases: [Canvas; 2],
    pub highlight: SettableValue,
    width: f64,
    height: f64,
}

pub struct Canvas {
    pub scene: Scene,
    pub camera: OrthographicCamera,
    pub elements: StorageArray,
    pub step: u32,
    steps: u32,
    next_ms: f64,
    sort: Sort,
    restore: ComputeFlow,
    target: RenderTarget,
    quad: QuadMesh,
}

enum Sort {
    Local(BitonicSort),
    Global {
        passes: Box<[ComputeFlow; 3]>,
        reset: ComputeFlow,
    },
}

fn copy(from: &StorageArray, to: &StorageArray) -> ComputeFlow {
    ComputeFlow::new(
        vec![to
            .element(instance_index())
            .assign(from.element(instance_index()))],
        SIZE,
    )
}

fn global_sort(keys: &StorageArray, info: &StorageArray) -> Sort {
    let scratch = instanced_array(SIZE, Type::U32);
    let algo = info.element(uint(0));
    let span = info.element(uint(1));
    let highest = info.element(uint(2));
    let [a, b] = get_bitonic_flip_indices(instance_index(), span.clone());
    let [c, d] = get_bitonic_disperse_indices(instance_index(), span.clone());
    let flip = algo.equal(uint(FLIP));
    let i = to_var(None, flip.select(a, c));
    let j = to_var(None, flip.select(b, d));
    let x = keys.element(i.clone());
    let y = keys.element(j.clone());
    let swap = ComputeFlow::new(
        vec![
            i.clone(),
            j.clone(),
            scratch.element(i).assign(x.min(y.clone())),
            scratch.element(j).assign(x.max(y)),
        ],
        SIZE / 2,
    );

    // After the last adjacent pair, begin a new ascending run twice as
    // wide. Algorithm 0 displays the sorted values without highlighting.
    let grow = to_var(None, highest.mul(uint(2)));
    let finished = grow.equal(uint(2 * SIZE as u32));
    let next = ComputeFlow::new(
        vec![if_else(
            span.equal(uint(2)),
            vec![
                grow.clone(),
                highest.assign(grow.clone()),
                algo.assign(finished.select(uint(0), uint(FLIP))),
                span.assign(finished.select(uint(0), grow)),
            ],
            vec![algo.assign(uint(DISPERSE)), span.assign(span.div(uint(2)))],
        )],
        1,
    );
    let reset = ComputeFlow::new(
        vec![
            algo.assign(uint(FLIP)),
            span.assign(uint(2)),
            highest.assign(uint(2)),
        ],
        1,
    );
    Sort::Global {
        passes: Box::new([swap, copy(&scratch, keys), next]),
        reset,
    }
}

fn display(keys: &StorageArray, info: &StorageArray, local: bool, highlight: NodeRef) -> NodeRef {
    let cell = uv().mul(GRID as f64).floor();
    let index = to_var(
        None,
        cell.y().to_uint().mul(uint(GRID)).add(cell.x().to_uint()),
    );
    let value = to_var(
        None,
        keys.element(index.clone())
            .to_float()
            .div(SIZE as f64)
            .one_minus(),
    );
    let color = to_var(None, value.to(Type::Vec3));
    let algo = info.element(uint(0));
    let span = info.element(uint(1));
    let first = index.modulo(span.clone()).less_than(span.div(uint(2)));
    let rgb = vec3_join(vec![
        first.select(value.clone(), float(0.)),
        first.select(float(0.), value.clone()),
        algo.less_than_equal(uint(2)).select(float(1.), float(0.)),
    ]);
    let show = highlight
        .equal(1.)
        .and(algo.not_equal(uint(u32::from(local))));
    block(
        vec![
            index,
            value,
            color.clone(),
            if_then(show, vec![color.assign(rgb)]),
        ],
        color,
    )
}

fn canvas(
    renderer: &mut Renderer,
    local: bool,
    highlight: NodeRef,
    random: &mut DeterministicRandom,
) -> Canvas {
    let mut shuffled: Vec<u32> = (0..SIZE as u32).collect();
    for end in (1..=SIZE).rev() {
        shuffled.swap(end - 1, (random.next() * end as f64) as usize);
    }
    let elements = storage_data(&shuffled, Type::U32);
    let original = instanced_array(SIZE, Type::U32);
    renderer.compute(&copy(&elements, &original)).unwrap();
    let (sort, steps, color) = if local {
        let sort = BitonicSort::new(&elements, 64).unwrap();
        let color = display(&elements, sort.info_storage(), true, highlight);
        let steps = sort.step_count();
        (Sort::Local(sort), steps, color)
    } else {
        let info = storage_data(&[FLIP, 2, 2], Type::U32);
        let n = SIZE.ilog2();
        (
            global_sort(&elements, &info),
            n * (n + 1) / 2,
            display(&elements, &info, false, highlight),
        )
    };
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(color);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(if local { 0x313131 } else { 0x212121 }));
    scene.add(&Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material));
    let aspect = (INNER_WIDTH / 2.) / INNER_HEIGHT;
    let mut camera = OrthographicCamera::new(-aspect, aspect, 1., -1., 0., 2.);
    camera.object.position.z = 1.;
    // The two HTML canvases both start at x = 0. Moving the second
    // viewport before rasterization changes floor(uv * 128) at cell
    // boundaries. Composite only after both independent plane draws.
    let mut options = RenderTargetOptions::default();
    options.texture_type = TextureType::HalfFloat;
    options.min_filter = TextureFilter::Nearest;
    options.mag_filter = TextureFilter::Nearest;
    let target =
        RenderTarget::new_with_options((INNER_WIDTH / 2.) as u32, INNER_HEIGHT as u32, options)
            .unwrap();
    let mut composite = MeshBasicNodeMaterial::new();
    composite.color_node = Some(texture(&target.texture()).rgb());
    Canvas {
        target,
        quad: QuadMesh::new(composite),
        scene,
        camera,
        restore: copy(&original, &elements),
        elements,
        step: 0,
        steps,
        next_ms: 0.,
        sort,
    }
}

pub fn init() -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.info_mut().auto_reset = false;
    let mut random = DeterministicRandom::new();
    let (node, highlight) = uniform_settable(Type::F32, vec![1.]);
    let left = canvas(&mut renderer, true, node.clone(), &mut random);
    let right = canvas(&mut renderer, false, node, &mut random);
    App {
        renderer,
        canvases: [left, right],
        highlight,
        width: INNER_WIDTH,
        height: INNER_HEIGHT,
    }
}

fn tick(canvas: &mut Canvas, renderer: &mut Renderer, now: f64) {
    if now < canvas.next_ms {
        return;
    }
    if canvas.step == canvas.steps {
        renderer.compute(&canvas.restore).unwrap();
        if let Sort::Global { reset, .. } = &canvas.sort {
            renderer.compute(reset).unwrap();
        }
        canvas.step = 0;
    } else {
        match &mut canvas.sort {
            Sort::Local(sort) => sort.compute_step(renderer).unwrap(),
            Sort::Global { passes, .. } => {
                for flow in passes.iter() {
                    renderer.compute(flow).unwrap();
                }
            }
        }
        canvas.step += 1;
    }
    canvas.next_ms = now
        + if canvas.step == canvas.steps {
            1000.
        } else {
            100.
        };
}

pub fn animate(app: &mut App) {
    app.renderer.info_mut().reset();
    let now = now_ms();
    for canvas in &mut app.canvases {
        tick(canvas, &mut app.renderer, now);
        app.renderer.set_render_target(Some(canvas.target.clone()));
        app.renderer.render(&canvas.scene, &mut canvas.camera);
    }
    app.renderer.set_render_target(None);

    let half = app.width / 2.;
    app.renderer.set_scissor_test(true);
    for (i, canvas) in app.canvases.iter_mut().enumerate() {
        let left = i as f64 * half;
        app.renderer.set_viewport(left, 0., half, app.height);
        app.renderer.set_scissor(left, 0., half, app.height);
        app.renderer.render_quad(&canvas.quad);
    }
    app.renderer.set_scissor_test(false);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.width = width;
    app.height = height;
    app.renderer.set_size(width, height);
    let aspect = (width / 2.) / height;
    for canvas in &mut app.canvases {
        canvas
            .target
            .set_size(((width / 2.) as u32).max(1), (height as u32).max(1));
        let camera = &mut canvas.camera;
        let frustum_height = camera.top - camera.bottom;
        camera.left = -frustum_height * aspect / 2.;
        camera.right = frustum_height * aspect / 2.;
        camera.update_projection_matrix();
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
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_compute_sort_bitonic.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
