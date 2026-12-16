//! Two posed pedestrian meshes. The original placement index follows each
//! pedestrian through the pose split so clothing and hair stay deterministic.
use super::parts::{weld, Parts};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use three_rs::addons::loft_geometry::{loft_geometry, LoftOptions};
use three_rs::geometries::{
    box_geometry, cylinder_geometry_full, sphere_geometry, torus_geometry_full,
};
use three_rs::{BufferGeometry, Matrix4, Quaternion, Vector3 as V};

const CAPPED: LoftOptions = LoftOptions {
    closed: true,
    cap_start: true,
    cap_end: true,
};
const END: LoftOptions = LoftOptions {
    cap_start: false,
    ..CAPPED
};
const SKIN: u8 = 0;
const HEAD: u8 = 1;
const COAT: u8 = 2;
const LEGS: u8 = 3;
const SHOES: u8 = 4;
const BAG: u8 = 5;
const SLEEVE: u8 = 6;
const HANDLE: u8 = 7;

#[derive(Default)]
pub struct Pose {
    pub matrices: Vec<Matrix4>,
    pub seeds: Vec<f32>,
}

pub fn buckets(placements: &[Matrix4]) -> [Pose; 2] {
    let mut poses = [Pose::default(), Pose::default()];
    for (i, &placement) in placements.iter().enumerate() {
        let hash = |multiplier| f64::from((i as u32).wrapping_mul(multiplier) % 1000) / 1000.;
        let pose = &mut poses[usize::from(hash(2654435761) >= 0.65)];
        let scale = 0.92 + hash(1597334677) * 0.15;
        let width = scale * (0.9 + hash(3812015801) * 0.2);
        let mut m = placement;
        m.multiply(Matrix4::identity().make_scale(width, scale, width));
        pose.matrices.push(m);
        pose.seeds.push(i as f32);
    }
    poses
}

fn joint(parent: V, len: f64, swing: f64, splay: f64) -> V {
    let h = len * splay.cos();
    V::new(
        parent.x + len * splay.sin(),
        parent.y - h * swing.cos(),
        parent.z - h * swing.sin(),
    )
}
fn ring(center: V, rx: f64, rz: f64, n: usize, phase: f64) -> Vec<V> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * TAU + phase;
            V::new(center.x + a.cos() * rx, center.y, center.z + a.sin() * rz)
        })
        .collect()
}
fn limb(joints: &[(V, f64, f64)], n: usize, phase: f64) -> Vec<Vec<V>> {
    joints
        .iter()
        .enumerate()
        .map(|(i, &(center, rx, rz))| {
            let mut dir = joints[(i + 1).min(joints.len() - 1)].0;
            dir.sub(&joints[i.saturating_sub(1)].0).normalize();
            let mut q = Quaternion::default();
            q.set_from_unit_vectors(&V::new(0., -1., 0.), &dir);
            let mut points = ring(V::default(), rx, rz, n, phase);
            for p in &mut points {
                p.apply_quaternion(&q).add(&center);
            }
            points
        })
        .collect()
}

fn head(g: &mut Parts, walk: bool) {
    let mut sections = [
        (1.75, 0.014, 0.014, -0.012),
        (1.708, 0.081, 0.081, -0.01),
        (1.656, 0.093, 0.086, 0.),
        (1.617, 0.086, 0.077, 0.009),
        (1.561, 0.072, 0.065, 0.012),
        (1.532, 0.045, 0.043, 0.005),
    ]
    .map(|(y, rx, rz, z)| ring(V::new(0., y, z), rx, rz, 10, FRAC_PI_2));
    sections[3][0].z += 0.022;
    let mut head = loft_geometry(&sections, CAPPED);
    let positions = head.position().unwrap().clone();
    let uv = head.get_attribute_mut("uv").unwrap();
    for i in 0..positions.count() {
        uv.set_x(i, positions.get_y(i));
    }
    let [left, right] = [-1., 1.].map(|side| {
        let mut ear = sphere_geometry(1., 4, 2);
        ear.scale(0.016, 0.026, 0.018)
            .translate(side * 0.092, 1.62, -0.004);
        ear
    });
    let mut offset = 0.;
    for (id, mut geometry) in [(HEAD, head), (SKIN, left), (SKIN, right)] {
        geometry
            .translate(0., -1.535, 0.)
            .rotate_y(if walk { 0.14 } else { -0.16 })
            .rotate_z(if walk { -0.02 } else { 0.055 })
            .translate(0., 1.535, 0.);
        if id == HEAD {
            offset = 1.75 - geometry.compute_bounding_box().unwrap().max.y;
        }
        g.add(id, geometry.translate(0., offset, 0.));
    }
    g.add(
        SKIN,
        cylinder_geometry_full(0.045, 0.052, 0.10, 5, 1, true, 0., TAU).translate(0., 1.515, 0.),
    );
}

fn arm(g: &mut Parts, side: f64, walk: bool) {
    let swing = if walk {
        -side * 0.35
    } else if side < 0. {
        -0.12
    } else {
        0.06
    };
    let shoulder = V::new(side * 0.197, 1.425, 0.008);
    let upper = joint(shoulder, 0.075, swing, side * 0.08);
    let elbow = joint(shoulder, 0.285, swing, side * 0.08);
    let wrist = joint(elbow, 0.255, swing - 0.22, side * 0.03);
    let sleeve = limb(
        &[
            (V::new(side * 0.14, 1.415, 0.), 0.024, 0.035),
            (upper, 0.066, 0.063),
            (elbow, 0.051, 0.048),
            (wrist, 0.029, 0.033),
        ],
        5,
        0.,
    );
    g.add(SLEEVE, &loft_geometry(&sleeve, LoftOptions::default()));
    let mut along = wrist;
    along.sub(&elbow).normalize();
    let mut hand = wrist;
    hand.add_scaled_vector(&along, 0.05);
    let mut tip = wrist;
    tip.add_scaled_vector(&along, 0.095);
    let palm = limb(
        &[
            (wrist, 0.029, 0.033),
            (hand, 0.032, 0.039),
            (tip, 0.019, 0.025),
        ],
        5,
        0.,
    );
    g.add(SKIN, &loft_geometry(&palm, END));
    if !walk && side > 0. {
        g.add(
            BAG,
            box_geometry(0.075, 0.21, 0.22, 1, 1, 1).translate(hand.x, hand.y - 0.19, hand.z),
        );
        g.add(
            HANDLE,
            torus_geometry_full(0.045, 0.006, 3, 4, PI, 0., TAU)
                .rotate_y(FRAC_PI_2)
                .translate(hand.x, hand.y - 0.08, hand.z),
        );
    }
}

fn leg(g: &mut Parts, side: f64, walk: bool) -> Vec<Vec<V>> {
    let sections = [
        (-0.075, 0.044, -0.008),
        (0.015, 0.054, 0.016),
        (0.125, 0.055, -0.025),
        (0.18, 0.036, -0.045),
    ]
    .map(|(z, w, h)| {
        vec![
            V::new(w, h - 0.025, z),
            V::new(w * 0.7, h, z),
            V::new(-w * 0.7, h, z),
            V::new(-w, h - 0.025, z),
            V::new(-w * 0.9, -0.085, z),
            V::new(w * 0.9, -0.085, z),
        ]
    });
    let mut shoe = loft_geometry(&sections, CAPPED);
    let positions = shoe.position().unwrap().clone();
    let uv = shoe.get_attribute_mut("uv").unwrap();
    for i in 0..positions.count() {
        uv.set_xy(i, positions.get_y(i), positions.get_z(i));
    }
    let tilt = if !walk {
        0.
    } else if side < 0. {
        -0.12
    } else {
        0.25
    };
    shoe.rotate_x(tilt)
        .rotate_y(side * if walk { 0.03 } else { 0.16 });
    let hip = V::new(side * 0.093, 0.89, 0.);
    let z = if walk {
        -side * 0.235
    } else if side < 0. {
        0.065
    } else {
        -0.025
    };
    let ankle = V::new(
        side * if walk { 0.105 } else { 0.12 },
        -shoe.compute_bounding_box().unwrap().min.y,
        z,
    );
    g.add(SHOES, shoe.translate(ankle.x, ankle.y, ankle.z));
    let mut knee = hip;
    knee.lerp(&ankle, 0.53);
    knee.z += match (walk, side > 0.) {
        (true, true) => 0.095,
        (true, false) => 0.015,
        (false, false) => 0.06,
        (false, true) => 0.01,
    };
    let mut calf = knee;
    calf.lerp(&ankle, 0.40);
    let cuff = V::new(ankle.x, ankle.y - 0.018, ankle.z);
    let mut sections = limb(
        &[
            (hip, 0.087, 0.092),
            (knee, 0.062, 0.067),
            (calf, 0.066, 0.067),
            (cuff, 0.045, 0.046),
        ],
        7,
        PI / 7. + if side > 0. { PI } else { 0. },
    );
    let profile = [
        (1., 0.5),
        (-0.1, 1.),
        (-0.8, 0.7),
        (-1., 0.),
        (-0.8, -0.7),
        (-0.1, -1.),
        (1., -0.5),
    ];
    sections[0] = profile
        .into_iter()
        .enumerate()
        .map(|(i, (x, z))| {
            V::new(
                side * 0.093 - side * x * 0.093,
                if i == 0 || i == 6 { 0.82 } else { 0.89 },
                z * 0.1,
            )
        })
        .collect();
    if side > 0. {
        sections[0].reverse();
    }
    sections
}

pub fn geometry(walk: bool) -> BufferGeometry {
    let mut g = Parts::default();
    head(&mut g, walk);
    let jacket = [
        (1.5, 0.055, 0.052),
        (1.425, 0.20, 0.10),
        (1.365, 0.195, 0.111),
        (1.285, 0.18, 0.115),
        (1.095, 0.152, 0.103),
        (1.015, 0.166, 0.108),
    ]
    .map(|(y, w, d)| {
        [
            (1., 0.45),
            (0.65, 1.),
            (-0.65, 1.),
            (-1., 0.45),
            (-1., -0.45),
            (-0.65, -1.),
            (0.65, -1.),
            (1., -0.45),
        ]
        .into_iter()
        .map(|(x, z)| V::new(x * w, y, z * d))
        .collect()
    });
    g.add(COAT, &loft_geometry(&jacket, END));
    let mut trousers = Parts::default();
    let mut hips = Vec::new();
    for side in [-1., 1.] {
        arm(&mut g, side, walk);
        let sections = leg(&mut g, side, walk);
        hips.extend_from_slice(if side < 0. {
            &sections[0][..]
        } else {
            &sections[0][1..6]
        });
        trousers.add(0, &loft_geometry(&sections, END));
    }
    let waist = ring(V::new(0., 1.04, 0.), 0.157, 0.1, 12, FRAC_PI_2);
    trousers.add(0, &loft_geometry(&[waist, hips], LoftOptions::default()));
    g.add(LEGS, &weld(&trousers.build(), true));
    g.build()
}
