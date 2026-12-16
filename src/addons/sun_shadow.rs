//! Camera-relative, two-cascade PCF shadows from Three.js SunLightShadow and
//! SunShadowNode. Both cascades share a single depth texture. A margin around
//! each viewport keeps filter taps from spilling into the adjacent tile.

use super::csm::{filtered, with_shadow_casters, CsmFrustum};
use crate::lights::LightShadow;
use crate::materials::{shadow_material, MeshBasicNodeMaterial};
use crate::math::{Matrix4, Vector3};
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    block, float, if_then, mix, position_view, shadow_intensity, smoothstep, step, to_var,
    uniform_settable,
};
use crate::nodes::{NodeRef, Type};
use crate::textures::{DepthTexture, TextureFilter};
use crate::{OrthographicCamera, RenderCamera, RenderTarget, Renderer, Scene};

struct Cascade {
    camera: OrthographicCamera,
    matrix: SettableValue,
    interval: SettableValue,
}

/// Two stabilized, overlapping directional-light views for opaque casters.
pub struct SunShadowNode {
    cascades: [Cascade; 2],
    target: RenderTarget,
    border: f64,
    material: Option<MeshBasicNodeMaterial>,
    node: NodeRef,
    index: NodeRef,
}

impl SunShadowNode {
    /// The light index follows renderer light order. The shadow map size on
    /// the source light is the full atlas width and height, used for PCF.
    pub fn new(light_index: usize, source: &mut LightShadow, resolution: u32) -> Self {
        assert!(source.camera.is_orthographic());
        Self::set_resolution(source, resolution);
        let target = RenderTarget::new(2 * resolution, resolution);
        let depth = DepthTexture::new();
        depth.set_filters(TextureFilter::Linear, TextureFilter::Linear);
        target.set_depth_texture(depth.clone());
        let view_depth = position_view().z().negate();
        let result = to_var(None, float(1.));
        let mut index = float(0.);
        let mut statements = Vec::new();
        let cascades = std::array::from_fn(|_| {
            let (transform, matrix) =
                uniform_settable(Type::Mat4, Matrix4::identity().elements.to_vec());
            let (span, interval) = uniform_settable(Type::Vec4, vec![0.; 4]);
            let active = view_depth
                .greater_than_equal(span.x())
                .and(view_depth.less_than(span.y()));
            let fade = smoothstep(span.z(), span.y(), view_depth.clone());
            // Unlike CSMShadowNode, both tiles use the same light bias.
            let sample = filtered(light_index, 0, transform, depth.clone());
            statements.push(if_then(
                active,
                vec![result.assign(mix(sample, result.clone(), fade))],
            ));
            index = index.add(step(span.y(), view_depth.clone()));
            Cascade {
                camera: OrthographicCamera::new(-1., 1., 1., -1., 0.5, 500.),
                matrix,
                interval,
            }
        });
        // Far cascade fades to fully lit. Near cascade fades to far.
        statements.push(result.clone());
        statements.reverse();
        let node = block(
            statements,
            mix(float(1.), result, shadow_intensity(light_index)),
        );
        Self {
            cascades,
            target,
            border: 0.,
            material: Some(shadow_material(&MeshBasicNodeMaterial::new())),
            node,
            index,
        }
    }

    /// Set square tile resolution. The atlas is reallocated on the next update.
    pub fn set_resolution(source: &mut LightShadow, resolution: u32) {
        assert!((1..=u32::MAX / 2).contains(&resolution));
        source
            .map_size
            .set(2. * resolution as f64, resolution as f64);
    }

    /// Install this node on the source directional light's shadow.
    pub fn node(&self) -> NodeRef {
        self.node.clone()
    }

    /// Diagnostic cascade index, counting split planes in front of a fragment.
    pub fn cascade_index(&self) -> NodeRef {
        self.index.clone()
    }

    /// The square tiles occupy the left and right halves respectively.
    pub fn atlas(&self) -> &RenderTarget {
        &self.target
    }

    /// Refit using a practical split, ten-percent overlap, and a common
    /// light-space near plane. Snap X and Y in units of one usable texel.
    pub fn update(&mut self, camera: &dyn RenderCamera, source: &LightShadow, mut sun: Vector3) {
        let size = source.map_size.y;
        assert!(size >= 1. && size.fract() == 0. && source.map_size.x == size * 2.);
        self.target.set_size(source.map_size.x as u32, size as u32);
        self.border = (source.radius.ceil() + 1.).min(size * 0.25);
        let usable = size - 2. * self.border;
        let near = camera.near();
        let far = camera.far().min(source.camera.far()).max(near + 1e-6);
        let uniform = near + (far - near) * 0.5;
        let log = if near > 0. {
            near * (far / near).sqrt()
        } else {
            uniform
        };
        let split = (uniform + log) * 0.5;
        let mut up = Vector3::new(0., 1., 0.);
        sun.negate().normalize();
        if sun.y.abs() > 0.99 {
            up.set(0., 0., 1.);
        }
        let mut orientation = Matrix4::identity();
        orientation.look_at(&Vector3::ZERO, &sun, &up);
        let mut view_to_light = orientation;
        view_to_light.transpose().multiply(&camera.matrix_world());
        let mut corners = CsmFrustum::from_camera(camera, far);
        let mut max_z = f64::NEG_INFINITY;
        for (a, b) in corners.near.iter_mut().zip(&mut corners.far) {
            *b = *a;
            if camera.is_orthographic_camera() {
                b.z = -far;
            } else {
                b.multiply_scalar(far / near);
            }
            a.apply_matrix4(&view_to_light);
            b.apply_matrix4(&view_to_light);
            max_z = max_z.max(a.z).max(b.z);
        }
        max_z += far;

        let mut start = near;
        for (i, tile) in self.cascades.iter_mut().enumerate() {
            let end = if i == 0 { split } else { far };
            let fade = end - 0.1 * (end - if i == 0 { near } else { split });
            tile.interval
                .set(vec![if i == 0 { -1e10 } else { start }, end, fade, 0.]);
            let mut center = Vector3::ZERO;
            let mut points = [Vector3::ZERO; 8];
            for (j, p) in points.iter_mut().enumerate() {
                let distance = if j % 2 == 0 { start } else { end };
                p.lerp_vectors(
                    &corners.near[j / 2],
                    &corners.far[j / 2],
                    (distance - near) / (far - near),
                );
                center.add(p);
            }
            start = fade;
            center.multiply_scalar(0.125);
            let mut radius_sq = 0_f64;
            let mut min_z = f64::INFINITY;
            for p in points {
                radius_sq = radius_sq.max(p.distance_to_squared(&center));
                min_z = min_z.min(p.z);
            }
            let mut radius = radius_sq.sqrt();
            if usable > 1. {
                radius /= 1. - 1. / usable;
                let texel = 2. * radius / usable;
                // JavaScript Math.round resolves a half tie toward +infinity.
                center.x = (center.x / texel + 0.5).floor() * texel;
                center.y = (center.y / texel + 0.5).floor() * texel;
            }
            let c = &mut tile.camera;
            c.near = source.camera.near();
            c.far = max_z - min_z + 2. * c.near;
            center.z = max_z + c.near;
            center.apply_matrix4(&orientation);
            c.object.position = center;
            c.object.set_rotation_from_matrix(&orientation);
            c.left = -radius;
            c.right = radius;
            c.bottom = -radius;
            c.top = radius;
            c.update_projection_matrix();
            c.update_matrix_world();

            // LightShadow._updateMatrix with WebGPU depth and atlas viewport.
            let scale = usable / size;
            let mut matrix = Matrix4::identity();
            matrix.set(
                scale * 0.25,
                0.,
                0.,
                0.25 + 0.5 * i as f64,
                0.,
                scale * 0.5,
                0.,
                0.5,
                0.,
                0.,
                1.,
                0.,
                0.,
                0.,
                0.,
                1.,
            );
            let mut view_projection = c.projection_matrix;
            view_projection.multiply(&c.matrix_world_inverse);
            matrix.multiply(&view_projection);
            tile.matrix.set(matrix.elements.to_vec());
        }
    }

    /// Clear once and draw each inset viewport without discarding the other.
    pub fn render_maps(&mut self, renderer: &mut Renderer, scene: &mut Scene) {
        let border = self.border;
        let size = self.target.size().1 as f64;
        let extent = size - 2. * border;
        with_shadow_casters(renderer, scene, &mut self.material, |renderer, scene| {
            renderer.set_render_target(Some(self.target.clone()));
            renderer.auto_clear = false;
            renderer.clear(true, true);
            for (i, cascade) in self.cascades.iter_mut().enumerate() {
                self.target
                    .set_viewport(size * i as f64 + border, border, extent, extent);
                renderer.render(scene, &mut cascade.camera);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PerspectiveCamera;

    #[test]
    fn sun_shadow_matches_three_cascade_intervals_and_atlas_matrices() {
        let mut camera = PerspectiveCamera::new(60., 1.6, 0.5, 5000.);
        camera.node.borrow_mut().position.set(60., 8., 0.);
        camera.look_at(&Vector3::new(-60., 8., 0.));
        camera.update_matrix_world();
        let mut source = LightShadow::directional();
        source.camera.set_far(1000.);
        let mut sun = Vector3::ZERO;
        sun.set_from_spherical_coords(1., 80_f64.to_radians(), 135_f64.to_radians());
        let mut shadow = SunShadowNode::new(0, &mut source, 2048);
        shadow.update(&camera, &source, sun);
        // SunLightShadow.updateMatrices, WebGPU, webgpu_lights_sunlight.
        let [a, b] = &shadow.cascades;
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} != {b}");
        close(a.interval.get()[1], 261.305339887499);
        close(a.interval.get()[2], 235.22480589874908);
        close(b.interval.get()[0], a.interval.get()[2]);
        close(b.interval.get()[2], 926.1305339887499);
        for (tile, scale, x, y, z) in [
            (
                a,
                -0.0005632246445348786,
                0.2099609375,
                0.4736328125,
                0.765730138253976,
            ),
            (
                b,
                -0.00015274491764894683,
                0.664794921875,
                0.466796875,
                0.4383157569409033,
            ),
        ] {
            let m = tile.matrix.get();
            close(m[0], scale);
            close(m[12], x);
            close(m[13], y);
            close(m[14], z);
        }

        SunShadowNode::set_resolution(&mut source, 512);
        shadow.update(&camera, &source, Vector3::new(0., 1., 0.));
        assert_eq!(shadow.atlas().size(), (1024, 512));
        assert!(shadow
            .cascades
            .iter()
            .all(|c| c.matrix.get().iter().all(|v| v.is_finite())));
    }
}
