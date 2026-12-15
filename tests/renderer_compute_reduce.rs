//! Results and per-workgroup partials matter here: the right-hand plane
//! clamps all sums >= SIZE / 2 to the same color.
#[path = "../examples/webgpu_compute_reduce.rs"]
#[allow(dead_code)]
mod page;

use page::{Algorithm, Display, SIZE};
use three_rs::renderer::SUBGROUP_FEATURES;
use three_rs::testing::{pin_time, DeterministicRandom};

#[test]
fn reductions_respect_non_uniform_lanes_and_show_bad_results_in_red() {
    let mut rng = DeterministicRandom::new();
    // Each trial puts SIZE individual ones into random slots. The sum is
    // deliberately known while the subgroup and workgroup sums are not.
    let mut data = vec![0u32; SIZE as usize];
    for _ in 0..SIZE {
        data[(rng.next() * SIZE as f64) as usize] += 1;
    }
    pin_time(Some(0.));
    let mut app = page::with_input(&data);
    let subgroups = app.renderer.features().contains(SUBGROUP_FEATURES);
    app.canvases[0].set_display(Display::First);
    let mut now = 0.;
    for algo in [
        Algorithm::Halve,
        Algorithm::Accumulate,
        Algorithm::Workgroup,
        Algorithm::Subgroup,
        Algorithm::Optimized,
        Algorithm::IncorrectBaseline,
    ] {
        if !subgroups && matches!(algo, Algorithm::Subgroup | Algorithm::Optimized) {
            continue;
        }
        let left = &mut app.canvases[0];
        left.set_algorithm(&mut app.renderer, algo);
        page::animate(&mut app);
        let output = app
            .renderer
            .read_storage_buffer_u32(&app.canvases[0].elements)
            .unwrap();
        let wrong = algo == Algorithm::IncorrectBaseline;
        assert_eq!(output[0], if wrong { 99999 } else { SIZE }, "{algo:?}");
        if matches!(algo, Algorithm::Subgroup | Algorithm::Optimized) {
            let partials = app
                .renderer
                .read_storage_buffer_u32(&app.canvases[0].groups)
                .unwrap();
            let width = if algo == Algorithm::Subgroup {
                2048
            } else {
                4096
            };
            let mut expected = data
                .chunks_exact(width)
                .map(|row| row.iter().sum::<u32>())
                .collect::<Vec<_>>();
            expected.resize(128, 0);
            assert_eq!(partials, expected, "{algo:?}");
        }
        now += 1001.;
        pin_time(Some(now));
        page::animate(&mut app);
        let (w, _, rgba) = app.renderer.read_canvas_pixels().unwrap();
        let p = 4 * (w as usize * 160 + 200);
        if wrong {
            assert!(rgba[p] > 170 && rgba[p + 1] == 0, "wrong sum must show red");
        } else {
            assert!(
                rgba[p] == 0 && rgba[p + 1] > 170,
                "{algo:?} must show green"
            );
        }
        now += 1001.;
        pin_time(Some(now));
        page::animate(&mut app);
        assert_eq!(
            app.renderer
                .read_storage_buffer_u32(&app.canvases[0].elements)
                .unwrap(),
            data
        );
        assert_eq!(
            app.renderer
                .read_storage_buffer_u32(&app.canvases[0].groups)
                .unwrap(),
            vec![0; 128]
        );
    }
    // Hover reveals four subgroup sums. Leaving must restore the original row.
    let panel = |app: &mut page::App| {
        let (w, _, pixels) = app.renderer.read_canvas_pixels().unwrap();
        pixels[(w * 430 * 4) as usize..].to_vec()
    };
    let idle = panel(&mut app);
    page::pointer_move(&mut app, 412., 380.);
    pin_time(Some(now + 1001.));
    page::animate(&mut app);
    assert!(idle != panel(&mut app));
    page::pointer_move(&mut app, 412., 100.);
    page::animate(&mut app);
    assert!(idle == panel(&mut app));
    pin_time(None);
}
