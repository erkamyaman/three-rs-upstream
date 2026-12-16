//! Lofted bodies with wheel arches, curved glass, turned tyres and trim.
use super::parts::Parts;
use std::f64::consts::{FRAC_PI_2, PI};
use three_rs::addons::loft_geometry::{loft_geometry, LoftOptions};
use three_rs::core::BufferAttribute;
use three_rs::geometries::{box_geometry, circle_geometry, circle_geometry_full, lathe_geometry};
use three_rs::{BufferGeometry, Color, Matrix4, Vector3 as V};

const CAPPED: LoftOptions = LoftOptions {
    closed: true,
    cap_start: true,
    cap_end: true,
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Model {
    Sedan,
    Suv,
    Taxi,
}
pub struct Cars {
    pub model: Model,
    pub poses: Vec<Matrix4>,
    pub colors: Vec<f32>,
}
pub fn buckets(placements: &[(Matrix4, u32)]) -> Vec<Cars> {
    let mut groups: Vec<Cars> = Vec::new();
    for (i, &(pose, hex)) in placements.iter().enumerate() {
        let model = if hex == 0xf5c518 {
            Model::Taxi
        } else if (i as u32).wrapping_mul(2654435761) % 100 < 42 {
            Model::Suv
        } else {
            Model::Sedan
        };
        let index = groups
            .iter()
            .position(|g| g.model == model)
            .unwrap_or_else(|| {
                groups.push(Cars {
                    model,
                    poses: vec![],
                    colors: vec![],
                });
                groups.len() - 1
            });
        groups[index].poses.push(pose);
        groups[index]
            .colors
            .extend(Color::from_hex(hex).to_array().map(|c| c as f32));
    }
    groups
}

struct Spec {
    // z, width, shoulder and deck height at each station.
    body: [[f64; 4]; 8],
    base: [V; 2],
    roof: [V; 2],
    radius: f64,
    axle: f64,
    track: f64,
}
const SUV: Spec = Spec {
    body: [
        [2.30, 0.84, 0.84, 0.99],
        [2.15, 0.94, 0.94, 1.10],
        [1.40, 0.98, 1.02, 1.17],
        [0.76, 0.96, 1.04, 1.19],
        [-0.45, 0.96, 1.05, 1.20],
        [-1.40, 0.98, 1.03, 1.21],
        [-2.16, 0.94, 0.94, 1.16],
        [-2.30, 0.84, 0.86, 1.03],
    ],
    base: [V::new(0.86, 1.15, 0.78), V::new(0.87, 1.15, -2.12)],
    roof: [V::new(0.76, 1.73, 0.18), V::new(0.77, 1.75, -1.66)],
    radius: 0.39,
    axle: 1.40,
    track: 0.87,
};
const SEDAN: Spec = Spec {
    body: [
        [2.25, 0.79, 0.67, 0.79],
        [2.11, 0.89, 0.78, 0.91],
        [1.38, 0.94, 0.87, 1.00],
        [0.75, 0.92, 0.89, 1.025],
        [-0.45, 0.92, 0.91, 1.04],
        [-1.38, 0.94, 0.88, 1.06],
        [-2.10, 0.89, 0.77, 0.97],
        [-2.25, 0.81, 0.70, 0.85],
    ],
    base: [V::new(0.82, 0.99, 0.78), V::new(0.83, 1.02, -1.15)],
    roof: [V::new(0.69, 1.45, 0.12), V::new(0.71, 1.47, -0.72)],
    radius: 0.35,
    axle: 1.38,
    track: 0.83,
};
fn mirror(p: V) -> V {
    V::new(-p.x, p.y, p.z)
}
fn body(spec: &Spec) -> BufferGeometry {
    let radius = spec.radius + 0.055;
    let mut stations = spec.body.map(|p| p[0]).to_vec();
    for axle in [-spec.axle, spec.axle] {
        for i in 0..=6 {
            stations.push(axle + radius * (i as f64 / 6. * PI).cos());
        }
    }
    stations.sort_by(|a, b| b.total_cmp(a));
    stations.dedup();
    let sections = stations
        .into_iter()
        .map(|z| {
            let i = spec.body[1..7].partition_point(|p| z < p[0]);
            let a = spec.body[i];
            let b = spec.body[i + 1];
            let t = (z - a[0]) / (b[0] - a[0]);
            let [w, shoulder, deck] = [1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t);
            let distance = (z.abs() - spec.axle).abs();
            let sill = if distance <= radius {
                spec.radius + (radius * radius - distance * distance).max(0.).sqrt()
            } else {
                0.28
            };
            let right = [
                V::new(w * 0.82, sill, z),
                V::new(w * 0.97, sill + (shoulder - sill) * 0.12, z),
                V::new(w, shoulder, z),
                V::new(w * 0.91, deck - 0.025, z),
                V::new(w * 0.52, deck, z),
            ];
            right
                .into_iter()
                .map(mirror)
                .chain(right.into_iter().rev())
                .collect()
        })
        .collect::<Vec<_>>();
    let mut g = loft_geometry(&sections, CAPPED);
    let n = g.normal().unwrap();
    let ids = (0..n.count())
        .map(|i| {
            if n.get_z(i) > 0.9999 {
                7.
            } else if n.get_z(i) < -0.9999 {
                8.
            } else {
                0.
            }
        })
        .collect();
    g.set_attribute("partId", BufferAttribute::new(ids, 1));
    g
}

fn panel([a, b, c, d]: [V; 4], curved: bool) -> BufferGeometry {
    let (cols, rows) = if curved { (4, 2) } else { (1, 1) };
    let mut positions = vec![];
    let mut uv = vec![];
    let mut indices = vec![];
    let mut n = b;
    let mut side = d;
    n.sub(&a).cross(side.sub(&a)).normalize();
    for y in 0..=rows {
        let v = y as f64 / rows as f64;
        for x in 0..=cols {
            let u = x as f64 / cols as f64;
            let mut p = a;
            let mut other = d;
            p.lerp(&b, u).lerp(other.lerp(&c, u), v);
            if curved {
                let arch = 4. * u * (1. - u);
                p.y += arch * v * 0.035;
                p.add_scaled_vector(&n, arch * 4. * v * (1. - v) * 0.025);
            }
            positions.extend(p.to_array().map(|v| v as f32));
            uv.extend([u as f32, v as f32]);
            if x < cols && y < rows {
                let i = y * (cols + 1) + x;
                let j = i + cols + 1;
                indices.extend([i, i + 1, j, i + 1, j + 1, j]);
            }
        }
    }
    let mut g = BufferGeometry::new();
    g.set_attribute("position", BufferAttribute::new(positions, 3));
    g.set_attribute("uv", BufferAttribute::new(uv, 2));
    g.set_index(&indices);
    g.compute_vertex_normals();
    g
}
pub fn geometry(model: Model) -> BufferGeometry {
    let spec = if model == Model::Suv { &SUV } else { &SEDAN };
    let mut g = Parts::default();
    g.add(0, &body(spec));
    let [fr, rr] = spec.base;
    let [fl, rl] = spec.base.map(mirror);
    let [tfr, trr] = spec.roof;
    let [tfl, trl] = spec.roof.map(mirror);
    g.add(1, &panel([fl, fr, tfr, tfl], true));
    g.add(1, &panel([rr, rl, trl, trr], true));
    g.add(1, &panel([fr, rr, trr, tfr], false));
    g.add(1, &panel([rl, fl, tfl, trl], false));
    let roof = spec.roof.map(|p| {
        (0..5)
            .map(|i| {
                let u = i as f64 / 4.;
                V::new((u * 2. - 1.) * p.x, p.y + 4. * u * (1. - u) * 0.035, p.z)
            })
            .collect()
    });
    g.add(
        0,
        &loft_geometry(
            &roof,
            LoftOptions {
                closed: false,
                ..Default::default()
            },
        ),
    );
    let r = spec.radius;
    let rim = r * 0.64;
    let width = r * 0.68;
    let profile = [
        (r * 0.93, -width * 0.44),
        (r, -width * 0.12),
        (r * 0.98, width * 0.27),
        (rim + 0.014, width * 0.44),
    ];
    for side in [-1., 1.] {
        for z in [-spec.axle, spec.axle] {
            let x = side * spec.track;
            g.add(
                2,
                lathe_geometry(&profile, 24)
                    .rotate_z(-side * FRAC_PI_2)
                    .translate(x, r, z),
            );
            g.add(
                3,
                lathe_geometry(&[profile[3], (rim, width * 0.29)], 24)
                    .rotate_z(-side * FRAC_PI_2)
                    .translate(x, r, z),
            );
            let mut hub = circle_geometry(rim, 24);
            hub.get_attribute_mut("position").unwrap().set_z(0, -0.015);
            hub.compute_vertex_normals();
            g.add(
                3,
                hub.rotate_y(side * FRAC_PI_2)
                    .translate(x + side * width * 0.29, r, z),
            );
            g.add(
                4,
                circle_geometry_full(r + 0.06, 8, 0., PI)
                    .rotate_y(side * FRAC_PI_2)
                    .translate(x - side * (width * 0.5 + 0.02), r, z),
            );
        }
        g.add(
            5,
            box_geometry(0.16, 0.1, 0.2, 1, 1, 1)
                .rotate_y(side * 0.2)
                .translate(side * (spec.body[2][1] + 0.06), fr.y + 0.05, fr.z - 0.16),
        );
        if model == Model::Suv {
            let rails = [0.06, 0.13, 0.87, 0.94].map(|t| {
                let z = tfr.z + (trr.z - tfr.z) * t;
                let w = tfr.x + (trr.x - tfr.x) * t;
                let y = tfr.y
                    + (trr.y - tfr.y) * t
                    + (1. - (0.63 / w).powi(2)) * 0.035
                    + if t == 0.06 || t == 0.94 { 0.005 } else { 0.05 };
                let x = side * 0.63;
                vec![
                    V::new(x - 0.022, y + 0.018, z),
                    V::new(x + 0.022, y + 0.018, z),
                    V::new(x + 0.022, y - 0.018, z),
                    V::new(x - 0.022, y - 0.018, z),
                ]
            });
            g.add(4, &loft_geometry(&rails, CAPPED));
        }
    }
    if model == Model::Taxi {
        let y = (tfr.y + trr.y) / 2. + 0.04;
        let section = |w: f64, d: f64, y: f64| {
            vec![
                V::new(w, y, d),
                V::new(-w, y, d),
                V::new(-w, y, -d),
                V::new(w, y, -d),
            ]
        };
        g.add(
            6,
            loft_geometry(
                &[section(0.16, 0.065, y + 0.1), section(0.20, 0.095, y)],
                CAPPED,
            )
            .translate(0., 0., -0.2),
        );
    }
    g.build()
}
