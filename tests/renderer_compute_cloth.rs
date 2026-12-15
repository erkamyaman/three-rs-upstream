//! The reference frame has a frozen clock. Exercise both hidden compute
//! kernels on a real GPU and check the draped and wire views independently.
#[path = "../examples/webgpu_compute_cloth.rs"]
#[allow(dead_code)]
mod page;
use three_rs::nodes::tsl::{float, instance_index, instanced_array, vec4_join};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::testing::pin_time;
use three_rs::Vector3;

fn positions(app: &mut page::App) -> Vec<[f32; 4]> {
    // Convert padded storage vec3 values to tightly packed vec4 for readback.
    let src = &app.simulation.positions;
    let packed = instanced_array(src.count(), Type::Vec4);
    let pass = ComputeFlow::new(
        vec![packed
            .element(instance_index())
            .assign(vec4_join(vec![src.element(instance_index()), float(1.)]))],
        src.count(),
    );
    app.renderer.compute(&pass).unwrap();
    let buf = app.renderer.read_storage_buffer(&packed).unwrap();
    assert!(buf.iter().all(|v| v.is_finite()));
    buf.as_chunks::<4>().0.to_vec()
}

#[test]
fn fixed_anchors_free_fall_and_collision_survive_live_compute_steps() {
    pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    assert_eq!(app.timestamp, 0.);
    let p0 = positions(&mut app);
    assert_eq!(p0.len(), 961);
    assert_eq!(app.simulation.springs.count(), 3660);
    assert_eq!(p0[480], [0., 0.5, 0.5, 1.]);
    app.simulation.wind.set(vec![0.]);
    // Exact one-substep delta. Gravity is independent of the timer.
    pin_time(Some(3.));
    page::animate(&mut app);
    let p1 = positions(&mut app);
    assert_eq!(app.timestamp, page::STEP);
    assert!((p1[480][1] - 0.49995).abs() < 1e-6);
    assert!((p1[480][2] - 0.5).abs() < 1e-6);
    let center = Vector3::new(0., 0.5, 0.4);
    app.simulation.step(&mut app.renderer, center, true);
    let p2 = positions(&mut app);
    assert!((p2[480][2] - 0.55).abs() < 1e-5);
    // The neighboring spring must pull even after disabling the collider.
    app.simulation.step(&mut app.renderer, center, false);
    let p3 = positions(&mut app);
    assert!(p3[480][2] > p2[480][2] && p3[480][2] < 0.599);
    app.wireframe = true;
    app.show_sphere = false;
    app.simulation.wind.set(vec![2.]);
    pin_time(Some(103.));
    page::animate(&mut app);
    assert!((app.timestamp - 7. * page::STEP).abs() < 1e-12);
    let p4 = positions(&mut app);
    for i in (0..961).step_by(155) {
        assert_eq!(p4[i], p0[i]);
    }
    assert_ne!(p4[30][2], p0[30][2]);
    assert!(!app.sphere.borrow().visible && !app.cloth.borrow().visible);
    assert!(app.wire.iter().all(|m| m.borrow().visible));
    let (_, _, wire) = app.renderer.read_canvas_pixels().unwrap();
    // Hide only the spring mesh at the same time and camera.
    app.wire[1].borrow_mut().visible = false;
    app.renderer.render(&app.scene, &mut app.camera);
    let (_, _, vertices) = app.renderer.read_canvas_pixels().unwrap();
    assert!(wire.iter().zip(&vertices).filter(|(a, b)| a != b).count() > 1000);
    pin_time(None);
}
