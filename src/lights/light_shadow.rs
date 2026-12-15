//! Ports of `three.js/src/lights/LightShadow.js`, `SpotLightShadow.js`,
//! `DirectionalLightShadow.js` and `PointLightShadow.js`' defaults (its
//! six-face `updateMatrices` lives in the renderer's shadow pass).

use crate::cameras::{OrthographicCamera, PerspectiveCamera};
use crate::math::{Matrix4, Vector2, Vector3, RAD2DEG};
use crate::nodes::NodeRef;
use crate::textures::{CubeDepthTexture, TextureType};

use super::shadow_filter::ShadowFilterFn;

/// `LightShadow.camera` — a `PerspectiveCamera` for `SpotLightShadow`, an
/// `OrthographicCamera` for `DirectionalLightShadow`.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)] // public API; boxing a variant would change every construction site (batched separately, see #9/#38/#39)
pub enum ShadowCamera {
    /// The spot- and point-light shadow camera.
    Perspective(PerspectiveCamera),
    /// The directional-light shadow camera.
    Orthographic(OrthographicCamera),
}

impl ShadowCamera {
    /// `shadow.camera.near`.
    pub fn near(&self) -> f64 {
        match self {
            ShadowCamera::Perspective(c) => c.near,
            ShadowCamera::Orthographic(c) => c.near,
        }
    }

    /// `shadow.camera.near = near`.
    pub fn set_near(&mut self, near: f64) {
        match self {
            ShadowCamera::Perspective(c) => c.near = near,
            ShadowCamera::Orthographic(c) => c.near = near,
        }
    }

    /// `shadow.camera.far`.
    pub fn far(&self) -> f64 {
        match self {
            ShadowCamera::Perspective(c) => c.far,
            ShadowCamera::Orthographic(c) => c.far,
        }
    }

    /// `shadow.camera.far = far`.
    pub fn set_far(&mut self, far: f64) {
        match self {
            ShadowCamera::Perspective(c) => c.far = far,
            ShadowCamera::Orthographic(c) => c.far = far,
        }
    }

    /// `shadow.camera.left / right / top / bottom` — only the directional
    /// light's orthographic shadow camera has them.
    pub fn set_bounds(&mut self, left: f64, right: f64, top: f64, bottom: f64) {
        match self {
            ShadowCamera::Perspective(_) => {
                panic!("three-rs: a perspective shadow camera has no ortho bounds")
            }
            ShadowCamera::Orthographic(c) => {
                c.left = left;
                c.right = right;
                c.top = top;
                c.bottom = bottom;
            }
        }
    }

    /// `shadow.camera.isOrthographicCamera` — `ShadowNode.setupShadowCoord()`
    /// branches on it (and so does `_updateMatrix`, through
    /// `coordinateSystem`).
    pub fn is_orthographic(&self) -> bool {
        matches!(self, ShadowCamera::Orthographic(_))
    }

    /// `shadow.camera.projectionMatrix`.
    pub fn projection_matrix(&self) -> Matrix4 {
        match self {
            ShadowCamera::Perspective(c) => c.projection_matrix,
            ShadowCamera::Orthographic(c) => c.projection_matrix,
        }
    }

    /// `shadow.camera.matrixWorld`.
    pub fn matrix_world(&self) -> Matrix4 {
        match self {
            ShadowCamera::Perspective(c) => c.node.borrow().matrix_world,
            ShadowCamera::Orthographic(c) => c.object.matrix_world,
        }
    }

    /// `shadow.camera.matrixWorldInverse`.
    pub fn matrix_world_inverse(&self) -> Matrix4 {
        match self {
            ShadowCamera::Perspective(c) => c.matrix_world_inverse,
            ShadowCamera::Orthographic(c) => c.matrix_world_inverse,
        }
    }

    /// `shadow.camera.updateProjectionMatrix()`.
    pub fn update_projection_matrix(&mut self) {
        match self {
            ShadowCamera::Perspective(c) => c.update_projection_matrix(),
            ShadowCamera::Orthographic(c) => c.update_projection_matrix(),
        }
    }

    /// `shadowCamera.position.copy( lightPositionWorld )`, `lookAt( target )`,
    /// `updateMatrixWorld()`.
    fn place(&mut self, position: Vector3, target: &Vector3) {
        match self {
            ShadowCamera::Perspective(c) => {
                c.node.borrow_mut().position = position;
                c.look_at(target);
                c.update_matrix_world();
            }
            ShadowCamera::Orthographic(c) => {
                c.object.position = position;
                c.look_at(target);
                c.update_matrix_world();
            }
        }
    }
}

/// `class LightShadow`, plus the `SpotLightShadow`/`DirectionalLightShadow`
/// fields (`focus`, `aspect`) — the two subclasses differ only in their camera
/// and in `updateMatrices`, so one struct with a camera enum covers both.
pub struct LightShadow {
    /// `this.camera` — a perspective camera for a spot or point light, an
    /// orthographic one for a directional light.
    pub camera: ShadowCamera,
    /// `this.intensity`.
    pub intensity: f64,
    /// `this.bias` — added to the shadow coordinate's `z` in the shader.
    pub bias: f64,
    /// `this.normalBias` — scales `normalWorld` before the shadow matrix.
    pub normal_bias: f64,
    /// `this.radius` — the PCF disk radius, in texels.
    pub radius: f64,
    /// `this.blurSamples` — the tap count of each VSM blur pass.
    pub blur_samples: usize,
    /// `this.mapSize`.
    pub map_size: Vector2,
    /// `shadow.mapType` for a planar shadow's transmitted colour. Use
    /// HalfFloat for HDR caustics, UnsignedByte for ordinary shadows.
    pub map_type: TextureType,
    /// `this.matrix` — the bias matrix composed with
    /// `projectionMatrix * matrixWorldInverse`.
    pub matrix: Matrix4,
    /// `SpotLightShadow.focus`.
    pub focus: f64,
    /// `SpotLightShadow.aspect`.
    pub aspect: f64,
    /// `this.filterNode` — a shadow filter used in place of the one
    /// `renderer.shadowMap.type` picks. `None` is three's `undefined`.
    pub filter_node: Option<ShadowFilterFn>,
    /// `this.shadowNode` — a node used as the light's whole shadow factor
    /// instead of a `ShadowNode`; no shadow map is rendered for the light.
    pub shadow_node: Option<NodeRef>,
    /// `this.map.depthTexture` of a point light's shadow — the
    /// `CubeDepthTexture` the renderer draws the six faces into. Made on first
    /// ask, by [`LightShadow::point_depth_texture`] or by the renderer's first
    /// shadow render, whichever comes first, so a node built before the first
    /// frame (`GodraysNode`) and the renderer name the same texture.
    pub(crate) point_depth_texture: Option<CubeDepthTexture>,
}

/// Field for field, except the point light's cube depth texture, which the
/// clone starts without. Three's `LightShadow.copy()` never copies `map`, so a
/// copied shadow renders into a map of its own; a derived `Clone` would share
/// the `CubeDepthTexture` handle and have two lights draw into one texture.
impl Clone for LightShadow {
    fn clone(&self) -> Self {
        Self {
            camera: self.camera.clone(),
            intensity: self.intensity,
            bias: self.bias,
            normal_bias: self.normal_bias,
            radius: self.radius,
            blur_samples: self.blur_samples,
            map_size: self.map_size,
            map_type: self.map_type,
            matrix: self.matrix,
            focus: self.focus,
            aspect: self.aspect,
            filter_node: self.filter_node.clone(),
            shadow_node: self.shadow_node.clone(),
            point_depth_texture: None,
        }
    }
}

impl LightShadow {
    /// `new SpotLightShadow()` — `new PerspectiveCamera( 50, 1, 0.5, 500 )`.
    pub fn spot() -> Self {
        Self::new(ShadowCamera::Perspective(PerspectiveCamera::new(
            50.0, 1.0, 0.5, 500.0,
        )))
    }

    /// `new PointLightShadow()` — `new PerspectiveCamera( 90, 1, 0.5, 500 )`.
    pub fn point() -> Self {
        Self::new(ShadowCamera::Perspective(PerspectiveCamera::new(
            90.0, 1.0, 0.5, 500.0,
        )))
    }

    /// `new DirectionalLightShadow()` —
    /// `new OrthographicCamera( -5, 5, 5, -5, 0.5, 500 )`.
    pub fn directional() -> Self {
        Self::new(ShadowCamera::Orthographic(OrthographicCamera::new(
            -5.0, 5.0, 5.0, -5.0, 0.5, 500.0,
        )))
    }

    fn new(camera: ShadowCamera) -> Self {
        Self {
            camera,
            intensity: 1.0,
            bias: 0.0,
            normal_bias: 0.0,
            radius: 1.0,
            blur_samples: 8,
            map_size: Vector2::new(512.0, 512.0),
            map_type: TextureType::UnsignedByte,
            matrix: Matrix4::identity(),
            focus: 1.0,
            aspect: 1.0,
            filter_node: None,
            shadow_node: None,
            point_depth_texture: None,
        }
    }

    /// `light.shadow.map.depthTexture` for a point light: the cube depth
    /// texture its shadow renders into, made now — `mapSize.width` texels a
    /// face — if nothing has asked for it yet.
    ///
    /// Three's `shadow.map` is created by the shadow node's first setup, and
    /// `GodraysNode.setup()` reads it then. The port's display nodes are built
    /// before any frame, so they take the handle here instead and the renderer
    /// draws into whichever texture this returned. A `mapSize` changed after
    /// the first call does not resize it.
    pub fn point_depth_texture(&mut self) -> CubeDepthTexture {
        let size = self.map_size.x as u32;
        self.point_depth_texture
            .get_or_insert_with(|| CubeDepthTexture::new(size))
            .clone()
    }

    /// `SpotLightShadow.updateMatrices()`'s projection half: the spot light's
    /// cone angle and cutoff distance drive the shadow camera.
    pub(crate) fn update_spot_projection(&mut self, angle: f64, distance: f64) {
        let fov = RAD2DEG * 2.0 * angle * self.focus;
        let aspect = (self.map_size.x / self.map_size.y) * self.aspect;
        let far = if distance != 0.0 {
            distance
        } else {
            self.camera.far()
        };

        if let ShadowCamera::Perspective(camera) = &mut self.camera {
            if fov != camera.fov || aspect != camera.aspect || far != camera.far {
                camera.fov = fov;
                camera.aspect = aspect;
                camera.far = far;
                camera.update_projection_matrix();
            }
        }
    }

    /// `PointLightShadow.updateMatrices( light )`'s matrix half:
    /// `shadowMatrix.makeTranslation( - lightPositionWorld )` — the shadow
    /// coordinate is the light-to-fragment vector, and `far = light.distance ||
    /// camera.far` (the camera far plane the `viewZ` test reads).
    pub(crate) fn update_point_matrices(&mut self, light_position_world: Vector3, distance: f64) {
        let far = if distance != 0.0 {
            distance
        } else {
            self.camera.far()
        };
        if far != self.camera.far() {
            self.camera.set_far(far);
            self.camera.update_projection_matrix();
        }
        let mut matrix = Matrix4::identity();
        matrix.make_translation(
            -light_position_world.x,
            -light_position_world.y,
            -light_position_world.z,
        );
        self.matrix = matrix;
    }

    /// `LightShadow.updateMatrices( light )` — `light.matrixWorld`'s position
    /// and `light.target.matrixWorld`'s position, already extracted.
    pub fn update_matrices(&mut self, light_position_world: Vector3, look_target: Vector3) {
        self.camera.place(light_position_world, &look_target);
        self.update_matrix();
    }

    /// `LightShadow._updateMatrix()` with no atlas viewport. Under
    /// `WebGPUCoordinateSystem` the Z row is the identity, because the
    /// projection matrix already produces `[0, 1]`.
    fn update_matrix(&mut self) {
        let mut proj_screen_matrix = self.camera.projection_matrix();
        proj_screen_matrix.multiply(&self.camera.matrix_world_inverse());

        let mut shadow_matrix = Matrix4::identity();
        shadow_matrix.set(
            0.5, 0.0, 0.0, 0.5, //
            0.0, 0.5, 0.0, 0.5, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        );
        shadow_matrix.multiply(&proj_screen_matrix);

        self.matrix = shadow_matrix;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planar_shadow_keeps_the_selected_colour_type_when_copied() {
        let mut shadow = LightShadow::spot();
        assert_eq!(shadow.map_type, TextureType::UnsignedByte);
        shadow.map_type = TextureType::HalfFloat;
        assert_eq!(shadow.clone().map_type, TextureType::HalfFloat);
    }

    #[test]
    fn clone_does_not_share_the_point_depth_texture() {
        let mut shadow = LightShadow::point();
        shadow.point_depth_texture();
        let copy = shadow.clone();
        assert!(shadow.point_depth_texture.is_some());
        assert!(copy.point_depth_texture.is_none());
    }
}
