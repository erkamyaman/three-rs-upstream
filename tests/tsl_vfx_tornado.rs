//! Verify motion independently of the time-zero e2e reference.

#[path = "../examples/webgpu_tsl_vfx_tornado.rs"]
#[allow(dead_code)]
mod tornado;

fn frame(app: &mut tornado::App, ms: f64) -> Vec<u8> {
    three_rs::testing::pin_time(Some(ms));
    tornado::animate(app);
    let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (800, 500));
    pixels
}

fn changes(before: &[u8], after: &[u8]) -> usize {
    let (before, _) = before.as_chunks::<4>();
    let (after, _) = after.as_chunks::<4>();
    before
        .iter()
        .zip(after)
        .filter(|(a, b)| a[..3] != b[..3])
        .count()
}

#[test]
fn tornado_time_scale_moves_and_freezes_both_noise_and_geometry() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = tornado::init();
    let start = frame(&mut app, 0.);
    let moving = frame(&mut app, 750.);
    let next = frame(&mut app, 1500.);
    let first_delta = changes(&start, &moving);
    let second_delta = changes(&moving, &next);
    println!("changed pixels in successive frames: {first_delta}, {second_delta}");
    assert!(first_delta > 1000 && second_delta > 1000);

    // TSL multiplies elapsed time by this uniform. Setting it to zero must
    // reproduce the exact initial frame even as the wall clock advances.
    app.time_scale.set(vec![0.]);
    let frozen = frame(&mut app, 2250.);
    assert_eq!(changes(&start, &frozen), 0);
    assert_eq!(changes(&frozen, &frame(&mut app, 3000.)), 0);

    // Changing the profile while frozen still moves the shell vertices.
    app.parabol_amplitude.set(vec![0.4]);
    assert!(changes(&frozen, &frame(&mut app, 3750.)) > 1000);
    three_rs::testing::pin_time(None);
}
