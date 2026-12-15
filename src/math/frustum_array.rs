//! Multi-view culling for ArrayCamera.
use super::{Box3, CoordinateSystem, Frustum, Matrix4, Sphere, Vector3};
use crate::cameras::{ArrayCamera, PerspectiveCamera};
use crate::core::ObjectRef;

/// An object is visible when any of the active cameras can see it.
/// Updating the array reuses its allocation even when the view count shrinks.
#[derive(Clone, Debug, PartialEq)]
pub struct FrustumArray {
    /// The array's convention. Each camera supplies its own projection convention.
    pub coordinate_system: CoordinateSystem,
    views: Vec<Frustum>,
}

impl Default for FrustumArray {
    fn default() -> Self {
        Self::new()
    }
}

impl FrustumArray {
    /// An empty array sees nothing.
    pub fn new() -> Self {
        Self {
            coordinate_system: CoordinateSystem::WebGl,
            views: Vec::new(),
        }
    }

    /// Cache the current projection and view matrices. The caller updates
    /// each sub-camera's world matrix first, just as for rendering.
    pub fn set_from_array_camera(&mut self, camera: &ArrayCamera) -> &mut Self {
        self.set_from_cameras(&camera.cameras)
    }

    pub(crate) fn set_from_cameras(&mut self, cameras: &[PerspectiveCamera]) -> &mut Self {
        self.views.resize(cameras.len(), Frustum::default());
        let mut projection = Matrix4::identity();
        for (view, camera) in self.views.iter_mut().zip(cameras) {
            projection.multiply_matrices(&camera.projection_matrix, &camera.matrix_world_inverse);
            // PerspectiveCamera uses conventional depth in this renderer.
            view.set_from_projection_matrix(&projection, camera.coordinate_system, false);
        }
        self
    }

    /// Copy the active frustums independently of subsequent camera changes.
    pub fn copy(&mut self, source: &Self) -> &mut Self {
        self.coordinate_system = source.coordinate_system;
        self.views.clone_from(&source.views);
        self
    }

    /// Number of active views.
    pub fn len(&self) -> usize {
        self.views.len()
    }

    /// Whether no camera is active.
    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }

    /// Test the object's world-space bounding sphere.
    pub fn intersects_object(&self, object: &ObjectRef) -> bool {
        self.views.iter().any(|v| v.intersects_object(object))
    }

    /// Test a sprite, including its center offset.
    pub fn intersects_sprite(&self, sprite: &ObjectRef) -> bool {
        self.views.iter().any(|v| v.intersects_sprite(sprite))
    }

    /// Test a sphere against every active view.
    pub fn intersects_sphere(&self, sphere: &Sphere) -> bool {
        self.views.iter().any(|v| v.intersects_sphere(sphere))
    }

    /// Test a world-space axis-aligned bounding box.
    pub fn intersects_box(&self, bounds: &Box3) -> bool {
        self.views.iter().any(|v| v.intersects_box(bounds))
    }

    /// Whether a world-space point lies inside any view.
    pub fn contains_point(&self, point: &Vector3) -> bool {
        self.views.iter().any(|v| v.contains_point(point))
    }
}
