#[path = "../examples/webgpu_loader_texture_ktx2.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn gallery_reflows_and_reaches_the_universal_samples() {
    let mut app = page::init();
    assert_eq!(app.samples.len(), 16);
    assert!(app.samples.iter().take(3).all(|s| s.scene.is_some()));
    assert_eq!(app.samples[0].state, "colorSpace: srgb");
    assert_eq!(app.samples[1].state, "colorSpace: srgb-linear");
    assert!(app.samples[14..].iter().all(|s| s.scene.is_some()));
    let render = |app: &mut page::App| {
        page::animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let initial = render(&mut app);
    // The sample is green inside a grey card. Check the swatches independently
    // of the font, labels and platform-specific compressed texture support.
    for x in [139, 391, 643] {
        let i = (330 * 800 + x) * 4;
        assert!(initial[i + 1] > initial[i] && initial[i + 1] > initial[i + 2]);
    }
    page::scroll_by(&mut app, i32::MAX);
    assert!(app.scroll > 500);
    assert!(render(&mut app) != initial);
    page::scroll_by(&mut app, i32::MIN);
    assert_eq!(app.scroll, 0);
    assert!(render(&mut app) == initial);
    page::resize(&mut app, 300., 360.);
    for _ in 0..24 {
        page::scroll_by(&mut app, 250);
        assert_eq!(render(&mut app).len(), 300 * 360 * 4);
    }
}
