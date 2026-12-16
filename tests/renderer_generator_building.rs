//! Freeze orbit so the building seed and sun direction can be tested separately.
#[allow(dead_code)]
#[path = "../examples/webgpu_generator_building.rs"]
mod page;

#[test]
fn tower_seed_and_sun_change_the_same_scene() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    app.controls.auto_rotate = false;
    let frame = |app: &mut page::App| {
        app.renderer.render(&app.scene, &mut app.camera);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let changed = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .filter(|(x, y)| x.abs_diff(**y) > 20)
            .count()
    };
    let first = frame(&mut app);
    let mut next = app.parameters;
    next.seed = 3;
    app.generate(next);
    let arcade = frame(&mut app);
    assert!(changed(&first, &arcade) > 1000);
    let position = app.sun_light.borrow().position;
    app.update_sun(11.);
    assert!(position.distance_to(&app.sun_light.borrow().position) > 1.);
    assert!(changed(&arcade, &frame(&mut app)) > 10000);
}
