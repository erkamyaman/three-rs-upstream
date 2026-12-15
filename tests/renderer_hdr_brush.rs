#[path = "../examples/webgpu_hdr.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn brush_preserves_highlights_in_float_history_and_leaves_a_decaying_trail() {
    let mut app = page::init();
    page::resize(&mut app, 480., 300.);
    let sample = |app: &mut page::App| {
        page::animate(app);
        let (w, h, p) = app
            .renderer
            .read_target_pixels_rgba16f(app.history.target())
            .unwrap();
        assert_eq!((w, h), (480, 300));
        p[(150 * 480 + 100) * 4]
    };
    page::pointer_move(&mut app, 100., 150.);
    page::toggle_highlights(&mut app);
    let peak = sample(&mut app);
    let (_, _, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert!(pixels[(150 * 480 + 100) * 4] > 230);
    assert!(pixels[(150 * 480 + 400) * 4] < 10);
    page::toggle_highlights(&mut app);
    assert!(peak > 4. && peak <= 5., "peak {peak}");
    page::pointer_move(&mut app, 400., 150.);
    app.decay.set(vec![0.8]);
    let trail = sample(&mut app);
    assert!(
        (trail - peak * 0.8).abs() < 0.01,
        "peak {peak}, trail {trail}"
    );
    app.intensity.set(vec![0.]);
    app.decay.set(vec![0.]);
    assert_eq!(sample(&mut app), 1.);
}
