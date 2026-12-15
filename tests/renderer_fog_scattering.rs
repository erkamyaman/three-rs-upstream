//! Verify that the half-resolution blur participates in the final composite,
//! and that the same density change drives clipping and fog.
#[allow(dead_code)]
#[path = "../examples/webgpu_custom_fog_scattering.rs"]
mod page;

#[test]
fn switching_scattering_changes_the_composite_and_density_updates_the_frustum() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let frame = |app: &mut page::App| {
        page::animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let delta = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .filter(|(x, y)| x.abs_diff(**y) > 10)
            .count()
    };
    let blurred = frame(&mut app);
    app.set_enabled(false);
    let sharp = frame(&mut app);
    assert!(delta(&blurred, &sharp) > 1000);
    app.set_enabled(true);
    assert_eq!(delta(&blurred, &frame(&mut app)), 0);
    app.set_density(0.05);
    let far = app.camera.borrow().far;
    assert!(((-(0.05 * far).powi(2)).exp() - 0.001).abs() < 1e-12);
    let thin = frame(&mut app);
    assert!(delta(&blurred, &thin) > 10000);
    app.scattering.set(vec![4.]);
    assert!(delta(&thin, &frame(&mut app)) > 500);
}
