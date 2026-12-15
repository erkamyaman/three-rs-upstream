//! TreeGenerator.js specialized to the five-level bare deciduous trees in
//! the scattering example. A depth-first sweep keeps the seeded draw order.
use std::f64::consts::{PI, TAU};
use three_rs::{core::BufferAttribute, math::math_utils::SeededRandom, BufferGeometry, Vector3};

const UP: Vector3 = Vector3::new(0., 1., 0.);
const GNARL: [f64; 5] = [0.045, 0.13, 0.2, 0.26, 0.3];
const ANGLE: [f64; 4] = [62., 46., 38., 32.];

struct Ring {
    pos: Vector3,
    tangent: Vector3,
    normal: Vector3,
    radius: f64,
}

fn ring_at(rings: &[Ring], t: f64) -> Ring {
    let f = t.clamp(0., 0.999) * (rings.len() - 1) as f64;
    let i = f.floor() as usize;
    let frac = f - i as f64;
    let (a, b) = (&rings[i], &rings[i + 1]);
    let mut pos = a.pos;
    let mut tangent = a.tangent;
    let mut normal = a.normal;
    pos.lerp(&b.pos, frac);
    tangent.lerp(&b.tangent, frac).normalize();
    normal.lerp(&b.normal, frac).normalize();
    Ring {
        pos,
        tangent,
        normal,
        radius: a.radius + (b.radius - a.radius) * frac,
    }
}

struct Tree {
    random: SeededRandom,
    trunk_clear: f64,
    children: [usize; 4],
    positions: Vec<f32>,
    normals: Vec<f32>,
    indices: Vec<u32>,
}

impl Tree {
    fn grow(
        &mut self,
        mut pos: Vector3,
        direction: Vector3,
        length: f64,
        base_radius: f64,
        level: usize,
    ) {
        let sections = (length / 0.26).round().clamp(3., 24.) as usize;
        let step = length / sections as f64;
        let mut tangent = direction.normalized();
        let axis = if tangent.x.abs() < 0.9 {
            Vector3::new(1., 0., 0.)
        } else {
            UP
        };
        let mut normal = tangent.crossed(&axis).normalized();
        let mut rings = Vec::with_capacity(sections + 1);
        for i in 0..=sections {
            let t = i as f64 / sections as f64;
            let mut radius = base_radius * ((1. - 0.94) + 0.94 * (1. - t).powf(0.85));
            if level == 0 {
                let flare = ((0.12 - t) / 0.12).max(0.);
                radius *= 1. + 0.5 * flare * flare * flare;
            }
            rings.push(Ring {
                pos,
                tangent,
                normal,
                radius,
            });
            if i == sections {
                break;
            }
            let mut next = tangent;
            let mut wobble = || (self.random.draw() * 2. - 1.) * GNARL[level];
            next.x += wobble();
            next.y += wobble();
            next.z += wobble();
            if level > 0 {
                next.y -= 0.08 * step;
            }
            next.normalize();
            // Parallel transport avoids twisting the rings around a bent branch.
            let mut axis = tangent.crossed(&next);
            let sin = axis.length();
            if sin >= 1e-6 {
                axis.divide_scalar(sin);
                normal.apply_axis_angle(&axis, sin.atan2(tangent.dot(&next)));
            }
            pos.add_scaled_vector(&next, step);
            tangent = next;
        }
        self.tube(&rings, (7 - level) as u32);
        if level == 4 || length < 0.04 {
            return;
        }
        let count = self.children[level];
        let drop = (1. / count as f64).sqrt();
        let start = if level == 0 { self.trunk_clear } else { 0.22 };
        let golden = PI * (3. - 5_f64.sqrt());
        for i in 0..count {
            let t = start
                + (i as f64 + 0.5 + (self.random.draw() - 0.5) * 0.6) / count as f64 * (1. - start);
            let ring = ring_at(&rings, t);
            let tilt = (ANGLE[level] + (self.random.draw() * 2. - 1.) * 24.).to_radians();
            let roll = i as f64 * golden + (self.random.draw() * 2. - 1.) * 0.4;
            let mut direction = ring.tangent;
            direction
                .apply_axis_angle(&ring.normal, tilt)
                .apply_axis_angle(&ring.tangent, roll)
                .lerp(&UP, 0.18)
                .normalize();
            let child_radius = (base_radius * drop).min(ring.radius).max(0.0007);
            let child_length =
                length * 0.62 * (1. - 0.45 * t) * (1. + (self.random.draw() * 2. - 1.) * 0.3);
            self.grow(ring.pos, direction, child_length, child_radius, level + 1);
        }
    }

    fn tube(&mut self, rings: &[Ring], radial: u32) {
        let mut a = (self.positions.len() / 3) as u32;
        for (i, ring) in rings.iter().enumerate() {
            let binormal = ring.tangent.crossed(&ring.normal);
            for j in 0..radial {
                let (s, c) = (f64::from(j) / f64::from(radial) * TAU).sin_cos();
                let mut normal = ring.normal;
                normal.multiply_scalar(c).add_scaled_vector(&binormal, s);
                let mut position = ring.pos;
                position.add_scaled_vector(&normal, ring.radius);
                self.positions.extend(position.to_array().map(|v| v as f32));
                self.normals.extend(normal.to_array().map(|v| v as f32));
                if i + 1 < rings.len() {
                    let next = (j + 1) % radial;
                    let b = a + radial;
                    self.indices
                        .extend([a + j, b + next, b + j, a + j, a + next, b + next]);
                }
            }
            a += radial;
        }
    }
}

pub fn variant(index: usize) -> BufferGeometry {
    let mut tree = Tree {
        random: SeededRandom::new(index as u32 + 1),
        trunk_clear: 0.38 + (index % 4) as f64 * 0.05,
        children: [7 + index % 3, 4, 3, 1],
        positions: vec![],
        normals: vec![],
        indices: vec![],
    };
    tree.grow(
        Vector3::default(),
        UP,
        3.4 + index as f64 * 0.16,
        0.065 + index as f64 * 0.004,
        0,
    );
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(tree.positions, 3));
    geometry.set_attribute("normal", BufferAttribute::new(tree.normals, 3));
    geometry.set_index(&tree.indices);
    geometry
}
