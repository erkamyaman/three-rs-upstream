//! Port of `three.js/src/nodes/core/LightingModel.js` as a trait a user can
//! implement, and of the part of `LightsNode.setup()` that drives one.
//!
//! The port's built-in models (Phong, Lambert, Physical) stay the `match` on
//! [`MaterialKind`](super::MaterialKind) in `node_material.rs`, which is how
//! they were ported; this trait is the way *in* for a model the port does not
//! ship, as `webgpu_lights_custom` does:
//!
//! ```js
//! class CustomLightingModel extends THREE.LightingModel {
//!     direct( { lightColor, reflectedLight } ) {
//!         reflectedLight.directDiffuse.addAssign( lightColor );
//!     }
//! }
//! material.lightsNode = lights( [ … ] ).context( { lightingModel } );
//! ```
//!
//! three's methods append to the builder's current stack implicitly; here
//! they push onto [`LightingBuilder::stack`], the same `Vec<NodeRef>` of
//! statements the rest of the material setup writes into. See
//! `docs/nodes.md` §40.

use std::fmt::Debug;

use super::phong::{self, LightDesc};
use crate::nodes::tsl::*;
use crate::nodes::NodeRef;

/// `LightingContextNode.getContext().reflectedLight` — the four accumulators,
/// each `vec3().toVar( name )`, so each is declared (and zeroed) where it is
/// first read rather than up front. That is why three's dump of
/// `webgpu_lights_custom` zeroes `directDiffuse` above the first light but
/// `indirectDiffuse` only in `totalDiffuse`'s line.
#[derive(Clone, Debug)]
pub struct ReflectedLight {
    /// `directDiffuse` — the sum of every direct light's diffuse contribution.
    pub direct_diffuse: NodeRef,
    /// `directSpecular` — the sum of every direct light's specular contribution.
    pub direct_specular: NodeRef,
    /// `indirectDiffuse` — the ambient / hemisphere / environment diffuse term.
    pub indirect_diffuse: NodeRef,
    /// `indirectSpecular` — the environment's specular (reflection) term.
    pub indirect_specular: NodeRef,
}

impl ReflectedLight {
    fn new() -> Self {
        let zero = || vec3(0.0, 0.0, 0.0);
        Self {
            direct_diffuse: zero().to_var("directDiffuse"),
            direct_specular: zero().to_var("directSpecular"),
            indirect_diffuse: zero().to_var("indirectDiffuse"),
            indirect_specular: zero().to_var("indirectSpecular"),
        }
    }
}

/// `LightingModel.direct()`'s argument: `AnalyticLightNode.setupDirect()`'s
/// `{ lightDirection, lightColor }`, spread together with the context's
/// `reflectedLight` by `LightsNode.setupDirectLight()`.
#[derive(Clone, Debug)]
pub struct DirectLightData {
    /// The direction from the surface towards the light.
    pub light_direction: NodeRef,
    /// The light's colour times its intensity, shadow and distance / cone
    /// attenuation.
    pub light_color: NodeRef,
    /// The accumulators this light's contribution is added to.
    pub reflected_light: ReflectedLight,
}

/// The part of `NodeBuilder` a lighting model sees: the statement stack its
/// methods append to, the `reflectedLight` context and `builder.lightsNode`'s
/// list of lights.
#[derive(Debug)]
pub struct LightingBuilder<'a> {
    /// The statements this lighting pass appends, in order.
    pub stack: Vec<NodeRef>,
    /// The four running accumulators every light's contribution is added to.
    pub reflected_light: ReflectedLight,
    pub(super) lights: &'a [LightDesc],
    received_shadow_position: Option<&'a NodeRef>,
}

impl LightingBuilder<'_> {
    /// `stack.add( node )`.
    pub fn push(&mut self, node: NodeRef) {
        self.stack.push(node);
    }

    /// `builder.lightsNode.setupLights( builder, lightNodes )`: every light
    /// is built in `LightsNode` order, and each direct one ends in
    /// `lightingModel.direct()`. Ambient and hemisphere lights add to the
    /// `irradiance` property instead, as their `setup()`s do.
    pub fn setup_lights<M: LightingModel + ?Sized>(&mut self, model: &M) {
        for light in self.lights {
            let Some((light_direction, light_color)) =
                phong::setup_light(light, self.received_shadow_position, &mut self.stack)
            else {
                continue;
            };
            let data = DirectLightData {
                light_direction,
                light_color,
                reflected_light: self.reflected_light.clone(),
            };
            model.direct(&data, self);
        }
    }
}

/// `LightingModel` — the base class a custom model extends. Every method
/// defaults to three's base implementation: `start()` sets up the lights and
/// then calls `indirect()`, and the rest do nothing.
///
/// The physical model handles `directRectArea()` separately. The custom
/// lighting trait does not yet expose that hook or `ambientOcclusion()`.
pub trait LightingModel: Debug {
    /// `start( builder )`.
    fn start(&self, builder: &mut LightingBuilder) {
        builder.setup_lights(self);
        self.indirect(builder);
    }

    /// `finish( builder )`.
    fn finish(&self, _builder: &mut LightingBuilder) {}

    /// `direct( lightData, builder )`.
    fn direct(&self, _data: &DirectLightData, _builder: &mut LightingBuilder) {}

    /// `indirect( builder )`.
    fn indirect(&self, _builder: &mut LightingBuilder) {}
}

/// Three's `ShadowMaskModel`. The mask uses shadow visibility alone,
/// independent of light intensity, colour, cone and distance attenuation.
#[derive(Debug)]
pub struct ShadowMaskModel;

impl LightingModel for ShadowMaskModel {
    fn start(&self, builder: &mut LightingBuilder) {
        use super::phong::ShadowMap;
        use crate::lights::LightKind;

        let mask = float(1.).to_var("shadowMask");
        builder.push(mask.clone());
        for light in builder.lights {
            if !matches!(
                light.kind,
                LightKind::Directional | LightKind::Point | LightKind::Spot
            ) {
                continue;
            }
            // Unwrap the optional light-space projection and colour context.
            // Neither affects the light's own shadow node.
            let map = match &light.shadow_map {
                Some(ShadowMap::Analytic { map, .. }) => map.as_deref(),
                map => map.as_ref(),
            };
            let map = match map {
                Some(ShadowMap::Context { map, .. }) => map.as_ref(),
                Some(map) => map,
                None => continue,
            };
            let factor = phong::shadow_node(
                light.index,
                map,
                builder.received_shadow_position,
                &mut builder.stack,
            );
            builder.push(mask.mul_assign(factor.to_float()));
        }
        builder.push(diffuse_color().w().mul_assign(mask.one_minus()));
    }

    fn finish(&self, builder: &mut LightingBuilder) {
        builder.push(outgoing_light().assign(diffuse_color().xyz()));
    }
}

/// `LightsNode.setup()` with a `lightingModel` in the context: `start()`,
/// the `totalDiffuse` / `totalSpecular` / `outgoingLight` tail, `finish()`.
/// Returns the `outgoingLight` property. `backdrop` is the material's
/// `backdropNode` blend over `directDiffuse + indirectDiffuse`, the identity
/// without one.
pub(crate) fn lights_node(
    model: &dyn LightingModel,
    lights: &[LightDesc],
    received_shadow_position: Option<&NodeRef>,
    backdrop: &dyn Fn(NodeRef) -> NodeRef,
    out: &mut Vec<NodeRef>,
) -> NodeRef {
    let mut builder = LightingBuilder {
        stack: Vec::new(),
        reflected_light: ReflectedLight::new(),
        lights,
        received_shadow_position,
    };

    model.start(&mut builder);

    let ReflectedLight {
        direct_diffuse,
        direct_specular,
        indirect_diffuse,
        indirect_specular,
    } = builder.reflected_light.clone();
    builder.push(total_diffuse().assign(backdrop(direct_diffuse.add(indirect_diffuse))));
    builder.push(total_specular().assign(direct_specular.add(indirect_specular)));
    builder.push(outgoing_light().assign(total_diffuse().add(total_specular())));

    model.finish(&mut builder);

    out.extend(builder.stack);
    outgoing_light()
}
