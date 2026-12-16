//! Hierarchical Z-buffer. Max depth in a 2x2 block guarantees a sphere is
//! hidden only if even its nearest point lies behind the whole block.
use super::Settings;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{ComputeFlow, NodeRef, Type};
use three_rs::textures::DepthTexture;

pub struct Pyramid {
    pub values: StorageArray,
    pub kernels: Vec<ComputeFlow>,
    table: UniformArray,
}

impl Pyramid {
    pub fn new(width: u32, height: u32, depth: &DepthTexture) -> Self {
        let mut source = (0, width, height);
        let mut cells = 0;
        let mut layers = Vec::new();
        let mut layout = Vec::new();
        for _ in 0..16 {
            let (w, h) = (source.1.div_ceil(2), source.2.div_ceil(2));
            let current = (cells, w, h);
            layout.extend([f64::from(cells), f64::from(w), f64::from(h), 0.]);
            layers.push((source, current));
            cells += w * h;
            if (w, h) == (1, 1) {
                break;
            }
            source = current;
        }
        let table = uniform_array_live(layers.len(), move || layout.clone());
        let values = storage_f32(&vec![1.; cells as usize], Type::F32);
        let mut kernels = Vec::new();
        for (level, ((from, sw, sh), (base, w, h))) in layers.into_iter().enumerate() {
            let i = instance_index();
            let x = i.modulo(uint(w)).mul(uint(2));
            let y = i.div(uint(w)).mul(uint(2));
            let mut max = float(0.);
            for dy in 0..2 {
                for dx in 0..2 {
                    let sx = x.add(uint(dx)).min(uint(sw - 1));
                    let sy = y.add(uint(dy)).min(uint(sh - 1));
                    let sample = if level == 0 {
                        depth_texture_load(depth, ivec2(sx.to(Type::I32), sy.to(Type::I32)))
                    } else {
                        values.element(uint(from).add(sy.mul(uint(sw))).add(sx))
                    };
                    max = max.max(sample);
                }
            }
            kernels.push(ComputeFlow::new(
                vec![values.element(uint(base).add(i)).assign(max)],
                (w * h) as usize,
            ));
        }
        Self {
            values,
            kernels,
            table,
        }
    }

    pub fn occluded(
        &self,
        center: NodeRef,
        radius: NodeRef,
        cot: NodeRef,
        settings: &Settings,
    ) -> NodeRef {
        let to_camera = settings.previous_camera.sub(center.clone());
        let dist = to_var(None, length(to_camera.clone()));
        let near = center.add(to_camera.div(dist.clone()).mul(radius.clone()));
        let project = |p| {
            to_var(
                None,
                settings.previous_matrix.mul(vec4_join(vec![p, float(1.)])),
            )
        };
        let closest = project(near);
        let clip = project(center);
        let ndc = clip.xy().div(clip.w());
        let size = radius
            .mul(cot)
            .mul(settings.size.y())
            .div(4.)
            .div(dist.clone());
        let level = ceil(log2(size.mul(2.).max(1.))).clamp(0., (self.kernels.len() - 1) as f64);
        let info = to_var(
            None,
            self.table.element_vec4(level.to_uint()).to(Type::UVec4),
        );
        let texel = |axis: NodeRef, extent: NodeRef| {
            let max = extent.sub(uint(1));
            let coord = axis
                .mul(extent.to_float())
                .sub(0.5)
                .clamp(0., max.to_float())
                .to_uint();
            [coord.clone(), coord.add(uint(1)).min(max)]
        };
        let xs = texel(ndc.x().mul(0.5).add(0.5), info.y());
        let ys = texel(float(0.5).sub(ndc.y().mul(0.5)), info.z());
        let read = |x: usize, y: usize| {
            self.values
                .element(info.x().add(ys[y].mul(info.y())).add(xs[x].clone()))
        };
        let max = read(0, 0).max(read(1, 0)).max(read(0, 1).max(read(1, 1)));
        dist.greater_than(radius.mul(2.))
            .and(closest.w().greater_than(0.))
            .and(clip.w().greater_than(0.))
            .and(
                closest
                    .z()
                    .div(closest.w())
                    .greater_than(max.add(settings.bias.clone())),
            )
    }
}
