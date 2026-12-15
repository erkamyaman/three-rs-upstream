//! Three.js VolumetricLightingModel. The surface of the volume bounds a
//! camera ray. Analytic lights and shadow maps are evaluated at each sample,
//! independently of the ordinary surface material's lighting.

use super::lighting_model::{LightingBuilder, LightingModel};
use super::{phong, MeshBasicNodeMaterial, Side};
use crate::lights::LightKind;
use crate::nodes::node::FnDef;
use crate::nodes::tsl::*;
use crate::nodes::{NodeRef, Type};
use std::rc::Rc;

/// A VolumeNodeMaterial's lighting inputs. The scattering functions accept
/// one world-space position and return a density multiplier and emission.
#[derive(Debug, Clone)]
pub struct VolumetricLightingModel {
    /// Positive integer number of samples along the ray.
    pub steps: NodeRef,
    /// Jitter in units of one step.
    pub offset_node: Option<NodeRef>,
    /// Scene depth sampled at this pixel, before rendering the volume.
    pub depth_node: Option<NodeRef>,
    /// Position-dependent density multiplier.
    pub scattering_node: Option<Rc<FnDef>>,
    /// Position-dependent emission independent of the scene's lights.
    pub scattering_emissive_node: Option<Rc<FnDef>>,
}

impl VolumetricLightingModel {
    /// A uniform volume with unjittered sampling.
    pub fn new(steps: NodeRef) -> Self {
        Self {
            steps,
            offset_node: None,
            depth_node: None,
            scattering_node: None,
            scattering_emissive_node: None,
        }
    }

    /// Defaults of VolumeNodeMaterial, rendered on the back faces.
    pub fn material(self) -> MeshBasicNodeMaterial {
        let mut material = MeshBasicNodeMaterial::new();
        material.lights = true;
        material.lighting_model = Some(Rc::new(self));
        material.side = Side::Back;
        material.transparent = true;
        material.depth_test = false;
        material.depth_write = false;
        material
    }
}

impl LightingModel for VolumetricLightingModel {
    fn start(&self, builder: &mut LightingBuilder) {
        let camera = camera_position();
        let surface = position_world();
        let front = to_var(
            None,
            camera
                .sub(surface.clone())
                .length()
                .greater_than(model_radius().mul(2.)),
        );
        let start = to_var(None, front.select(camera.clone(), surface.clone()));
        let end = front.select(surface, camera);
        let view = to_const(None, end.sub(start.clone()));
        let step = to_var(None, view.length().div(self.steps.to(Type::F32)));
        let direction = to_var(None, view.normalize());
        let travelled = to_var(None, float(0.));
        let transmission = to_var(None, vec3s(1.));
        let outgoing = builder.reflected_light.direct_diffuse.clone();
        for var in [
            &front,
            &start,
            &step,
            &direction,
            &travelled,
            &transmission,
            &outgoing,
        ] {
            builder.push(var.clone());
        }
        if let Some(offset) = &self.offset_node {
            builder.push(travelled.add_assign(offset.to(Type::F32).mul(step.clone())));
        }
        let march = loop_n("i", self.steps.clone(), |_| {
            let ray = to_const(None, start.add(direction.mul(travelled.clone())));
            let view_ray = to_const(
                None,
                camera_view_matrix()
                    .mul(vec4_join(vec![ray.clone(), float(1.)]))
                    .xyz(),
            );
            let density = to_var(None, vec3s(0.));
            let mut body = vec![ray.clone(), view_ray.clone(), density.clone()];
            let visible = self.depth_node.as_ref().map(|depth| {
                let z = view_z_to_perspective_depth(view_ray.z(), camera_near(), camera_far());
                let ray_depth = to_var(None, linear_depth_of(z));
                let scene_depth = to_var(None, linear_depth_of(depth.clone()));
                body.extend([ray_depth.clone(), scene_depth.clone()]);
                scene_depth.greater_than_equal(ray_depth)
            });
            for light in builder.lights {
                let direct = match light.kind {
                    LightKind::Point | LightKind::Spot => {
                        let Some((_, color)) = phong::setup_light_at(
                            light,
                            Some(&ray),
                            Some((&view_ray, &mut builder.stack)),
                            &mut body,
                        ) else {
                            continue;
                        };
                        color
                    }
                    LightKind::RectArea => {
                        let [w, h] = light_half_axes(light.index);
                        let p = light_view_position(light.index);
                        let ltc = ltc_evaluate_volume(
                            view_ray.clone(),
                            p.add(w.clone()).sub(h.clone()),
                            p.sub(w.clone()).sub(h.clone()),
                            p.sub(w.clone()).add(h.clone()),
                            p.add(w).add(h),
                        );
                        light_color_intensity(light.index).mul(ltc).pow(1.5)
                    }
                    _ => continue,
                };
                let direct = to_var(None, direct);
                body.push(direct.clone());
                let add = density.add_assign(direct);
                body.push(match &visible {
                    Some(visible) => if_then(visible.clone(), vec![add]),
                    None => add,
                });
            }
            if let Some(scattering) = &self.scattering_node {
                body.push(density.mul_assign(call(scattering, vec![ray.clone()])));
            }
            let light = to_var(None, density.mul(0.01));
            body.push(light.clone());
            if let Some(emission) = &self.scattering_emissive_node {
                body.push(light.add_assign(call(emission, vec![ray]).mul(0.01)));
            }
            let falloff = exp(density.mul(0.01).negate().mul(step.clone()));
            body.push(if_else(
                front.clone(),
                vec![outgoing.add_assign(light.mul(transmission.clone()).mul(step.clone()))],
                vec![outgoing.assign(outgoing.mul(falloff.clone()).add(light.mul(step.clone())))],
            ));
            body.push(transmission.mul_assign(falloff));
            body.push(travelled.add_assign(step.clone()));
            body
        });
        builder.push(march);
    }
}
