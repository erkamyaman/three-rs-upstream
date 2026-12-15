//! The point-light path of `DynamicLighting` and `PointLightDataNode`.
//! A fixed-size set of uniform arrays and a live count keep the shader
//! independent of how many unshadowed point lights are currently visible.
use crate::lights::LightKind;
use crate::materials::{phong::distance_attenuation, physical::Physical};
use crate::nodes::node::{SettableValue, UniformGroup, UniformSource};
use crate::nodes::tsl::{length, loop_n, position_view, to_var, uniform, uniform_array_live};
use crate::nodes::{NodeRef, Type};
use crate::{Matrix4, ObjectRef, Vector3};

/// GPU point-light batch for Standard and Physical materials. Attach to
/// `renderer.dynamic_point_lights` to enable it. Lights casting shadows or
/// using a custom color node keep the ordinary individual light path.
#[derive(Clone, Debug, Hash)]
pub struct DynamicPointLights {
    capacity: usize,
    count: SettableValue,
    colors: SettableValue,
    positions: SettableValue,
    decays: SettableValue,
}

impl Default for DynamicPointLights {
    fn default() -> Self {
        Self::new(16)
    }
}

impl DynamicPointLights {
    /// Specify the maximum number of active point lights. As in Three.js,
    /// excess lights are ignored by the dynamic shader, in scene light order.
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0);
        let buffer = || SettableValue::new(vec![0.; capacity * 4]);
        Self {
            capacity,
            count: SettableValue::new(vec![0.]),
            colors: buffer(),
            positions: buffer(),
            decays: buffer(),
        }
    }

    /// Number of lights in the most recent batch, after applying the cap.
    pub fn count(&self) -> usize {
        self.count.get()[0] as usize
    }

    /// Pack positions in camera space. Return a mask for the lights that
    /// should be removed from the ordinary unrolled shader path.
    pub(crate) fn update(&self, lights: &[ObjectRef], view: &Matrix4) -> Vec<bool> {
        let mut colors = vec![0.; self.capacity * 4];
        let mut positions = vec![0.; self.capacity * 4];
        let mut decays = vec![0.; self.capacity * 4];
        let mut count = 0;
        let mut batch = Vec::with_capacity(lights.len());
        for object in lights {
            let node = object.borrow();
            let light = node.light().expect("render list light");
            let eligible =
                light.kind == LightKind::Point && !node.cast_shadow && light.color_node.is_none();
            batch.push(eligible);
            if !eligible || count == self.capacity {
                continue;
            }
            let i = count * 4;
            let mut position = Vector3::ZERO;
            position
                .set_from_matrix_position(&node.matrix_world)
                .apply_matrix4(view);
            positions[i..i + 3].copy_from_slice(&position.to_array());
            positions[i + 3] = light.distance;
            let mut color = light.light.color;
            color.multiply_scalar(light.light.intensity);
            colors[i..i + 3].copy_from_slice(&color.to_array());
            decays[i] = light.decay;
            count += 1;
        }
        self.colors.set(colors);
        self.positions.set(positions);
        self.decays.set(decays);
        self.count.set(vec![count as f64]);
        batch
    }

    /// Invoke the same physical BRDF as a regular point light, once per
    /// occupied slot. Only the array capacity enters pipeline construction.
    pub(crate) fn direct(&self, model: &Physical) -> NodeRef {
        let data = |v: &SettableValue| {
            let v = v.clone();
            uniform_array_live(self.capacity, move || v.get())
        };
        let colors = data(&self.colors);
        let positions = data(&self.positions);
        let decays = data(&self.decays);
        let count = uniform(
            UniformSource::Settable(self.count.clone()),
            Type::F32,
            UniformGroup::Render,
            None,
        );
        loop_n("i", count.to(Type::I32), |i| {
            let point = positions.element_vec4(i.clone());
            let vector = to_var(None, point.xyz().sub(position_view()));
            let attenuation = distance_attenuation(
                length(vector.clone()),
                point.w(),
                decays.element_vec4(i.clone()).x(),
            );
            let color = to_var(None, colors.element_xyz(i.clone()).mul(attenuation));
            let direction = to_var(None, vector.normalize());
            let mut body = Vec::new();
            model.direct(direction, color, &mut body);
            body
        })
    }
}
