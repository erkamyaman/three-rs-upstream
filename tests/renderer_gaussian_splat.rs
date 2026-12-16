//! SPZLoader.js and GaussianSplat.js measurements on the pinned Lion model.
#[path = "../examples/webgpu_gaussian_splat.rs"]
#[allow(dead_code)]
mod page;
use page::{animate, pointer_down, pointer_up, spz};
use three_rs::Vector3;

#[test]
fn reject_invalid_and_truncated_spz() {
    let model =
        std::fs::read(three_rs::testing::three_js_dir().join("examples/models/spz/lion.v3.spz"))
            .unwrap();
    for n in [0, 10, 1000, model.len() - 3] {
        assert!(spz::decode(&model[..n]).is_err());
    }
}
#[test]
fn lion_bounds_picking_and_orbit() {
    let mut app = page::init();
    assert_eq!(app.points.len(), 195099);
    let first = &app.points[0];
    assert_eq!(first.position, [-0.25219727, -0.41918945, -0.27490234]);
    assert_eq!(first.color.to_le_bytes(), [255, 255, 255, 3]);
    let expected = [
        4.5213394e-5,
        -1.008116e-5,
        -1.3418586e-5,
        2.2572956e-6,
        2.99039e-6,
        3.9957627e-6,
    ];
    for (value, want) in first.cov.into_iter().zip(expected) {
        assert!((value - want).abs() < 1e-10);
    }
    let (center, radius) = spz::bounds(&app.points, false);
    assert_eq!(
        center,
        Vector3::new(-0.0255126953125, 0.1600341796875, 0.05078125)
    );
    assert!((radius - 0.4408221473368334).abs() < 1e-9);
    assert!((app.radius - 0.4522181703884482).abs() < 1e-6);
    animate(&mut app);
    let before = app.renderer.read_canvas_pixels().unwrap().2;
    assert_eq!(app.renderer.info().render.triangles, 390200);
    pointer_down(&mut app, 400., 250.);
    pointer_up(&mut app, 408., 250.);
    assert!(app.hit.is_none());
    pointer_down(&mut app, 400., 250.);
    pointer_up(&mut app, 400., 250.);
    assert!(app.hit.is_some());
    animate(&mut app);
    let clicked = app.renderer.read_canvas_pixels().unwrap().2;
    assert_ne!(
        before.get(4 * 200400..4 * 200401),
        clicked.get(4 * 200400..4 * 200401)
    );
    pointer_down(&mut app, 10., 10.);
    pointer_up(&mut app, 10., 10.);
    assert!(app.hit.is_none());
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 == before);
    app.camera.node.borrow_mut().position.x += 0.4;
    animate(&mut app);
    let after = app.renderer.read_canvas_pixels().unwrap().2;
    assert!(after.iter().zip(&before).filter(|(a, b)| a != b).count() > 10000);
}
