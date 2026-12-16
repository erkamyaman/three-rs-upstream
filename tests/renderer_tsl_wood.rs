//! Check that changing the custom board leaves all forty preset boards alone.
#[path = "../examples/webgpu_tsl_wood.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn custom_grain_and_finish_are_independent_of_presets() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let frame = |app: &mut page::App| {
        page::animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let teak = page::PRESETS[0].1;
    let initial = frame(&mut app);
    let mut custom = teak;
    custom.grain = [0x12a800, 0x12ff00];
    page::set_custom(&mut app, custom, 1., 0.2);
    let changed = frame(&mut app);
    let delta = |a: &[u8], b: &[u8]| {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 8))
            .count()
    };
    let count = delta(&initial, &changed);
    assert!(
        (1000..6000).contains(&count),
        "colour change touched {count} pixels"
    );
    page::set_custom(&mut app, custom, 0., 0.);
    let raw = frame(&mut app);
    assert!(delta(&raw, &changed) > 100);
    page::set_custom(&mut app, teak, 1., 0.2);
    let restored = frame(&mut app);
    assert_eq!(delta(&initial, &restored), 0);
}
