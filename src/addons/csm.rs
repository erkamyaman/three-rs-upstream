//! Directional cascaded shadow maps.
//! Mirrors `examples/jsm/csm/CSMFrustum.js` and `CSMShadowNode.js`.
//! The caller renders the maps before the camera pass and installs
//! [`CsmShadowNode::node`] on the existing directional light.

use crate::lights::{
    pcf_shadow_filter, LightShadow, ShadowCamera, ShadowFilterInputs, ShadowFilterMap,
};
use crate::materials::{shadow_material, MeshBasicNodeMaterial};
use crate::math::{Box3, Matrix4, Vector3};
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    block, camera_near, float, if_then, mix, normal_world, position_view, position_world,
    shadow_bias, shadow_intensity, shadow_normal_bias, to_const, to_var, uniform_settable,
    vec3_join, vec4_join, view_z_to_orthographic_depth,
};
use crate::nodes::{NodeRef, Type};
use crate::textures::{DepthTexture, TextureFilter};
use crate::{Color, RenderCamera, RenderTarget, Renderer, Scene};

/// How the viewing frustum is split along its depth axis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SplitMode {
    /// Equal distances between all planes.
    Uniform,
    /// Equal ratios between consecutive plane distances.
    Logarithmic,
    /// Midpoint of each uniform and logarithmic split.
    #[default]
    Practical,
}

/// `CSMShadowNode._getBreaks()`, including the far endpoint.
pub fn breaks(mode: SplitMode, near: f64, far: f64, count: usize) -> Vec<f64> {
    assert!(count > 0 && near > 0. && far > near);
    let mut splits = Vec::with_capacity(count);
    for i in 1..count {
        let u = (near + (far - near) * i as f64 / count as f64) / far;
        let l = near * (far / near).powf(i as f64 / count as f64) / far;
        splits.push(match mode {
            SplitMode::Uniform => u,
            SplitMode::Logarithmic => l,
            SplitMode::Practical => 0.5 * u + 0.5 * l,
        });
    }
    splits.push(1.);
    splits
}

/// Four corners of each clip plane, in the camera's local coordinates.
#[derive(Clone, Copy, Debug)]
pub struct CsmFrustum {
    /// Near corners in clockwise order starting from the top right.
    pub near: [Vector3; 4],
    /// Far corners in the same order as the near plane.
    pub far: [Vector3; 4],
}

impl CsmFrustum {
    /// Unproject clip coordinates and limit the far plane to `max_far`.
    pub fn from_camera(camera: &dyn RenderCamera, max_far: f64) -> Self {
        let inverse = camera.projection_matrix_inverse();
        let corners = |z| {
            [(1., 1.), (1., -1.), (-1., -1.), (-1., 1.)].map(|(x, y)| {
                let mut p = Vector3::new(x, y, z);
                p.apply_matrix4(&inverse);
                p
            })
        };
        let near_z = match camera.coordinate_system() {
            crate::math::CoordinateSystem::WebGpu => 0.,
            crate::math::CoordinateSystem::WebGl => -1.,
        };
        let mut far = corners(1.);
        for p in &mut far {
            let factor = (max_far / p.z.abs()).min(1.);
            if camera.is_orthographic_camera() {
                p.z *= factor;
            } else {
                p.multiply_scalar(factor);
            }
        }
        Self {
            near: corners(near_z),
            far,
        }
    }

    /// Return the region between two normalized split distances.
    pub fn slice(&self, start: f64, end: f64) -> Self {
        let near = self.near[0].z;
        let far = self.far[0].z;
        let plane = |t: f64| {
            let alpha = (t * far - near) / (far - near);
            std::array::from_fn(|i| {
                let mut p = Vector3::ZERO;
                p.lerp_vectors(&self.near[i], &self.far[i], alpha);
                p
            })
        };
        Self {
            near: if start == 0. { self.near } else { plane(start) },
            far: if end == 1. { self.far } else { plane(end) },
        }
    }
}

struct Cascade {
    shadow: LightShadow,
    target: RenderTarget,
    matrix: SettableValue,
    interval: SettableValue,
}

pub(super) fn filtered(
    index: usize,
    cascade: usize,
    matrix: NodeRef,
    depth: DepthTexture,
) -> NodeRef {
    let world = position_world().add(normal_world().mul(shadow_normal_bias(index)));
    let projected = matrix.mul(vec4_join(vec![world, float(1.)]));
    let p = projected.xyz().div(projected.w());
    let coord = to_const(
        None,
        vec3_join(vec![
            p.x(),
            p.y().one_minus(),
            p.z().add(shadow_bias(index).mul((cascade + 1) as f64)),
        ]),
    );
    let inside = coord
        .x()
        .greater_than_equal(0.)
        .and(coord.x().less_than_equal(1.))
        .and(coord.y().greater_than_equal(0.))
        .and(coord.y().less_than_equal(1.))
        .and(coord.z().less_than_equal(1.));
    let factor = pcf_shadow_filter(&ShadowFilterInputs {
        index,
        map: ShadowFilterMap::Depth(depth),
        shadow_coord: coord,
        dp: None,
    });
    inside.select(factor, float(1.))
}

/// Per-camera set of stabilized shadow maps for a directional light.
pub struct CsmShadowNode {
    /// How to distribute the map boundaries along the view direction.
    pub mode: SplitMode,
    /// Limit of shadow coverage in world units along the view direction.
    pub max_far: f64,
    /// Distance added before the closest slice vertex along the light direction.
    pub light_margin: f64,
    cascades: Vec<Cascade>,
    shadow_far: SettableValue,
    node: NodeRef,
    fade: bool,
    material: Option<MeshBasicNodeMaterial>,
}

impl CsmShadowNode {
    /// `light_index` is the index in the renderer's light list sorted by ID.
    /// All cascades use the source light's map size and PCF tap radius.
    pub fn new(light_index: usize, light: &LightShadow, count: usize, fade: bool) -> Self {
        assert!(count > 0 && light.camera.is_orthographic());
        let (far, shadow_far) = uniform_settable(Type::F32, vec![1.]);
        let linear = to_const(
            None,
            view_z_to_orthographic_depth(position_view().z(), camera_near(), far),
        );
        let result = to_var(None, float(1.));
        let mut statements = vec![result.clone()];
        let mut cascades = Vec::with_capacity(count);
        for i in 0..count {
            let target = RenderTarget::new(light.map_size.x as u32, light.map_size.y as u32);
            let depth = DepthTexture::new();
            depth.set_filters(TextureFilter::Linear, TextureFilter::Linear);
            target.set_depth_texture(depth.clone());
            let (transform, matrix) =
                uniform_settable(Type::Mat4, Matrix4::identity().elements.to_vec());
            let (span, interval) = uniform_settable(Type::Vec2, vec![0., 1.]);
            let sample = mix(
                float(1.),
                filtered(light_index, i, transform, depth),
                shadow_intensity(light_index),
            );
            let (mut lo, mut hi) = (span.x(), span.y());
            let update = if fade {
                let middle = lo.add(hi.clone()).mul(0.5);
                let edge = linear
                    .less_than(middle.clone())
                    .select(lo.clone(), hi.clone());
                let margin = edge.pow(2.).mul(0.25);
                lo = lo.sub(margin.mul(0.5));
                if i + 1 != count {
                    hi = hi.add(margin.mul(0.5));
                }
                let dist = linear.sub(lo.clone()).min(hi.sub(linear.clone()));
                let mut ratio = dist.div(margin).saturate();
                if i == 0 {
                    ratio = linear.greater_than(middle).select(ratio, float(1.));
                }
                result.sub_assign(sample.one_minus().mul(ratio))
            } else {
                result.assign(sample)
            };
            let applies = linear
                .greater_than_equal(lo)
                .and(linear.less_than_equal(hi));
            statements.push(if_then(applies, vec![update]));
            cascades.push(Cascade {
                shadow: light.clone(),
                target,
                matrix,
                interval,
            });
        }
        Self {
            mode: SplitMode::Practical,
            max_far: 100000.,
            light_margin: 200.,
            cascades,
            shadow_far,
            node: block(statements, result),
            fade,
            material: Some(shadow_material(&MeshBasicNodeMaterial::new())),
        }
    }

    /// Shadow visibility to install on the source light.
    pub fn node(&self) -> NodeRef {
        self.node.clone()
    }

    /// Depth targets from the nearest to the farthest cascade.
    pub fn targets(&self) -> impl Iterator<Item = &RenderTarget> {
        self.cascades.iter().map(|cascade| &cascade.target)
    }

    /// Per-slice cameras and shadow matrices in split order.
    pub fn shadows(&self) -> impl Iterator<Item = &LightShadow> {
        self.cascades.iter().map(|cascade| &cascade.shadow)
    }

    /// Update the intervals, fit a square around each frustum slice and
    /// stabilize its light-space center in whole increments of shadow texels.
    pub fn update(&mut self, camera: &dyn RenderCamera, position: Vector3, target: Vector3) {
        let far = camera.far().min(self.max_far);
        let splits = breaks(self.mode, camera.near(), far, self.cascades.len());
        self.shadow_far.set(vec![far]);
        let frustum = CsmFrustum::from_camera(camera, far);
        let mut orient = Matrix4::identity();
        orient.look_at(&position, &target, &Vector3::new(0., 1., 0.));
        let mut view_to_light = orient;
        view_to_light.invert().multiply(&camera.matrix_world());
        let mut direction = target;
        direction.sub(&position).normalize();
        let mut start = 0.;
        for (cascade, end) in self.cascades.iter_mut().zip(splits) {
            let slice = frustum.slice(start, end);
            cascade.interval.set(vec![start, end]);
            start = end;
            let mut width = slice.far[0]
                .distance_to(&slice.far[2])
                .max(slice.far[0].distance_to(&slice.near[2]));
            if self.fade {
                let range = camera.far().max(self.max_far) - camera.near();
                width += 0.25 * (slice.far[0].z / range).powi(2) * range;
            }
            let mut bounds = Box3::default();
            for mut p in slice.near.into_iter().chain(slice.far) {
                bounds.expand_by_point(p.apply_matrix4(&view_to_light));
            }
            let mut center = bounds.get_center();
            let shadow = &mut cascade.shadow;
            let texel_x = width / shadow.map_size.x;
            let texel_y = width / shadow.map_size.y;
            center.x = (center.x / texel_x).floor() * texel_x;
            center.y = (center.y / texel_y).floor() * texel_y;
            center.z = bounds.max.z + self.light_margin;
            center.apply_matrix4(&orient);
            let mut look = center;
            look.add(&direction);
            let h = width / 2.;
            shadow.camera.set_bounds(-h, h, h, -h);
            shadow.camera.update_projection_matrix();
            shadow.update_matrices(center, look);
            cascade.matrix.set(shadow.matrix.elements.to_vec());
        }
    }

    /// Draw each depth map once. Only shadow casters enter these passes.
    pub fn render_maps(&mut self, renderer: &mut Renderer, scene: &mut Scene) {
        let maps = self
            .cascades
            .iter_mut()
            .map(|cascade| (&mut cascade.shadow, &cascade.target, 0));
        render_shadow_maps(renderer, scene, &mut self.material, maps);
    }
}

// Both CSM and tiled shadows render casters into a series of
// directional depth views. Restore caller state once after the whole set.
pub(super) fn render_shadow_maps<'a>(
    renderer: &mut Renderer,
    scene: &mut Scene,
    material: &mut Option<MeshBasicNodeMaterial>,
    maps: impl Iterator<Item = (&'a mut LightShadow, &'a RenderTarget, u32)>,
) {
    with_shadow_casters(renderer, scene, material, |renderer, scene| {
        for (shadow, target, layer) in maps {
            let ShadowCamera::Orthographic(camera) = &mut shadow.camera else {
                unreachable!("directional light required");
            };
            target.set_depth_layer(layer);
            renderer.set_render_target(Some(target.clone()));
            renderer.render(scene, camera);
        }
    });
}

// Sun shadows share the caster setup, but use two viewports in one atlas.
pub(super) fn with_shadow_casters(
    renderer: &mut Renderer,
    scene: &mut Scene,
    material: &mut Option<MeshBasicNodeMaterial>,
    draw: impl FnOnce(&mut Renderer, &Scene),
) {
    let mut renderer = renderer.reset_state();
    let shadows = renderer.shadow_map_enabled;
    renderer.shadow_map_enabled = false;
    let previous_override = std::mem::replace(&mut renderer.shadow_caster_override, true);
    renderer.set_clear_color(Color::from_hex(0), 0.);
    let background = scene.background.take();
    std::mem::swap(material, &mut scene.override_material);
    let mut hidden = Vec::new();
    scene.node.traverse_visible(&mut |node| {
        let mut object = node.borrow_mut();
        if !object.cast_shadow && object.geometry().is_some() {
            object.visible = false;
            hidden.push(node.clone());
        }
    });
    draw(&mut renderer, scene);
    for node in hidden {
        node.borrow_mut().visible = true;
    }
    renderer.shadow_map_enabled = shadows;
    renderer.shadow_caster_override = previous_override;
    std::mem::swap(material, &mut scene.override_material);
    scene.background = background;
}
