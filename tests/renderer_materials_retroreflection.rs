//! Under a camera-mounted flash, retroreflection should brighten the bands
//! most strongly along the return direction. It must be live and clamped.
#[path = "../examples/webgpu_materials_retroreflection.rs"]
#[allow(dead_code)]
mod page;

fn frame(app: &mut page::App, amount: f64) -> Vec<u8> {
    app.amount.set(vec![amount]);
    page::animate(app);
    app.renderer.read_canvas_pixels().unwrap().2
}

#[test]
fn bands_respond_to_flash_direction_and_live_strength() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let full = frame(&mut app, 1.);
    let off = frame(&mut app, 0.);
    let half = frame(&mut app, 0.5);
    // Green at the center of the upper band on each of the five cones.
    for (x, y) in [(236, 233), (335, 278), (358, 205), (512, 214), (558, 256)] {
        let at = (y * 800 + x) * 4 + 1;
        assert!(
            full[at] > half[at] && half[at] > off[at],
            "({x},{y}) {} {} {}",
            full[at],
            half[at],
            off[at]
        );
    }
    assert!(frame(&mut app, 2.) == full);
    assert!(frame(&mut app, -1.) == off);
    app.front_light
        .borrow_mut()
        .light_mut()
        .unwrap()
        .light
        .intensity = 0.;
    let no_flash = frame(&mut app, 1.);
    assert_eq!(
        app.reflected_flash_light
            .borrow()
            .light()
            .unwrap()
            .light
            .intensity,
        0.
    );
    assert!(no_flash == frame(&mut app, 0.));
    assert!(no_flash != off);
    page::resize(&mut app, 400., 250.);
    assert_eq!(frame(&mut app, 1.).len(), 400 * 250 * 4);
    three_rs::testing::pin_time(None);
}
