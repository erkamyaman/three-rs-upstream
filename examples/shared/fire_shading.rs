// Lighting, emission and transmitted shadow of webgpu_volume_fire.
use super::fluid::{edge_weight, uvw, Controls, Fields, Input};
use super::noise::Noise;
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::materials::volume::VolumetricLightingModel;
use three_rs::materials::{BlendEquation, BlendFactor, Blending};
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{NodeRef, Type};
use three_rs::{Color, MeshBasicNodeMaterial};

#[derive(Clone)]
pub struct Smoke {
    pub noise: Noise,
    pub fields: Fields,
    pub light: NodeRef,
    pub absorption: NodeRef,
    pub hue: NodeRef,
    pub intensity: NodeRef,
    pub glow_spread: NodeRef,
    pub asymmetry: NodeRef,
}

fn ramp(t: NodeRef) -> NodeRef {
    let color = |hex| uniform_value(Type::Vec3, Color::from_hex(hex).to_array().to_vec());
    let red = mix(
        vec3s(0.),
        color(0xff0000),
        smoothstep(0.05, 0.35, t.clone()),
    );
    let orange = mix(red, color(0xff7305), smoothstep(0.35, 0.65, t.clone()));
    mix(orange, color(0xffe68c), smoothstep(0.65, 1., t))
}

impl Smoke {
    fn sample(&self, p: NodeRef) -> (NodeRef, NodeRef) {
        let q = to_const(None, uvw(p.clone()));
        let distort = texture_3d_level(&self.fields.velocity, q.clone(), 0.)
            .xyz()
            .div(vec3(12., 12., 24.))
            .mul(0.15);
        let uv = to_const(None, q.add(distort).saturate());
        let sample = to_var(None, self.fields.sample(uv.clone()));
        let detail = self.noise.simplex(p.mul(5.5).add(vec3_join(vec![
            float(0.),
            sample.z().mul(-0.8),
            float(0.),
        ])));
        let density = sample
            .x()
            .mul(detail.mul(0.35).add(0.85))
            .mul(edge_weight(uv, 0.06));
        (density, sample.y())
    }

    fn scatter(&self, p: NodeRef) -> NodeRef {
        let (density, _) = self.sample(p.clone());
        let dir = to_const(None, self.light.sub(p.clone()).normalize());
        // The page explicitly samples dyeTexA for the shadow, even during a B frame.
        let shadow = |d: f64| {
            let uv = to_const(None, uvw(p.add(dir.mul(d))));
            texture_3d_level(&self.fields.dye[0], uv.clone(), 0.)
                .x()
                .mul(edge_weight(uv, 0.06))
        };
        let tau = to_const(
            None,
            shadow(0.175)
                .add(shadow(0.525))
                .mul(0.35)
                .mul(&self.absorption),
        );
        let base = exp(tau.negate()).add(exp(tau.mul(-0.25)).mul(0.5));
        let powder = exp(tau.mul(-2.)).one_minus();
        let transmission = mix(base.clone(), base.mul(powder), float(0.59))
            .add(0.5)
            .saturate();
        let cos_theta = camera_position().sub(p).normalize().dot(dir).clamp(-1., 1.);
        let g = &self.asymmetry;
        let gg = g.mul(g.clone());
        let denominator = gg.add(1.).sub(g.mul(2.).mul(cos_theta));
        let phase = gg.one_minus().div(denominator.pow(1.5)).mul(0.079577);
        density
            .to(Type::Vec3)
            .mul(transmission)
            .mul(phase.mul(12.56637))
    }

    fn emit(&self, p: NodeRef) -> NodeRef {
        let (density, temp) = self.sample(p.clone());
        let fire = ramp(temp.saturate())
            .mul(temp.pow(float(6.).sub(&self.glow_spread)))
            .mul(&self.intensity);
        let attenuation = float(400.).div(p.sub(&self.light).length().pow(2.));
        hue(fire, self.hue.clone())
            .mul(density.add(0.15))
            .mul(attenuation)
    }

    fn cast_shadow(&self, steps: NodeRef) -> NodeRef {
        let step = to_var(
            None,
            float((12_f64.powi(2) * 2. + 24_f64.powi(2)).sqrt()).div(steps.to(Type::F32)),
        );
        let dir = to_var(None, position_world().sub(camera_position()).normalize());
        let travelled = to_var(None, float(0.));
        let transmittance = to_var(None, float(1.));
        let march = loop_n("i", steps, |_| {
            let ray = to_const(None, position_world().add(dir.mul(travelled.clone())));
            let (density, _) = self.sample(ray);
            let absorption = density.mul(&self.absorption).mul(0.01);
            vec![
                transmittance.mul_assign(exp(absorption.negate().mul(step.clone()))),
                travelled.add_assign(step.clone()),
            ]
        });
        block(
            vec![
                step,
                dir,
                travelled,
                transmittance.clone(),
                march,
                discard_if(transmittance.greater_than_equal(0.99)),
            ],
            vec4_join(vec![vec3s(0.), transmittance.one_minus().mul(5.)]),
        )
    }

    pub fn materials(
        &self,
        steps: NodeRef,
        frame: NodeRef,
    ) -> (MeshBasicNodeMaterial, MeshBasicNodeMaterial) {
        let mut model = VolumetricLightingModel::new(steps.clone());
        model.offset_node = Some(
            interleaved_gradient_noise(screen_coordinate())
                .add(frame.mul(0.618033988749895))
                .fract(),
        );
        let smoke = self.clone();
        model.scattering_node = Some(inline_fn(1, Type::Vec3, move |arg| {
            smoke.scatter(arg[0].clone())
        }));
        let fire = self.clone();
        model.scattering_emissive_node = Some(inline_fn(1, Type::Vec3, move |arg| {
            fire.emit(arg[0].clone())
        }));
        let mut material = model.material();
        material.blending = Blending::Additive;
        // A back-sided mesh gives the PCF shadow pass FrontSide.
        let mut shadow = VolumetricLightingModel::new(steps.clone()).material();
        shadow.cast_shadow_node = Some(to_var(None, self.cast_shadow(steps)));
        shadow.color_write = false;
        shadow.blending = Blending::Custom;
        shadow.blend_src = BlendFactor::Zero;
        shadow.blend_dst = BlendFactor::OneMinusSrcAlpha;
        shadow.blend_src_alpha = Some(BlendFactor::One);
        shadow.blend_dst_alpha = Some(BlendFactor::OneMinusSrcAlpha);
        shadow.blend_equation_alpha = Some(BlendEquation::Add);
        (material, shadow)
    }
}

pub struct Fire {
    height: Input,
    sway: Input,
    flicker: Input,
    color_noise: Input,
    noise: ImprovedNoise,
    pub hue: Input,
    pub intensity: Input,
    pub spread: Input,
    pub asymmetry: Input,
    pub absorption: Input,
}

impl Fire {
    pub fn new() -> Self {
        Self {
            height: Input::scalar(3.5),
            sway: Input::new(Type::Vec3, vec![0.; 3]),
            flicker: Input::scalar(1.),
            color_noise: Input::scalar(0.),
            noise: ImprovedNoise::new(),
            hue: Input::scalar(0.),
            intensity: Input::scalar(40.),
            spread: Input::scalar(5.),
            asymmetry: Input::scalar(0.),
            absorption: Input::scalar(2.),
        }
    }
    pub fn update(&self, t: f64) {
        let noise = |x, y, z| self.noise.noise(x, y, z);
        self.height.set(3.5 + noise(0., t * 2.5, 0.) * 0.8);
        self.sway.set_vec([
            noise(t * 3.5, 0., 0.) * 0.4,
            0.,
            noise(0., 0., t * 3.5) * 0.4,
        ]);
        self.flicker
            .set(noise(0., t * 0.8, 0.) * 0.12 + noise(0., t * 15., 0.) * 0.06 + 0.82);
        self.color_noise.set(noise(t * 5., t * 5., 0.) * 0.08);
    }
    fn color(&self, t: NodeRef) -> NodeRef {
        hue(saturation(ramp(t), float(1.1)), self.hue.node.clone())
    }
    fn brightness(&self, u: &Controls) -> NodeRef {
        let temp = u.temperature.node.div(8.34).max(0.).pow(4.);
        let density = u.density.node.div(11.02).max(0.);
        let fade = smoothstep(0., 3., u.time.node.clone());
        temp.mul(density)
            .mul(&self.intensity.node)
            .mul(&self.flicker.node)
            .mul(fade)
    }
    pub fn teapot_emission(&self, u: &Controls) -> NodeRef {
        let p = position_local().mul(0.5);
        let flow = vec3_join(vec![float(0.), u.time.node.negate(), float(0.)]);
        let n1 = mx_noise_float(p.add(flow.clone()), 0.5, 0.5);
        let n2 = mx_noise_float(p.mul(2.).sub(flow.mul(1.5)).add(n1.mul(0.4)), 0.5, 0.5);
        let n3 = mx_noise_float(p.mul(4.).add(flow.mul(2.5)), 0.5, 0.5);
        let t = n1
            .mul(0.5)
            .add(n2.mul(0.35))
            .add(n3.mul(0.15))
            .pow(2.5)
            .saturate();
        self.color(t.add(0.1)).mul(self.brightness(u)).mul(0.2)
    }
    pub fn point_color(&self, u: &Controls) -> NodeRef {
        let p = position_world();
        let a = &u.position.node;
        let h = vec3_join(vec![float(0.), self.height.node.clone(), float(0.)]);
        let t = p
            .sub(a.clone())
            .dot(h.clone())
            .div(h.dot(h.clone()))
            .saturate();
        let center = a.add(&self.sway.node).add(h.mul(t));
        let distance = to_const(None, p.sub(center).length());
        let soft = distance.pow(2.).add(1.2 * 1.2).reciprocal();
        let default = p.sub(a.clone()).length().pow(2.).max(0.01).reciprocal();
        let fire_t = u
            .temperature
            .node
            .div(8.34)
            .mul(0.5)
            .add(0.2)
            .add(&self.color_noise.node)
            .saturate();
        let scale = mix(
            float(10.),
            float(15.),
            smoothstep(0., 1., distance.div(10.).saturate()),
        );
        let volume = self.color(fire_t).mul(2.).mul(soft.div(default)).mul(scale);

        let time = &u.time.node;
        let rel = p.xz().sub(a.xz());
        let angle = rel.y().atan2(rel.x());
        let angle_noise = mx_noise_float(
            vec3_join(vec![
                angle.cos().mul(0.3),
                angle.sin().mul(0.3),
                time.mul(0.6),
            ]),
            0.5,
            0.5,
        );
        let clean = mix(float(1.), angle_noise, smoothstep(0., 3.25, rel.length()));
        let projection = |scale: f64, speed: f64| {
            mx_noise_float(
                vec3_join(vec![p.x().mul(scale), time.mul(speed), p.z().mul(scale)]),
                0.5,
                0.5,
            )
        };
        let projected = projection(0.12, 1.2)
            .mul(0.65)
            .add(projection(0.3, 2.5).mul(0.35))
            .mul(clean.mul(0.5).add(0.5));
        let intensity = mix(projected, float(1.), distance.div(17.).saturate());
        let radial = distance.div(20.).one_minus().saturate();
        let surface = self.color(radial.mul(intensity).saturate()).mul(10.);
        let in_volume = uniform_object(Type::F32, |object| {
            let volume = object
                .mesh()
                .and_then(|mesh| mesh.material.as_ref())
                .is_some_and(|material| material.lighting_model.is_some());
            vec![if volume { 1. } else { 0. }]
        });
        in_volume
            .greater_than(0.)
            .select(volume, surface)
            .mul(self.brightness(u))
    }
}
