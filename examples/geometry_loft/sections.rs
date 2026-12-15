//! Parametric sections from webgpu_geometry_loft.html. Keep the source
//! sections for the line overlay, including its first and last rings.
use std::{
    f64::consts::{PI, TAU},
    rc::Rc,
};
use three_rs::addons::loft_geometry::{loft_geometry, LoftOptions};
use three_rs::core::BufferAttribute;
use three_rs::extras::{Curve, SplineCurve};
use three_rs::{BufferGeometry, Vector2, Vector3 as V};

pub struct Loft {
    pub surface: Rc<BufferGeometry>,
    pub lines: Rc<BufferGeometry>,
}
const CLOSED: LoftOptions = LoftOptions {
    closed: true,
    cap_start: false,
    cap_end: false,
};
const CAPPED: LoftOptions = LoftOptions {
    closed: true,
    cap_start: true,
    cap_end: true,
};
fn loft(sections: Vec<Vec<V>>, options: LoftOptions) -> Loft {
    let surface = loft_geometry(&sections, options);
    let stride = (sections.len() as f64 / 20.).round().max(1.) as usize;
    let mut positions = Vec::new();
    for (i, ring) in sections.iter().enumerate() {
        if i % stride != 0 && i + 1 != sections.len() {
            continue;
        }
        let segments = ring.len() - usize::from(!options.closed);
        for j in 0..segments {
            for p in [ring[j], ring[(j + 1) % ring.len()]] {
                positions.extend(p.to_array().map(|v| v as f32));
            }
        }
    }
    let mut lines = BufferGeometry::new();
    lines.set_attribute("position", BufferAttribute::new(positions, 3));
    Loft {
        surface: Rc::new(surface),
        lines: Rc::new(lines),
    }
}
fn ring(n: usize, f: impl Fn(f64) -> V) -> Vec<V> {
    (0..n).map(|j| f(j as f64 / n as f64 * TAU)).collect()
}
fn sections(n: usize, f: impl Fn(f64) -> Vec<V>) -> Vec<Vec<V>> {
    (0..=n).map(|i| f(i as f64 / n as f64)).collect()
}
fn revolve(profile: &[Vector2], n: usize) -> Vec<Vec<V>> {
    profile
        .iter()
        .map(|p| ring(n, |a| V::new(a.sin() * p.x, p.y, a.cos() * p.x)))
        .collect()
}
fn smooth(x: f64, a: f64, b: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn pedestal(radius: f64, height: f64) -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(radius * 1.06, 0.),
        Vector2::new(radius * 1.06, height * 0.1),
        Vector2::new(radius * 1.06, height * 0.1),
        Vector2::new(radius * 0.98, height * 0.16),
        Vector2::new(radius * 0.94, height * 0.55),
        Vector2::new(radius * 0.97, height * 0.84),
        Vector2::new(radius * 1.04, height * 0.88),
        Vector2::new(radius * 1.04, height * 0.97),
        Vector2::new(radius * 1.04, height * 0.97),
        Vector2::new(radius * 0.98, height),
        Vector2::new(radius * 0.98, height),
        Vector2::new(radius * 0.5, height - 0.004),
        Vector2::new(0.2, height),
    ];
    loft(revolve(&profile, 48), CAPPED)
}
pub fn cup() -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(0.7, 0.04),
        Vector2::new(1.05, 0.1),
        Vector2::new(1.75, 0.55),
        Vector2::new(2.25, 1.45),
        Vector2::new(2.36, 2.2),
        Vector2::new(2.3, 3.1),
        Vector2::new(2.22, 3.82),
        Vector2::new(2.18, 3.95),
        Vector2::new(2.06, 3.8),
        Vector2::new(2.18, 2.2),
        Vector2::new(1.5, 0.75),
        Vector2::new(0.9, 0.55),
        Vector2::new(0.2, 0.62),
    ];
    let points = SplineCurve::new(profile).get_points(120);
    loft(revolve(&points, 64), CAPPED)
}
pub fn saucer() -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(1.3, 0.08),
        Vector2::new(2.6, 0.35),
        Vector2::new(3.7, 0.8),
        Vector2::new(4.2, 1.),
        Vector2::new(3.4, 0.68),
        Vector2::new(2., 0.3),
        Vector2::new(1., 0.18),
        Vector2::new(0.2, 0.26),
    ];
    let points = SplineCurve::new(profile).get_points(120);
    loft(revolve(&points, 64), CAPPED)
}
pub fn handle() -> Loft {
    let profile = vec![
        Vector2::new(2.2, 3.3),
        Vector2::new(2.9, 3.45),
        Vector2::new(3.6, 2.85),
        Vector2::new(3.65, 1.95),
        Vector2::new(3., 1.2),
        Vector2::new(1.78, 1.05),
    ];
    let path = SplineCurve::new(profile);
    let rings = sections(60, |t| {
        let p = path.get_point(t);
        let tangent = path.get_tangent(t);
        let scale = (1. - 0.25 * t)
            * (0.28 + 0.72 * smooth(t, 0., 0.12))
            * (0.28 + 0.72 * (1. - smooth(t, 0.88, 1.)));
        ring(16, |phi| {
            let radial = 0.22 * scale * phi.cos();
            V::new(
                p.x - radial * tangent.y,
                p.y + radial * tangent.x,
                0.27 * scale * phi.sin(),
            )
        })
    });
    loft(rings, CLOSED)
}
pub fn vase() -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(1.05, 0.05),
        Vector2::new(1.5, 0.3),
        Vector2::new(2.1, 1.4),
        Vector2::new(2.2, 2.3),
        Vector2::new(1.8, 3.6),
        Vector2::new(1.2, 4.8),
        Vector2::new(0.85, 5.8),
        Vector2::new(0.72, 6.6),
        Vector2::new(0.8, 7.3),
        Vector2::new(1.1, 7.9),
        Vector2::new(1.3, 8.2),
    ];
    let points = SplineCurve::new(profile).get_points(100);
    loft(
        revolve(&points, 48),
        LoftOptions {
            cap_start: true,
            ..CLOSED
        },
    )
}
pub fn mushroom_cap() -> Loft {
    let profile = vec![
        Vector2::new(0.35, 2.02),
        Vector2::new(1.1, 2.),
        Vector2::new(1.65, 2.15),
        Vector2::new(1.78, 2.4),
        Vector2::new(1.5, 2.85),
        Vector2::new(0.95, 3.18),
        Vector2::new(0.2, 3.32),
    ];
    let points = SplineCurve::new(profile).get_points(80);
    loft(
        revolve(&points, 48),
        LoftOptions {
            cap_end: true,
            ..CLOSED
        },
    )
}
pub fn mushroom_stem() -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(0.55, 0.05),
        Vector2::new(0.45, 0.9),
        Vector2::new(0.4, 1.7),
        Vector2::new(0.42, 2.3),
    ];
    let points = SplineCurve::new(profile).get_points(60);
    loft(revolve(&points, 32), CAPPED)
}
pub fn goblet() -> Loft {
    let profile = vec![
        Vector2::new(0.2, 0.),
        Vector2::new(1.25, 0.05),
        Vector2::new(1.35, 0.2),
        Vector2::new(0.6, 0.5),
        Vector2::new(0.28, 0.9),
        Vector2::new(0.24, 1.7),
        Vector2::new(0.7, 2.15),
        Vector2::new(1.15, 2.8),
        Vector2::new(1.28, 3.5),
        Vector2::new(1.27, 3.62),
        Vector2::new(1.16, 3.5),
        Vector2::new(0.95, 2.85),
        Vector2::new(0.45, 2.25),
        Vector2::new(0.2, 2.32),
    ];
    let points = SplineCurve::new(profile).get_points(140);
    loft(revolve(&points, 48), CAPPED)
}
pub fn stanchion() -> Loft {
    let profile = vec![
        Vector2::new(0.16, 0.),
        Vector2::new(0.42, 0.04),
        Vector2::new(0.46, 0.12),
        Vector2::new(0.28, 0.22),
        Vector2::new(0.08, 0.38),
        Vector2::new(0.06, 1.),
        Vector2::new(0.06, 1.85),
        Vector2::new(0.11, 1.95),
        Vector2::new(0.19, 2.08),
        Vector2::new(0.2, 2.2),
        Vector2::new(0.11, 2.3),
        Vector2::new(0.04, 2.34),
    ];
    let points = SplineCurve::new(profile).get_points(80);
    loft(revolve(&points, 24), CAPPED)
}

pub fn shell() -> Loft {
    let turns = 3.;
    let scale = (0.18 * turns * TAU).exp();
    let rings = sections(150, |t| {
        let angle = turns * TAU * t;
        let e = (0.18 * angle).exp() / scale;
        ring(32, |phi| {
            let r = 3. * e + 2.4 * e * phi.cos();
            V::new(
                r * angle.sin(),
                4.5 * (1. - e) + 2.4 * e * phi.sin(),
                r * angle.cos(),
            )
        })
    });
    loft(rings, CLOSED)
}
pub fn star() -> Loft {
    let rings = sections(60, |t| {
        let twist = t * PI / 3.;
        let scale = 1. - 0.35 * (t * PI).sin();
        ring(96, |a| {
            let r = (2.4 + 0.7 * (5. * a).cos()) * scale;
            V::new((a + twist).sin() * r, t * 10., (a + twist).cos() * r)
        })
    });
    loft(rings, CAPPED)
}
pub fn ribbon() -> Loft {
    let strips = sections(120, |t| {
        let a = t * TAU * 2.5;
        let (x, z) = (3. * a.sin(), 3. * a.cos());
        vec![V::new(x, t * 7.5, z), V::new(x, t * 7.5 + 2., z)]
    });
    loft(
        strips,
        LoftOptions {
            closed: false,
            ..CLOSED
        },
    )
}
pub fn toothpaste() -> Loft {
    let rings = sections(80, |t| {
        let r = 0.5 + 0.28 * smooth(t, 0.08, 0.2);
        let crimp = smooth(t, 0.3, 0.95);
        let width = r * (1. - crimp) + 1.15 * crimp;
        let depth = r * (1. - crimp) + 0.05 * crimp;
        ring(48, |a| V::new(a.sin() * width, t * 4.2, a.cos() * depth))
    });
    loft(rings, CAPPED)
}
pub fn pumpkin() -> Loft {
    let rings = sections(60, |t| {
        let radius = 1.85 * (PI * (0.03 + 0.94 * t)).sin().powf(0.62);
        let creases = 0.15 * (PI * t).sin();
        let y = 2.05 * t - 0.75 * smooth(t, 0.8, 1.);
        ring(96, |a| {
            let lobe = (3.5 * a).cos().abs().powf(0.35);
            let r = radius * (1. - creases + creases * lobe);
            V::new(a.sin() * r, y, a.cos() * r)
        })
    });
    loft(rings, CAPPED)
}
pub fn pumpkin_stem() -> Loft {
    let rings = sections(30, |t| {
        let radius = 0.2 - 0.09 * t + 0.14 * (1. - t).powi(4);
        let lean = 0.45 * t * t;
        ring(32, |a| {
            let r = radius * (0.92 + 0.13 * (2.5 * a).cos().abs().sqrt());
            V::new(lean + a.sin() * r, 1.3 + 1.15 * t, a.cos() * r)
        })
    });
    loft(
        rings,
        LoftOptions {
            cap_end: true,
            ..CLOSED
        },
    )
}
pub fn rope(length: f64) -> Loft {
    let rings = sections(40, |t| {
        let x = (t - 0.5) * length;
        let y = -0.9 * 4. * t * (1. - t);
        let ty = -0.9 * 4. * (1. - 2. * t);
        let tl = (length * length + ty * ty).sqrt();
        ring(16, |phi| {
            let radius = 0.08 * phi.cos();
            V::new(
                x - radius * ty / tl,
                y + radius * length / tl,
                0.08 * phi.sin(),
            )
        })
    });
    loft(rings, CLOSED)
}
pub fn curtain() -> Loft {
    let rings = sections(30, |t| {
        ring(480, |a| {
            let folds = (1.2 - 0.5 * t) * (a * 48. + t * 2.).sin();
            let sway = 0.5 * (a * 5. + t * 3.).sin();
            let r = 55. + folds + sway;
            V::new(a.sin() * r, -5. + 25. * t, a.cos() * r)
        })
    });
    loft(rings, CLOSED)
}
