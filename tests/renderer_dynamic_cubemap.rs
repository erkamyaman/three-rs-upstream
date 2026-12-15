#[path = "../examples/webgpu_cubemap_dynamic.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn a_second_capture_replaces_the_filtered_reflection_without_changing_the_sky() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    let source = app.probe.render_target.texture.clone();
    assert_eq!(source.pmrem_version(), 1);
    let face = |app: &mut page::App| {
        app.renderer
            .read_cube_pixels_rgba16f(app.reflected.texture(), 0, 0)
            .unwrap()
            .2
    };
    let sky = |app: &mut page::App| {
        app.renderer
            .read_cube_pixels_rgba16f(app.sky.texture(), 0, 0)
            .unwrap()
            .2
    };
    let first = face(&mut app);
    let background = sky(&mut app);
    // Move the box out of the +X view without moving the observer, changing
    // the material or running another animation step.
    app.cube.borrow_mut().position.set(-30., 0., 0.);
    page::capture(&mut app);
    assert_eq!(source.pmrem_version(), 2);
    assert!(app.sphere.borrow().visible);
    let second = face(&mut app);
    assert!(
        first
            .iter()
            .zip(&second)
            .filter(|(a, b)| (*a - *b).abs() > 0.01)
            .count()
            > 100
    );
    assert!(background == sky(&mut app));
    // A second consumer update without a capture must do no additional work.
    let calls = app.renderer.info().render.calls;
    app.reflected.update(&mut app.renderer).unwrap();
    assert_eq!(calls, app.renderer.info().render.calls);
    assert!(second == face(&mut app));
}
