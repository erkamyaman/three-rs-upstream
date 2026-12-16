//! Prepared with node tools/prepare-sponza.mjs. The archived JPEG shows a
//! later bounce. Compare the actual first JS frame and exercise a reset.
#[path = "../examples/webgpu_lightprobes_sponza.rs"]
#[allow(dead_code)]
mod page;

#[test]
#[ignore = "Requires node tools/prepare-sponza.mjs"]
fn sponza_first_probe_batch_and_shadow_toggle() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let capture = |app: &mut page::App| {
        let start = std::time::Instant::now();
        page::animate(app);
        let frame = app.renderer.read_canvas_pixels().unwrap().2;
        eprintln!("Sponza frame {:?}", start.elapsed());
        assert!(app.sun.borrow().visible);
        assert!(!app.helper.borrow().visible);
        frame
    };
    let first = capture(&mut app);
    assert_eq!((app.next_probe, app.pass), (4, 0));
    for (x, y, w, h, expected) in [
        (390, 25, 140, 115, [60, 65, 67]),
        (0, 240, 400, 170, [32, 31, 29]),
        (500, 100, 180, 320, [0, 0, 0]),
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
                .into_iter()
                .zip(expected)
                .all(|(actual, target)| actual.abs_diff(target) < 6),
            "{average:?}"
        );
    }
    capture(&mut app);
    assert_eq!((app.next_probe, app.pass), (8, 0));
    app.set_shadows(false);
    assert_eq!((app.next_probe, app.pass), (0, 0));
    let lit = capture(&mut app);
    assert!(
        first
            .iter()
            .zip(lit)
            .filter(|(a, b)| **a < b.saturating_sub(20))
            .count()
            > 10000
    );
    assert_eq!((app.next_probe, app.pass), (4, 0));
}
