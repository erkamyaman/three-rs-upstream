//! Exercise the live noise uniforms through the actual raycast drag path.

#[path = "../examples/webgpu_tsl_procedural_terrain.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn dragging_shifts_the_height_field_and_releasing_restores_orbit() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    let initial = app.renderer.read_canvas_pixels().unwrap().2;
    let camera = app.camera.node.borrow().position;
    page::pointer_move(&mut app, 400., 250., 800., 500.);
    page::pointer_down(&mut app);
    assert!(!app.controls.enabled);
    page::pointer_move(&mut app, 460., 280., 800., 500.);
    page::animate(&mut app);
    let moved = app.settings.offset.get();
    assert!(moved.iter().any(|v| v.abs() > 0.1), "offset: {moved:?}");
    assert!(app.camera.node.borrow().position.distance_to(&camera) < 1e-8);
    let shifted = app.renderer.read_canvas_pixels().unwrap().2;
    let changed = initial
        .iter()
        .zip(&shifted)
        .filter(|(a, b)| a.abs_diff(**b) > 16)
        .count();
    assert!(
        changed > 1000,
        "terrain did not move, changed channels: {changed}"
    );
    page::pointer_up(&mut app);
    assert!(app.controls.enabled);
    page::pointer_move(&mut app, 500., 210., 800., 500.);
    page::animate(&mut app);
    assert_eq!(app.settings.offset.get(), moved);
}
