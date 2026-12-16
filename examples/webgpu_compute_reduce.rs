//! Three's webgpu_compute_reduce.html. Each side runs independent GPU passes,
//! displays the selected buffer and validates the sum on the GPU.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    block, float, if_then, instance_index, instanced_array, invocation_local_index,
    invocation_subgroup_index, loop_options, storage_data, subgroup_add, subgroup_size, texture,
    to_var, uint, uniform_settable, uv, vec3_join, workgroup_array, workgroup_barrier,
    workgroup_id, StorageArray,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::renderer::{RenderTargetOptions, SUBGROUP_FEATURES};
#[path = "webgpu_compute_reduce/panel.rs"]
mod panel;
use three_rs::utils::now_ms;
use three_rs::{
    plane_geometry, Color, Mesh, MeshBasicNodeMaterial, OrthographicCamera, PerspectiveCamera,
    QuadMesh, RenderTarget, Renderer, RendererParameters, Scene, TextureFilter, TextureType,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const SIZE: u32 = 512 * 512;
const LANES: u32 = 256;
const ROWS: u32 = 128;
const ROW: u32 = SIZE / ROWS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Halve,
    Accumulate,
    Workgroup,
    Subgroup,
    Optimized,
    IncorrectBaseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Grid,
    Log2,
    First,
    WorkgroupSums,
}

pub struct App {
    pub renderer: Renderer,
    pub canvases: [Canvas; 2],
    panel: panel::Panel,
    width: f64,
    height: f64,
}

pub struct Canvas {
    pub scene: Scene,
    pub camera: OrthographicCamera,
    pub elements: StorageArray,
    pub groups: StorageArray,
    pub highlight: SettableValue,
    mode: SettableValue,
    step: usize,
    next_ms: f64,
    vectors: StorageArray,
    passes: Vec<ComputeFlow>,
    restore: [ComputeFlow; 2],
    target: RenderTarget,
    quad: QuadMesh,
}

fn dispatch(body: Vec<NodeRef>, count: u32, lanes: u32) -> ComputeFlow {
    let mut flow = ComputeFlow::new(body, count as usize);
    flow.workgroup_size = [lanes, 1, 1];
    flow
}

fn accumulate(data: &StorageArray, n: u32, count: u32) -> (NodeRef, Vec<NodeRef>) {
    let sum = to_var(None, uint(0));
    let each = loop_options("chunk", Type::U32, uint(0), uint(n / count), "<", |i| {
        vec![sum.add_assign(data.element(instance_index().add(i.mul(uint(count)))))]
    });
    (sum.clone(), vec![sum, each])
}

fn workgroup(data: &StorageArray, out: &StorageArray, n: u32, count: u32) -> ComputeFlow {
    let (sum, mut body) = accumulate(data, n, count);
    let shared = workgroup_array(Type::U32, LANES as usize);
    let lane = invocation_local_index();
    body.push(shared.element(lane.clone()).assign(sum));
    body.push(workgroup_barrier());
    body.push(loop_options(
        "level",
        Type::U32,
        uint(1),
        uint(LANES.ilog2()),
        "<=",
        |level| {
            let k = uint(LANES).shift_right(level);
            vec![
                if_then(
                    lane.less_than(k.clone()),
                    vec![shared
                        .element(lane.clone())
                        .add_assign(shared.element(lane.add(k)))],
                ),
                workgroup_barrier(),
            ]
        },
    ));
    body.push(if_then(
        lane.equal(uint(0)),
        vec![out
            .element(workgroup_id().x())
            .assign(shared.element(uint(0)))],
    ));
    dispatch(body, count, LANES)
}

// A subgroup consumes four adjacent vectors per lane, coalescing each
// load across the subgroup. Each full workgroup consumes 4096 scalars.
fn vector_sum(input: &StorageArray) -> (NodeRef, Vec<NodeRef>) {
    let rank = invocation_local_index().div(subgroup_size());
    let start = workgroup_id()
        .x()
        .mul(uint(4 * LANES))
        .add(rank.mul(subgroup_size()).mul(uint(4)))
        .add(invocation_subgroup_index());
    let total = to_var(None, uint(0));
    let each = loop_options("row", Type::U32, uint(0), uint(4), "<", |i| {
        let v = to_var(None, input.element(start.add(i.mul(subgroup_size()))));
        let addition = v.x().add(v.y()).add(v.z()).add(v.w());
        vec![v, total.add_assign(addition)]
    });
    (total.clone(), vec![total, each])
}

fn scalar_sum(input: &StorageArray, lanes: u32, width: u32) -> (NodeRef, Vec<NodeRef>) {
    let start = workgroup_id()
        .x()
        .mul(uint(width))
        .add(invocation_local_index().mul(uint(4)));
    let total = to_var(None, uint(0));
    let each = loop_options("index", Type::U32, uint(0), uint(width / lanes), "<", |i| {
        let offset = i.div(uint(4)).mul(uint(lanes * 4)).add(i.modulo(uint(4)));
        vec![total.add_assign(input.element(start.add(offset)))]
    });
    (total.clone(), vec![total, each])
}

// The scalar and vector paths share the reduction of the subgroup sums.
// At each level the last lane of each span contains that span's sum.
// Explicitly bound every index even for inactive lanes: WGSL select
// evaluates both operands. The last stage can be a partial subgroup.
fn subgroup(
    input: &StorageArray,
    out: &StorageArray,
    vector: bool,
    final_pass: bool,
) -> ComputeFlow {
    let (lanes, width) = if final_pass {
        (32, ROWS)
    } else if vector {
        (LANES, LANES * 16)
    } else {
        (LANES, ROW)
    };
    let (total, mut body) = if vector {
        vector_sum(input)
    } else {
        scalar_sum(input, lanes, width)
    };
    let index = invocation_local_index();
    let scratch = workgroup_array(Type::U32, (lanes / 4) as usize);
    let rank = index.div(subgroup_size());
    body.extend([
        total.assign(subgroup_add(total.clone())),
        if_then(
            invocation_subgroup_index().equal(uint(0)),
            vec![scratch.element(rank).assign(total.clone())],
        ),
        workgroup_barrier(),
    ]);
    let count = uint(lanes).div(subgroup_size()).max(uint(1));
    let bits = subgroup_size().count_trailing_zeros();
    let rounds = count
        .count_trailing_zeros()
        .add(bits.clone())
        .sub(uint(1))
        .div(bits.clone());
    body.push(loop_options(
        "level",
        Type::U32,
        uint(0),
        rounds,
        "<",
        |level| {
            let end = index
                .add(uint(1))
                .shift_left(level.mul(bits.clone()))
                .sub(uint(1));
            let active = end.less_than(count.clone());
            let bounded = end.min(count.sub(uint(1)));
            let partial = active.select(scratch.element(bounded), uint(0));
            vec![
                total.assign(subgroup_add(partial)),
                if_then(active, vec![scratch.element(end).assign(total.clone())]),
                workgroup_barrier(),
            ]
        },
    ));
    body.push(if_then(
        index.equal(uint(0)),
        vec![out
            .element(workgroup_id().x())
            .assign(scratch.element(count.sub(uint(1))))],
    ));
    dispatch(
        body,
        lanes * if final_pass { 1 } else { SIZE / width },
        lanes,
    )
}

fn algorithm(
    algo: Algorithm,
    input: &StorageArray,
    groups: &StorageArray,
    vectorized: &StorageArray,
) -> Vec<ComputeFlow> {
    let lane = instance_index();
    match algo {
        Algorithm::Halve => (0..SIZE.ilog2())
            .rev()
            .map(|k| {
                let n = 1 << k;
                dispatch(
                    vec![input
                        .element(lane.clone())
                        .add_assign(input.element(lane.add(uint(n))))],
                    n,
                    LANES,
                )
            })
            .collect(),
        Algorithm::Accumulate => [(SIZE, LANES * LANES), (LANES * LANES, LANES), (LANES, 1)]
            .into_iter()
            .map(|(n, count)| {
                let (sum, mut body) = accumulate(input, n, count);
                body.push(input.element(lane.clone()).assign(sum));
                dispatch(body, count, count.min(LANES))
            })
            .collect(),
        Algorithm::Workgroup => {
            // Never overwrite element g while a different workgroup still reads it.
            let intermediate = instanced_array(LANES as usize, Type::U32);
            vec![
                workgroup(input, &intermediate, SIZE, LANES * LANES),
                workgroup(&intermediate, input, LANES, LANES),
            ]
        }
        Algorithm::Subgroup | Algorithm::Optimized => {
            let vector = algo == Algorithm::Optimized;
            vec![
                subgroup(
                    if vector { vectorized } else { input },
                    groups,
                    vector,
                    false,
                ),
                subgroup(groups, input, false, true),
            ]
        }
        Algorithm::IncorrectBaseline => vec![ComputeFlow::new(
            vec![input.element(lane).assign(uint(99999))],
            SIZE as usize,
        )],
    }
}

fn display(
    input: &StorageArray,
    groups: &StorageArray,
    mode: NodeRef,
    highlight: NodeRef,
) -> NodeRef {
    let grid = |w: u32, h: u32| {
        uv().y()
            .mul(h as f64)
            .floor()
            .to_uint()
            .mul(uint(w))
            .add(uv().x().mul(w as f64).floor().to_uint())
    };
    let first = input.element(uint(0));
    let idx = mode.equal(Display::Log2 as u32 as f64).select(
        uint(1).shift_left(uv().x().mul(SIZE.ilog2() as f64).to_uint()),
        grid(512, 512),
    );
    let raw = mode
        .equal(Display::First as u32 as f64)
        .select(first.min(uint(SIZE / 2)), input.element(idx));
    let shade = to_var(
        None,
        mode.equal(Display::WorkgroupSums as u32 as f64)
            .select(
                groups.element(grid(8, 16)).to_float().div(ROWS as f64),
                raw.to_float().div(SIZE as f64),
            )
            .one_minus(),
    );
    let good = first.equal(uint(SIZE));
    let valid = vec3_join(vec![
        good.select(float(0.), shade.clone()),
        good.select(shade.clone(), float(0.)),
        float(0.),
    ]);
    let rgb = highlight.equal(1.).select(valid, shade.to(Type::Vec3));
    block(vec![shade], rgb)
}

fn canvas(data: &[u32], left: bool, algo: Algorithm) -> Canvas {
    assert_eq!(data.len(), SIZE as usize);
    let elements = storage_data(data, Type::U32);
    let original = storage_data(data, Type::U32);
    let vectors = storage_data(data, Type::UVec4);
    let groups = storage_data(&[0u32; ROWS as usize], Type::U32);
    let restore = [
        ComputeFlow::new(
            vec![elements
                .element(instance_index())
                .assign(original.element(instance_index()))],
            SIZE as usize,
        ),
        ComputeFlow::new(
            vec![groups.element(instance_index()).assign(uint(0))],
            ROWS as usize,
        ),
    ];
    let passes = algorithm(algo, &elements, &groups, &vectors);
    let mode = if left { Display::Log2 } else { Display::First };
    let (node, mode) = uniform_settable(Type::F32, vec![mode as u32 as f64]);
    let (check, highlight) = uniform_settable(Type::F32, vec![0.]);
    let color = display(&elements, &groups, node, check);
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(color);
    let mut scene = Scene::new();
    scene.set_background(Color::from_hex(if left { 0x313131 } else { 0x212121 }));
    scene.add(&Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material));
    let aspect = (INNER_WIDTH / 2.) / INNER_HEIGHT;
    let mut camera = OrthographicCamera::new(-aspect, aspect, 1., -1., 0., 2.);
    camera.object.position.z = 1.;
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
        elements,
        groups,
        vectors,
        restore,
        highlight,
        mode,
        passes,
        step: 0,
        next_ms: 0.,
    }
}

pub fn init() -> App {
    with_input(&vec![1u32; SIZE as usize])
}

/// Use another corpus to exercise striding and lane mapping. As in the JS
/// example, the green validation state expects a sum of SIZE.
pub fn with_input(data: &[u32]) -> App {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.info_mut().auto_reset = false;
    let right = if renderer.features().contains(SUBGROUP_FEATURES) {
        Algorithm::Optimized
    } else {
        eprintln!("GPU subgroups unavailable, displaying workgroup reduction on the right");
        Algorithm::Workgroup
    };
    App {
        renderer,
        canvases: [
            canvas(data, true, Algorithm::Halve),
            canvas(data, false, right),
        ],
        panel: panel::Panel::new(),
        width: INNER_WIDTH,
        height: INNER_HEIGHT,
    }
}

impl Canvas {
    pub fn set_display(&mut self, display: Display) {
        self.mode.set(vec![display as u32 as f64]);
    }

    pub fn set_algorithm(&mut self, renderer: &mut Renderer, algo: Algorithm) {
        self.passes = algorithm(algo, &self.elements, &self.groups, &self.vectors);
        self.reset(renderer);
        self.step = 0;
        self.next_ms = 0.;
    }

    fn reset(&mut self, renderer: &mut Renderer) {
        for pass in &self.restore {
            renderer.compute(pass).unwrap();
        }
        self.highlight.set(vec![0.]);
    }

    fn tick(&mut self, renderer: &mut Renderer, now: f64) {
        if now < self.next_ms {
            return;
        }
        match self.step {
            0 => {
                for pass in &self.passes {
                    renderer.compute(pass).unwrap();
                }
            }
            1 => self.highlight.set(vec![1.]),
            _ => self.reset(renderer),
        }
        self.step = (self.step + 1) % 3;
        self.next_ms = now + 1000.;
    }
}
pub fn animate(app: &mut App) {
    app.renderer.info_mut().reset();
    let now = now_ms();
    for canvas in &mut app.canvases {
        canvas.tick(&mut app.renderer, now);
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
    app.panel
        .draw(&mut app.renderer, app.width, app.height, now);
    app.renderer.set_scissor_test(false);
}

/// Pointer position in logical pixels, relative to the top left.
pub fn pointer_move(app: &mut App, x: f64, y: f64) {
    app.panel.pointer(app.width, app.height, x, y, now_ms());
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
        .unwrap_or_else(|| "target/webgpu_compute_reduce.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
