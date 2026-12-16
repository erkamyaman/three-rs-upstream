//! Prepare the pinned glTF with node tools/prepare-sponza.mjs.
#[path = "../examples/webgpu_vxgi_sponza.rs"]
#[allow(dead_code)]
mod page;

#[test]
#[ignore = "Requires node tools/prepare-sponza.mjs"]
fn sponza_volume_excludes_sky_and_relights_without_rebuilding_geometry() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let capture = |app: &mut page::App| {
        let start = std::time::Instant::now();
        page::animate(app);
        let frame = app.renderer.read_canvas_pixels().unwrap().2;
        eprintln!(
            "Sponza VXGI frame {:?} {:?}",
            start.elapsed(),
            app.pipeline.gi.grid()
        );
        frame
    };
    let first = capture(&mut app);
    let grid = app.pipeline.gi.grid().unwrap();
    assert_eq!(grid.0, [144, 64, 96]);
    // The pinned JS dispatch binds a 21,970,160-byte triangle array, 80 bytes each.
    assert_eq!(grid.1, 274_627);
    // The atomic last writer at overlapping surfaces varies between runs.
    // Compare regional first-frame colors to JS rather than requiring byte identity.
    for (x, y, w, h, expected) in [
        (100, 108, 150, 220, [64, 51, 32]),
        (390, 25, 140, 115, [195, 187, 173]),
        (0, 240, 400, 170, [42, 34, 22]),
        (500, 100, 180, 320, [113, 102, 84]),
    ] {
        let mut sums = [0usize; 3];
        for row in y..y + h {
            for col in x..x + w {
                for (c, sum) in sums.iter_mut().enumerate() {
                    *sum += first[(row * 800 + col) * 4 + c] as usize;
                }
            }
        }
        let mean = sums.map(|x| x / (w * h));
        assert!(
            mean.into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) < 15),
            "{mean:?}"
        );
    }
    capture(&mut app);
    let mut settings = app.pipeline.gi.settings();
    settings.temporal = false;
    app.pipeline.gi.set_settings(settings);
    app.pipeline.output = page::vxgi::Output::Indirect;
    let lit = capture(&mut app);
    settings.directional_radiance = true;
    app.pipeline.gi.set_settings(settings);
    let directional = capture(&mut app);
    assert!(
        lit.iter()
            .zip(&directional)
            .filter(|(a, b)| a.abs_diff(**b) > 5)
            .count()
            > 10000
    );
    settings.directional_radiance = false;
    app.pipeline.gi.set_settings(settings);
    app.set_sun(135., 55., 0.);
    let dark = capture(&mut app);
    assert_eq!(app.pipeline.gi.grid(), Some(grid));
    assert!(
        lit.iter()
            .zip(&dark)
            .filter(|(a, b)| a.saturating_sub(**b) > 20)
            .count()
            > 10000
    );
}
