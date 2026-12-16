// The 100 x 100 x 200 cell grid in webgpu_volume_fire. Keep two fixed sets of
// read/write bindings instead of rebuilding a shader after each dye swap.
use super::noise::Noise;
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::textures::Wrapping;
use three_rs::{Data3DTexture, Renderer};

const W: u32 = 100;
const H: u32 = 100;
const D: u32 = 200;
const CELLS: usize = (W * H * D) as usize;
const TEXEL: [[f64; 3]; 3] = [
    [1. / W as f64, 0., 0.],
    [0., 1. / H as f64, 0.],
    [0., 0., 1. / D as f64],
];

fn grid_size() -> NodeRef {
    vec3(W, H, D)
}
fn world_size() -> NodeRef {
    vec3(12., 12., 24.)
}
pub fn uvw(p: NodeRef) -> NodeRef {
    p.sub(vec3(0., 6., 0.)).div(world_size()).add(0.5)
}
pub fn edge_weight(uv: NodeRef, width: f64) -> NodeRef {
    let edge = to_const(None, uv.min(vec3s(1.).sub(uv.clone())));
    smoothstep(0., width, edge.x().min(edge.y().min(edge.z())))
}
fn volume() -> Data3DTexture {
    let map = Data3DTexture::storage(W, H, D);
    map.set_format(wgpu::TextureFormat::Rgba16Float);
    map
}

pub struct Input {
    pub node: NodeRef,
    value: SettableValue,
}
impl Input {
    pub fn new(ty: Type, values: Vec<f64>) -> Self {
        let (node, value) = uniform_settable(ty, values);
        Self { node, value }
    }
    pub fn scalar(value: f64) -> Self {
        Self::new(Type::F32, vec![value])
    }
    pub fn set(&self, value: f64) {
        self.value.set(vec![value]);
    }
    pub fn value(&self) -> f64 {
        self.value.get()[0]
    }
    pub fn set_vec(&self, value: impl Into<Vec<f64>>) {
        self.value.set(value.into());
    }
}

pub struct Controls {
    pub dt: Input,
    pub time: Input,
    pub cooling: Input,
    pub dissipation: Input,
    pub turbulence: Input,
    pub position: Input,
    pub matrix: Input,
    pub speed: Input,
    pub velocity: Input,
    pub temperature: Input,
    pub density: Input,
}
impl Controls {
    pub fn new() -> Self {
        Self {
            dt: Input::scalar(0.016),
            time: Input::scalar(0.),
            cooling: Input::scalar(1.),
            dissipation: Input::scalar(0.4),
            turbulence: Input::scalar(3.2),
            position: Input::new(Type::Vec3, vec![0.; 3]),
            matrix: Input::new(Type::Mat4, vec![0.; 16]),
            speed: Input::scalar(0.),
            velocity: Input::new(Type::Vec3, vec![0.; 3]),
            temperature: Input::scalar(5.5),
            density: Input::scalar(7.),
        }
    }
}

#[derive(Clone)]
pub struct Fields {
    pub velocity: Data3DTexture,
    pub dye: [Data3DTexture; 2],
    pub read_b: NodeRef,
}

impl Fields {
    pub fn sample(&self, coord: NodeRef) -> NodeRef {
        self.read_b.select(
            texture_3d_level(&self.dye[1], coord.clone(), 0.),
            texture_3d_level(&self.dye[0], coord, 0.),
        )
    }
}

pub struct Fluid {
    pub fields: Fields,
    pub controls: Controls,
    pub current: usize,
    pub steps: u64,
    select: SettableValue,
    advect_velocity: [ComputeFlow; 2],
    divergence: ComputeFlow,
    jacobi: [ComputeFlow; 2],
    project: ComputeFlow,
    advect_dye: [ComputeFlow; 2],
    emit: [ComputeFlow; 2],
}

fn dispatch(name: &str, write: &Data3DTexture, f: impl FnOnce(NodeRef) -> NodeRef) -> ComputeFlow {
    let i = instance_index();
    let coord = to_const(
        None,
        vec3_join(vec![
            i.modulo(uint(W)),
            i.div(uint(W)).modulo(uint(H)),
            i.div(uint(W * H)),
        ]),
    );
    let uv = to_const(None, coord.add(0.5).div(grid_size()));
    let store = texture_store(&storage_texture_3d(write), coord, f(uv));
    let mut flow = ComputeFlow::new(vec![store], CELLS);
    flow.name = Some(name.to_owned());
    flow
}

fn curl(noise: &Noise, uv: NodeRef) -> NodeRef {
    let p = uv.mul(vec3(1., 1., 2.));
    let [[xm, xp], [ym, yp], [zm, zp]] =
        [[0.01, 0., 0.], [0., 0.01, 0.], [0., 0., 0.01]].map(|[x, y, z]| {
            let delta = vec3(x, y, z);
            [p.sub(delta.clone()), p.add(delta)].map(|v| to_const(None, noise.vector(v.mul(10.))))
        });
    let x = yp.z().sub(ym.z()).sub(zp.y()).add(zm.y());
    let y = zp.x().sub(zm.x()).sub(xp.z()).add(xm.z());
    let z = xp.y().sub(xm.y()).sub(yp.x()).add(ym.x());
    vec4_join(vec![vec3_join(vec![x, y, z]).mul(5.), float(0.)])
}

fn backtrace(uv: &NodeRef, velocity: &Data3DTexture, dt: &NodeRef) -> NodeRef {
    let v = texture_3d_level(velocity, uv.clone(), 0.).xyz();
    uv.sub(v.div(world_size()).mul(dt.clone()))
}

fn velocity(
    u: &Controls,
    fields: &Fields,
    index: usize,
    curl: &Data3DTexture,
    uv: NodeRef,
) -> NodeRef {
    let dt = &u.dt.node;
    let t = &u.time.node;
    let prev = backtrace(&uv, &fields.velocity, dt);
    let v = to_var(None, texture_3d_level(&fields.velocity, prev, 0.).xyz());
    let dye = to_const(None, texture_3d_level(&fields.dye[index], uv.clone(), 0.));
    let force = dye.y().mul(3.).sub(dye.x().mul(0.15)).mul(12.);
    let buoyancy = vec3_join(vec![float(0.), force, float(0.)]);
    let noise = |base: NodeRef, y: NodeRef, z: NodeRef| {
        let coord = base.add(vec3_join(vec![float(0.), y, z]).div(10.));
        texture_3d_level(curl, coord, 0.).xyz()
    };
    let age = dye.z();
    let thermal = noise(uv.clone(), age.mul(-0.6), age.mul(0.13))
        .mul(&u.turbulence.node)
        .mul(dye.y())
        .mul(exp(age.mul(-0.1)));
    let ambient = noise(uv.mul(0.5), t.mul(0.25), t.mul(0.06))
        .mul(u.turbulence.node.mul(0.2))
        .mul(dye.x());
    let turbulence = thermal.add(ambient).mul(12.);
    let world = uv.sub(0.5).mul(world_size()).add(vec3(0., 6., 0.));
    let dist = distance(world, u.position.node.clone());
    let gust = noise(uv.clone(), t.mul(0.5), float(0.))
        .mul(&u.turbulence.node)
        .mul(&u.speed.node);
    let wind = u
        .velocity
        .node
        .mul(6.5)
        .add(gust)
        .mul(dt.clone())
        .mul(smoothstep(0., 1., dist.one_minus()));
    let statements = vec![
        v.clone(),
        v.add_assign(buoyancy.mul(dt.clone())),
        v.add_assign(turbulence.mul(dt.clone())),
        v.mul_assign(dt.mul(0.25).one_minus().max(0.)),
        if_then(dist.less_than(1.), vec![v.add_assign(wind)]),
        v.mul_assign(edge_weight(uv, 0.08)),
    ];
    block(statements, vec4_join(vec![v, float(0.)]))
}

fn neighbors(map: &Data3DTexture, uv: &NodeRef) -> [[NodeRef; 2]; 3] {
    TEXEL.map(|[x, y, z]| {
        let d = vec3(x, y, z);
        [uv.add(d.clone()), uv.sub(d)].map(|c| texture_3d_level(map, c, 0.))
    })
}

fn emit(
    vertices: &StorageArray,
    u: &Controls,
    read: &Data3DTexture,
    write: &Data3DTexture,
) -> ComputeFlow {
    let pos = vertices.element(instance_index());
    let world = u
        .matrix
        .node
        .mul(vec4_join(vec![pos.clone(), float(1.)]))
        .xyz();
    let uv = to_const(None, uvw(world));
    let valid = uv
        .greater_than_equal(0.)
        .all()
        .and(uv.less_than_equal(1.).all());
    let time = &u.time.node;
    let noise = pos
        .mul(9.)
        .add(vec3_join(vec![float(0.), time.mul(-2.5), time.mul(0.7)]));
    let flicker = mx_noise_float(noise, 0.5, 0.5);
    let base = u
        .temperature
        .node
        .greater_than(0.)
        .select(float(1.), float(0.));
    let factor = base.add(u.speed.node.mul(0.25));
    let emission = |amount: &NodeRef| {
        amount
            .mul(1. / 120.)
            .mul(flicker.mul(0.85).add(0.15))
            .mul(factor.clone())
    };
    let density = to_const(None, emission(&u.density.node));
    let value = to_const(None, texture_3d_level(read, uv.clone(), 0.));
    let total = to_const(None, value.x().add(density.clone()));
    let temp = value.y().add(emission(&u.temperature.node)).clamp(0., 12.);
    let age = mix(value.z(), float(0.), density.div(total.max(0.001)));
    let store = texture_store(
        &storage_texture_3d(write),
        uv.mul(grid_size()),
        vec4_join(vec![total, temp, age, float(1.)]),
    );
    let mut flow = ComputeFlow::new(
        vec![if_then(
            valid,
            vec![if_then(density.greater_than(0.), vec![store])],
        )],
        vertices.count(),
    );
    flow.name = Some("emitTeapot".into());
    flow
}

impl Fluid {
    pub fn new(renderer: &mut Renderer, noise: &Noise, vertices: &[f32]) -> Self {
        let controls = Controls::new();
        let (select_node, select) = uniform_settable(Type::F32, vec![0.]);
        let fields = Fields {
            velocity: volume(),
            dye: [volume(), volume()],
            read_b: select_node.greater_than(0.),
        };
        let curl_map = volume();
        curl_map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat, Wrapping::Repeat);
        let curl_pass = dispatch("computeCurlNoise", &curl_map, |uv| curl(noise, uv));
        renderer.compute(&curl_pass).unwrap();
        let intermediate = volume();
        let div = volume();
        let pressure = [volume(), volume()];
        let advect_velocity = [0, 1].map(|index| {
            dispatch("advectVelocity", &intermediate, |uv| {
                velocity(&controls, &fields, index, &curl_map, uv)
            })
        });
        let divergence = dispatch("divergence", &div, |uv| {
            let [[r, l], [up, d], [f, b]] = neighbors(&intermediate, &uv);
            let value = r
                .x()
                .sub(l.x())
                .add(up.y().sub(d.y()))
                .add(f.z().sub(b.z()))
                .mul(0.5);
            vec4_join(vec![value, vec3s(0.)])
        });
        let jacobi = [0, 1].map(|index| {
            dispatch(
                ["jacobiAB", "jacobiBA"][index],
                &pressure[1 - index],
                |uv| {
                    let sum = neighbors(&pressure[index], &uv)
                        .into_iter()
                        .flatten()
                        .map(|n| n.x())
                        .reduce(|a, b| a.add(b))
                        .unwrap();
                    let rhs = texture_3d_level(&div, uv, 0.).x();
                    vec4_join(vec![sum.sub(rhs).div(6.), vec3s(0.)])
                },
            )
        });
        let project = dispatch("project", &fields.velocity, |uv| {
            let gradient = vec3_join(
                neighbors(&pressure[0], &uv)
                    .map(|[a, b]| a.x().sub(b.x()))
                    .to_vec(),
            )
            .mul(0.5);
            let v = texture_3d_level(&intermediate, uv, 0.).xyz().sub(gradient);
            vec4_join(vec![v, float(0.)])
        });
        let advect_dye = [0, 1].map(|index| {
            dispatch("advectDye", &fields.dye[1 - index], |uv| {
                let prev = to_const(None, backtrace(&uv, &fields.velocity, &controls.dt.node));
                let sample = to_const(None, texture_3d_level(&fields.dye[index], prev.clone(), 0.));
                let decay = |rate: &NodeRef| rate.mul(&controls.dt.node).one_minus().max(0.);
                let density = sample.x().mul(decay(&controls.dissipation.node));
                let temp = sample.y().mul(decay(&controls.cooling.node)).clamp(0., 12.);
                let nearest = prev.mul(grid_size()).floor().add(0.5).div(grid_size());
                let old_age = texture_3d_level(&fields.dye[index], nearest, 0.).z();
                let age = density
                    .less_than_equal(0.01)
                    .select(float(0.), old_age.add(&controls.dt.node));
                vec4_join(vec![density, temp, age, float(1.)])
            })
        });
        let vertices = storage_f32(vertices, Type::Vec3).to_read_only();
        let emit = [0, 1].map(|index| {
            emit(
                &vertices,
                &controls,
                &fields.dye[index],
                &fields.dye[1 - index],
            )
        });
        Self {
            fields,
            controls,
            current: 0,
            steps: 0,
            select,
            advect_velocity,
            divergence,
            jacobi,
            project,
            advect_dye,
            emit,
        }
    }
    pub fn step(&mut self, renderer: &mut Renderer) {
        for stage in [
            &self.advect_velocity[self.current],
            &self.divergence,
            &self.jacobi[0],
            &self.jacobi[1],
            &self.project,
            &self.advect_dye[self.current],
            &self.emit[self.current],
        ] {
            renderer.compute(stage).unwrap();
        }
        self.current = 1 - self.current;
        self.select.set(vec![self.current as f64]);
        self.steps += 1;
    }
}
