//! The frozen JPEG is much brighter than the first JS frame with only ten
//! probes baked. Check the actual first row and that the bake can restart.
#[allow(dead_code)]
#[path = "../examples/webgpu_generator_city.rs"]
mod page;

#[test]
fn city_captures_hidden_proxy_then_restores_sun_and_facades() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let capture = |app: &mut page::App| {
        let start = std::time::Instant::now();
        page::animate(app);
        let frame = app.renderer.read_canvas_pixels().unwrap().2;
        eprintln!("city frame {:?}", start.elapsed());
        assert!(app.city.borrow().visible);
        assert!(!app.proxy.borrow().visible);
        frame
    };
    let first = capture(&mut app);
    assert_eq!((app.next_probe, app.bounce), (10, 0));
    // Mean RGB in the sunlit right tower and the dark street block, from
    // the pinned JS at 800x500 DPR 1, before the second animation callback.
    for (x, y, w, h, expected) in [
        (510, 0, 250, 460, [110, 74, 50]),
        (100, 130, 220, 330, [27, 17, 10]),
    ] {
        let mut total = [0usize; 3];
        for row in y..y + h {
            for col in x..x + w {
                for (c, sum) in total.iter_mut().enumerate() {
                    *sum += usize::from(first[4 * (row * 800 + col) + c]);
                }
            }
        }
        let average = total.map(|sum| sum / (w * h));
        assert!(
            average
                .iter()
                .zip(expected)
                .all(|(&actual, target)| actual.abs_diff(target) < 12),
            "{average:?}"
        );
    }
    // Jump to the last direct row to exercise the boundary without 56 frames.
    app.next_probe = 550;
    capture(&mut app);
    assert_eq!((app.next_probe, app.bounce), (0, 1));
    app.show_probes(true);
    capture(&mut app);
    assert_eq!((app.next_probe, app.bounce), (10, 1));
    app.show_probes(false);
    app.update_sun(12.);
    assert_eq!((app.next_probe, app.bounce), (0, 0));
    let midday = capture(&mut app);
    assert!(
        first
            .iter()
            .zip(midday)
            .filter(|(a, b)| a.abs_diff(*b) > 20)
            .count()
            > 10000
    );
}
