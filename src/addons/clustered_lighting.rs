//! Forward+ point lighting from three.js ClusteredLightsNode. The CPU sorts
//! lights into depth ranges. A compute dispatch narrows each range to one
//! list per screen tile and depth slice, shared by shading and the inspector.
use crate::cameras::RenderCamera;
use crate::lights::LightKind;
use crate::materials::phong::distance_attenuation;
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::*;
use crate::nodes::{ComputeFlow, NodeRef, Type};
use crate::textures::DataTexture;
use crate::{ObjectRef, Vector3};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

const MAX_LIGHTS: usize = 1024;
const TILE: u32 = 32;
/// Exponential view-space depth slices, nearest first.
pub const Z_SLICES: u32 = 24;
/// Maximum number of one-based indices stored in a single cluster.
pub const MAX_PER_CLUSTER: u32 = 64;

/// Attach to `renderer.clustered_lighting` for perspective-camera views.
/// The default Three.js grid holds 1024 point lights. Shadow casters, lights
/// with custom color nodes and infinite-range lights stay on the regular path.
/// If you use a debug overlay, call set_size and rebuild it after a resize.
#[derive(Clone)]
pub struct ClusteredLighting(Rc<Grid>);

struct Grid {
    nx: u32,
    ny: u32,
    lights: DataTexture,
    ranges: DataTexture,
    indexes: StorageArray,
    // Shared by compute (which has no camera context) and shading.
    view: NodeRef,
    view_value: SettableValue,
    lens: NodeRef,
    lens_value: SettableValue,
    dispatch: ComputeFlow,
}

impl Hash for ClusteredLighting {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.lights.id().hash(state);
    }
}

impl std::fmt::Debug for ClusteredLighting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ClusteredLighting")
            .field(&self.dimensions())
            .finish()
    }
}

fn dimensions(width: u32, height: u32) -> (u32, u32) {
    (width.max(1).div_ceil(TILE), height.max(1).div_ceil(TILE))
}

impl ClusteredLighting {
    /// Allocate the cluster grid for a drawing buffer sized in pixels.
    pub fn new(width: u32, height: u32) -> Self {
        let (nx, ny) = dimensions(width, height);
        let lights = DataTexture::new_f32(vec![0.; MAX_LIGHTS * 8], MAX_LIGHTS as u32, 2);
        let ranges = DataTexture::new_f32(vec![0.; Z_SLICES as usize * 4], Z_SLICES, 1);
        let clusters = nx
            .checked_mul(ny)
            .and_then(|xy| xy.checked_mul(Z_SLICES))
            .filter(|n| *n <= u32::MAX / MAX_PER_CLUSTER)
            .expect("cluster grid exceeds the shader index range");
        // Same byte layout as the upstream vec4<i32> array, directly indexed
        // as scalars so individual writes need no read-modify-write.
        let indexes = instanced_array((clusters * MAX_PER_CLUSTER) as usize, Type::U32);
        let (view, view_value) = uniform_settable(Type::Mat4, vec![0.; 16]);
        let (lens, lens_value) = uniform_settable(Type::Vec4, vec![0.; 4]);
        let mut grid = Grid {
            nx,
            ny,
            lights,
            ranges,
            indexes,
            view,
            view_value,
            lens,
            lens_value,
            dispatch: ComputeFlow::new(Vec::new(), clusters as usize),
        };
        grid.dispatch = grid.compute(clusters);
        Self(Rc::new(grid))
    }

    /// Allocate new buffers only if the number of tiles changes.
    pub fn set_size(&mut self, width: u32, height: u32) {
        if dimensions(width, height) != (self.0.nx, self.0.ny) {
            *self = Self::new(width, height);
        }
    }

    /// Number of XY tiles and logarithmic Z slices.
    pub fn dimensions(&self) -> (u32, u32, u32) {
        (self.0.nx, self.0.ny, Z_SLICES)
    }

    /// Positive slots are one-based sorted light IDs. Zero ends a list.
    pub fn indices(&self) -> &StorageArray {
        &self.0.indexes
    }

    pub(crate) fn dispatch(&self) -> &ComputeFlow {
        &self.0.dispatch
    }

    /// Update the sorted data textures, returning a mask of the point lights
    /// to omit from the unrolled per-material shader.
    pub(crate) fn update(&self, lights: &[ObjectRef], camera: &dyn RenderCamera) -> Vec<bool> {
        let g = &self.0;
        let (near, far) = (camera.near(), camera.far());
        let view = camera.matrix_world_inverse();
        let projection = camera.projection_matrix();
        g.lens_value.set(vec![
            near,
            far,
            projection.elements[0],
            projection.elements[5],
        ]);
        g.view_value.set(view.elements.to_vec());
        let mut sorted = Vec::with_capacity(lights.len().min(MAX_LIGHTS));
        let mut mask = Vec::with_capacity(lights.len());
        for light in lights {
            let node = light.borrow();
            let data = node.light().expect("render list light");
            let eligible = data.kind == LightKind::Point
                && !node.cast_shadow
                && data.color_node.is_none()
                && data.distance > 0.;
            mask.push(eligible);
            if !eligible || sorted.len() == MAX_LIGHTS {
                continue;
            }
            let mut world = Vector3::ZERO;
            world.set_from_matrix_position(&node.matrix_world);
            let mut position = world;
            position.apply_matrix4(&view);
            // Three sorts on a Float32Array, preserving scene order on ties.
            sorted.push((
                position.z as f32,
                world,
                data.distance,
                data.light.color,
                data.light.intensity,
                data.decay,
            ));
        }
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Bumping a DataTexture version schedules a full upload. Camera
        // motion may change only the ranges, and a still frame changes neither.
        let packed = |i: usize| {
            let (_, p, radius, c, power, decay) = sorted[i];
            (
                [p.x as f32, p.y as f32, p.z as f32, radius as f32],
                [
                    (c.r * power) as f32,
                    (c.g * power) as f32,
                    (c.b * power) as f32,
                    decay as f32,
                ],
            )
        };
        let changed = g.lights.with_f32(|data| {
            (0..sorted.len()).any(|i| {
                let (position, color) = packed(i);
                let j = 4 * i;
                let k = j + MAX_LIGHTS * 4;
                data[j..j + 4] != position || data[k..k + 4] != color
            })
        });
        if changed {
            g.lights.with_f32_mut(|data| {
                for i in 0..sorted.len() {
                    let (position, color) = packed(i);
                    let j = 4 * i;
                    let k = j + MAX_LIGHTS * 4;
                    data[j..j + 4].copy_from_slice(&position);
                    data[k..k + 4].copy_from_slice(&color);
                }
            });
        }
        let mut ranges = [0.; Z_SLICES as usize * 4];
        let depth = |z: u32| -near * (far / near).powf(f64::from(z) / f64::from(Z_SLICES));
        for z in 0..Z_SLICES {
            let (front, back) = (depth(z), depth(z + 1));
            let mut start = None;
            let mut end = 0;
            for (i, &(vz, _, radius, ..)) in sorted.iter().enumerate() {
                if f64::from(vz) + radius >= back && f64::from(vz) - radius <= front {
                    start.get_or_insert(i);
                    end = i + 1;
                }
            }
            let a = z as usize * 4;
            ranges[a] = start.unwrap_or(0) as f32;
            ranges[a + 1] = end as f32;
        }
        if g.ranges.with_f32(|old| old != ranges) {
            g.ranges.with_f32_mut(|data| data.copy_from_slice(&ranges));
        }
        mask
    }

    /// Count the lights in a chosen slice at this fragment's XY tile.
    pub fn light_count(&self, slice: NodeRef) -> NodeRef {
        let count = to_var(None, int(0));
        let scan = self
            .0
            .for_each(slice.clamp(int(0), int(i64::from(Z_SLICES - 1))), |_| {
                vec![count.assign(count.add(int(1)))]
            });
        block(vec![count.clone(), scan], count)
    }

    pub(crate) fn direct(&self, emit: impl FnOnce(NodeRef, NodeRef, &mut Vec<NodeRef>)) -> NodeRef {
        let g = &self.0;
        let depth = position_view().z().negate().div(g.lens.x());
        let scale = float(1.).div(log(g.lens.y().div(g.lens.x())));
        let slice = log(depth)
            .mul(scale)
            .mul(float(Z_SLICES))
            .floor()
            .clamp(0., float(Z_SLICES - 1))
            .to(Type::I32);
        g.for_each(slice, |index| {
            let point = to_var(None, texel(&g.lights, index.clone(), 0));
            let vector = to_var(None, g.view_position(&point).sub(position_view()));
            let intersects = vector
                .dot(vector.clone())
                .less_than_equal(point.w().mul(point.w()));
            let data = to_var(None, texel(&g.lights, index, 1));
            let atten = distance_attenuation(length(vector.clone()), point.w(), data.w());
            let mut illuminate = Vec::new();
            emit(vector.normalize(), data.xyz().mul(atten), &mut illuminate);
            vec![if_then(intersects, illuminate)]
        })
    }
}

fn texel(map: &DataTexture, x: NodeRef, row: i64) -> NodeRef {
    texture_load_texel(map, ivec2(x.to(Type::I32), int(row)), Type::Vec4)
}

impl Grid {
    fn view_position(&self, point: &NodeRef) -> NodeRef {
        self.view.mul(vec4_join(vec![point.xyz(), float(1.)])).xyz()
    }

    fn for_each(&self, slice: NodeRef, body: impl FnOnce(NodeRef) -> Vec<NodeRef>) -> NodeRef {
        let tile = screen_coordinate().div(float(TILE)).floor().to(Type::UVec2);
        let start = tile
            .x()
            .add(tile.y().mul(uint(self.nx)))
            .add(slice.to(Type::U32).mul(uint(self.nx * self.ny)))
            .mul(uint(MAX_PER_CLUSTER));
        loop_n("i", int(i64::from(MAX_PER_CLUSTER)), |i| {
            let slot = to_var(None, self.indexes.element(start.add(i.to(Type::U32))));
            let mut statements = vec![if_then(slot.equal(uint(0)), vec![break_loop()])];
            statements.extend(body(slot.sub(uint(1))));
            statements
        })
    }

    fn compute(&self, clusters: u32) -> ComputeFlow {
        let id = instance_index();
        let x = id.modulo(uint(self.nx)).to(Type::F32);
        let y = id.div(uint(self.nx)).modulo(uint(self.ny)).to(Type::F32);
        let z = id.div(uint(self.nx * self.ny));
        let depth = |n: NodeRef| {
            self.lens.x().mul(
                self.lens
                    .y()
                    .div(self.lens.x())
                    .pow(n.to(Type::F32).mul(1. / f64::from(Z_SLICES))),
            )
        };
        let near = depth(z.clone());
        let far = depth(z.add(uint(1)));
        // The eight view-space corners enclose an AABB. Looking down -Z,
        // screen y increases downwards, so the lower bound uses the next row.
        let scale = vec2_join(vec![
            float(1.).div(self.lens.z()),
            float(1.).div(self.lens.w()),
        ]);
        let corner = |x: NodeRef, y: NodeRef| {
            vec2_join(vec![
                x.mul(2. / f64::from(self.nx)).sub(1.),
                float(1.).sub(y.mul(2. / f64::from(self.ny))),
            ])
        };
        let lo = corner(x.clone(), y.add(1.));
        let hi = corner(x.add(1.), y);
        let a = near.mul(scale.clone());
        let b = far.mul(scale);
        let min_corner = vec3_join(vec![lo.mul(a.clone()).min(lo.mul(b.clone())), far.negate()]);
        let max_corner = vec3_join(vec![hi.mul(a).max(hi.mul(b)), near.negate()]);
        let base = id.mul(uint(MAX_PER_CLUSTER));
        let clear = loop_n("i", int(i64::from(MAX_PER_CLUSTER)), |i| {
            vec![self
                .indexes
                .element(base.add(i.to(Type::U32)))
                .assign(uint(0))]
        });
        let count = to_var(None, uint(0));
        let range = to_var(None, texel(&self.ranges, z, 0));
        let scan = loop_n("i", int(MAX_LIGHTS as i64), |i| {
            let index = range.x().to(Type::I32).add(i.clone());
            let done = count
                .greater_than_equal(uint(MAX_PER_CLUSTER))
                .or(index.greater_than_equal(range.y().to(Type::I32)));
            let point = to_var(None, texel(&self.lights, index.clone(), 0));
            let center = self.view_position(&point);
            let offset = center.sub(center.min(max_corner).max(min_corner));
            let hit = offset
                .dot(offset.clone())
                .less_than_equal(point.w().mul(point.w()));
            vec![
                if_then(done, vec![break_loop()]),
                if_then(
                    hit,
                    vec![
                        self.indexes
                            .element(base.add(count.clone()))
                            .assign(index.to(Type::U32).add(uint(1))),
                        count.assign(count.add(uint(1))),
                    ],
                ),
            ]
        });
        ComputeFlow::new(vec![clear, count, range, scan], clusters as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, PerspectiveCamera, PointLight};

    #[test]
    fn stable_depth_ranges_ignore_unbounded_and_shadow_casting_lights() {
        let grid = ClusteredLighting::new(800, 500);
        let camera = PerspectiveCamera::new(50., 1.6, 1., 200.);
        let light = |x, z, range| {
            let light = PointLight::new(Color::default(), 1., range);
            light.borrow_mut().position.set(x, 0., z);
            light.borrow_mut().update_matrix_world(None);
            light
        };
        let shadowed = light(1., -10., 1.);
        shadowed.borrow_mut().cast_shadow = true;
        let inputs = [
            light(0., -2., 0.25),
            shadowed,
            light(2., -10., 0.),
            light(3., -25., 0.5),
            light(4., -25., 0.5),
        ];
        assert_eq!(
            grid.update(&inputs, &camera),
            vec![true, false, false, true, true]
        );
        grid.0.lights.with_f32(|data| {
            assert_eq!([data[0], data[4], data[8]], [3., 4., 0.]);
        });
        grid.0.ranges.with_f32(|data| {
            assert_eq!(&data[..2], &[0., 0.]); // First slice ends before either sphere.
            assert_eq!(&data[12..14], &[2., 3.]); // Slice 3 spans depth 2.
            assert_eq!(&data[56..58], &[0., 2.]); // Slice 14 spans depth 25.
        });
        let versions = || {
            (
                grid.0.lights.borrow().version,
                grid.0.ranges.borrow().version,
            )
        };
        let initial = versions();
        grid.update(&inputs, &camera);
        assert_eq!(versions(), initial);
        inputs[0].borrow_mut().light_mut().unwrap().light.intensity += 1.;
        grid.update(&inputs, &camera);
        assert_eq!(versions(), (initial.0 + 1, initial.1));
        grid.update(&[], &camera);
        assert_eq!(versions().1, initial.1 + 1);
        grid.0
            .ranges
            .with_f32(|data| assert!(data.iter().all(|&x| x == 0.)));
    }

    #[test]
    fn partial_tiles_round_up_and_the_overlay_reuses_the_buffer_within_a_tile() {
        let mut grid = ClusteredLighting::new(800, 500);
        let original = grid.indices().id();
        grid.set_size(799, 512);
        assert_eq!(grid.indices().id(), original);
        grid.set_size(801, 513);
        assert_ne!(grid.indices().id(), original);
        assert_eq!(grid.dimensions(), (26, 17, 24));
    }
}
