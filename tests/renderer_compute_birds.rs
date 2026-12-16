//! A frozen screenshot does not exercise any of the birds' steering forces.
#[path = "../examples/webgpu_compute_birds.rs"]
#[allow(dead_code)]
mod page;

use three_rs::nodes::tsl::{float, instance_index, instanced_array, vec4_join, StorageArray};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::{Raycaster, Renderer, RendererParameters, Vector3};

fn read_vec3(renderer: &mut Renderer, data: &StorageArray) -> Vec<[f32; 3]> {
    // WGSL storage pads vec3 to 16 bytes. Use a vec4 copy to read that stride.
    let packed = instanced_array(data.count(), Type::Vec4);
    let pass = ComputeFlow::new(
        vec![packed
            .element(instance_index())
            .assign(vec4_join(vec![data.element(instance_index()), float(1.)]))],
        data.count(),
    );
    renderer.compute(&pass).unwrap();
    let buffer = renderer.read_storage_buffer(&packed).unwrap();
    buffer
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| [v[0], v[1], v[2]])
        .collect()
}

fn close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 1e-4,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn a_real_timestep_updates_steering_positions_and_wing_phase() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    let ray = Raycaster::new(
        Vector3::new(0., 0., 1000.),
        Vector3::new(0., 0., -1.),
        0.,
        5000.,
    );
    let flock = page::Flock::new(
        &[200., 0., 0., -200., 0., 0., 75., 0., 0.],
        &[2., 0., 0., -2., 0., 0., 0., 0., 0.],
    );
    flock.advance(&mut renderer, 0.1, &ray);
    // Neither outer bird has neighbors or is inside the pointer ray.
    // Center attraction removes 5 * dt from its speed. The third is
    // 75 units from the ray and receives a radial impulse of 7.5.
    let velocities = read_vec3(&mut renderer, &flock.velocities);
    let positions = read_vec3(&mut renderer, &flock.positions);
    let phases = renderer.read_storage_buffer(&flock.phases).unwrap();
    for (i, (v, x)) in [(1.5_f32, 202.25_f32), (-1.5, -202.25), (7., 85.5)]
        .into_iter()
        .enumerate()
    {
        close(velocities[i][0], v);
        close(positions[i][0], x);
        close(phases[i], 1.1 + v.abs() * 0.3);
        assert_eq!(&velocities[i][1..], &[0., 0.]);
        assert_eq!(&positions[i][1..], &[0., 0.]);
    }

    // Symmetric repulsion within the default 55-unit zone. Both birds
    // are to the right of the center and outside the ray.
    let flock = page::Flock::new(&[200., 0., 0., 220., 0., 0.], &[0.; 6]);
    flock.advance(&mut renderer, 0.1, &ray);
    let velocities = read_vec3(&mut renderer, &flock.velocities);
    let repulsion = (15. * 55. / (20. * 20.) - 1.) * 0.1;
    close(velocities[0][0], -0.5 - repulsion);
    close(velocities[1][0], -0.5 + repulsion);
}
