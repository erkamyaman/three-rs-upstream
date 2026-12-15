//! Compare the simulation with the seeds and formulas emitted by Three's
//! pinned Init and Update Particles WGSL, independent of the JPEG baseline.

#[path = "../examples/webgpu_tsl_compute_attractors_particles.rs"]
#[allow(dead_code)]
mod page;

use three_rs::nodes::tsl::{float, instanced_array, vec4_join};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::Vector3;

const INDICES: [u32; 3] = [0, 12345, (page::PARTICLE_COUNT - 1) as u32];

fn state(app: &mut page::App) -> Vec<f32> {
    // Padded vec3 buffers are 16-byte strided. Copy both into one vec4 view.
    let output = instanced_array(2 * INDICES.len(), Type::Vec4);
    let mut copy = Vec::new();
    for (i, index) in INDICES.into_iter().enumerate() {
        for (j, array) in [&app.positions, &app.velocities].into_iter().enumerate() {
            copy.push(
                output
                    .element((i * 2 + j) as u32)
                    .assign(vec4_join(vec![array.element(index), float(0.)])),
            );
        }
    }
    app.renderer.compute(&ComputeFlow::new(copy, 1)).unwrap();
    app.renderer.read_storage_buffer(&output).unwrap()
}

fn reference(i: u32) -> (Vector3, Vector3) {
    let hash = |seed: u32| {
        let s = (i + seed).wrapping_mul(747796405).wrapping_add(2891336453);
        let word = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
        f64::from(((word >> 22) ^ word) as f32) / 4294967296.
    };
    let mut p = Vector3::new(
        (hash(2952395) - 0.5) * 5.,
        (hash(11127864) - 0.5) * 0.2,
        (hash(8233502) - 0.5) * 5.,
    );
    let phi = hash(16418961) * std::f64::consts::TAU;
    let theta = hash(7614984) * std::f64::consts::PI;
    let mut v = Vector3::new(phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos());
    v.multiply_scalar(0.05);
    let mass = (hash(975641) - 0.25) / 0.75 * 1e4;
    let up = Vector3::new(0., 1., 0.);
    let mut force = Vector3::ZERO;
    for (mut direction, axis) in [
        (Vector3::new(-1., 0., 0.), up),
        (Vector3::new(1., 0., -0.5), up),
        (
            Vector3::new(0., 0.5, 1.),
            Vector3::new(1., 0., -0.5).normalized(),
        ),
    ] {
        direction.sub(&p);
        let strength = 1e7 * mass * 6.67e-11 / direction.length_sq();
        force.add_scaled_vector(&direction.normalized(), strength);
        force.add_scaled_vector(&axis.crossed(&direction), strength * 2.75);
    }
    v.add_scaled_vector(&force, 1. / 60.);
    if v.length() > 8. {
        v.set_length(8.);
    }
    v.multiply_scalar(0.9);
    // The initial box spans only +/-2.5 and the max step is 8/60, so
    // wrapping to [-4,4) does not affect any first-frame coordinate.
    p.add_scaled_vector(&v, 1. / 60.);
    (p, v)
}

#[test]
fn attractors_advance_reset_and_follow_live_transforms() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    let first = state(&mut app);
    for (i, chunk) in INDICES.into_iter().zip(first.as_chunks::<8>().0) {
        let (p, v) = reference(i);
        for (offset, expected) in [(0, p), (4, v)] {
            for (actual, want) in chunk[offset..offset + 3].iter().zip(expected.to_array()) {
                assert!(
                    (f64::from(*actual) - want).abs() < 1e-4,
                    "particle {i}: {actual} != {want}"
                );
            }
        }
    }
    page::reset(&mut app);
    page::animate(&mut app);
    assert_eq!(state(&mut app), first);
    page::reset(&mut app);
    app.attractors[0].reference.borrow_mut().position.x -= 3.;
    page::animate(&mut app);
    assert_ne!(state(&mut app), first);
}
