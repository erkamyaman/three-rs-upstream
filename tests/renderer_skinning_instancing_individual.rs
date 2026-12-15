//! Check the computed positions and normals, including rows hidden behind
//! other bodies. A correct static readback does not prove that subsequent
//! uploads replace the bone matrices used by the kernel.
#[path = "../examples/webgpu_skinning_instancing_individual.rs"]
#[allow(dead_code)]
mod page;

use three_rs::math::Vector4;
use three_rs::{Matrix3, Matrix4, Vector3};

fn check_frame(app: &mut page::App) -> Vec<f32> {
    page::animate(app);
    let crowd = &app.crowd;
    let renderer = &mut app.renderer;
    let matrices = |words: Vec<f32>| {
        words
            .as_chunks::<16>()
            .0
            .iter()
            .map(|m| Matrix4 {
                elements: m.map(f64::from),
            })
            .collect::<Vec<_>>()
    };
    let transforms = matrices(
        renderer
            .read_storage_buffer(&crowd.instance_matrices)
            .unwrap(),
    );
    let poses = matrices(renderer.read_storage_buffer(&crowd.bone_matrices).unwrap());
    let vertices = renderer.read_storage_buffer(&crowd.vertices).unwrap();

    let source = crowd.source.borrow();
    let skin = source.payload.skinned_mesh().unwrap();
    let attribute = |name| skin.mesh.geometry.get_attribute(name).unwrap();
    let position = attribute("position");
    let normal = attribute("normal");
    let joints = attribute("skinIndex");
    let weights = attribute("skinWeight");
    let count = position.count();
    assert_eq!(poses.len(), 65 * page::COUNT);
    assert_eq!(vertices.len(), 8 * count * page::COUNT);
    for (i, transform) in transforms.iter().enumerate() {
        let radius = transform.elements[12].hypot(transform.elements[13]);
        assert!((radius - if i < 10 { 175. } else { 340. }).abs() < 1e-4);
        let mut normal_matrix = Matrix3::identity();
        normal_matrix.get_normal_matrix(transform);
        let belly = [0., 0., 0., 0.75, 1.6][i % 5];
        // Sample across each of the 30 rows, including the last lane.
        for v in (0..count).step_by(131).chain([count - 1]) {
            let y = position.get_y(v);
            let stretch = 1. + belly * 0.8 * (1. - (y - 0.94).abs() / 0.3).max(0.);
            let mut p = Vector4::new(
                position.get_x(v) * stretch,
                y,
                position.get_z(v) * stretch,
                1.,
            );
            let mut n = Vector4::new(normal.get_x(v), normal.get_y(v), normal.get_z(v), 0.);
            // Independent CPU evaluation: apply each influence to a point
            // and a direction in bind space, then add the weighted results.
            for vector in [&mut p, &mut n] {
                vector.apply_matrix4(&skin.bind_matrix);
                let mut sum = Vector4::new(0., 0., 0., 0.);
                for c in 0..4 {
                    let bone = i * 65 + joints.get_component(v, c) as usize;
                    let mut contribution = *vector;
                    contribution.apply_matrix4(&poses[bone]);
                    sum.add_scaled_vector(&contribution, weights.get_component(v, c));
                }
                *vector = *sum.apply_matrix4(&skin.bind_matrix_inverse);
            }
            p.w = 1.;
            p.apply_matrix4(transform);
            let mut normal = Vector3::new(n.x, n.y, n.z);
            normal.apply_normal_matrix(&normal_matrix);
            let offset = (i * count + v) * 8;
            let expected = [p.x, p.y, p.z, 1., normal.x, normal.y, normal.z, 0.];
            for (j, value) in expected.iter().enumerate() {
                let actual = vertices[offset + j] as f64;
                let epsilon = if j < 3 { 2e-4 } else { 1e-5 };
                assert!(
                    (value - actual).abs() < epsilon,
                    "row {i}, vertex {v}, component {j}: expected {value}, got {actual}"
                );
            }
        }
    }
    vertices
}

#[test]
fn skinning_reads_each_instances_own_pose_and_updates_all_rows() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let first = check_frame(&mut app);
    three_rs::testing::pin_time(Some(375.));
    let next = check_frame(&mut app);
    let stride = first.len() / page::COUNT;
    for (i, (a, b)) in first
        .chunks_exact(stride)
        .zip(next.chunks_exact(stride))
        .enumerate()
    {
        assert!(
            a.iter().zip(b).any(|(old, new)| (old - new).abs() > 1.),
            "stale pose in row {i}"
        );
    }
    three_rs::testing::pin_time(None);
}
