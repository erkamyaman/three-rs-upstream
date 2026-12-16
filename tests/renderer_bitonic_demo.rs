//! A first-frame comparison cannot tell whether either sort ever finishes.

use three_rs::testing::pin_time;
use three_rs::Color;

#[path = "../examples/webgpu_compute_sort_bitonic.rs"]
#[allow(dead_code)]
mod example;

use example::{App, SIZE};

fn read(app: &mut App, side: usize) -> Vec<u32> {
    app.renderer
        .read_storage_buffer_u32(&app.canvases[side].elements)
        .unwrap()
}

fn check_pixels(app: &mut App, side: usize, values: &[u32], sorted: bool) {
    let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (800, 500));
    // The 128x128 grid fills a 250px square in each viewport. UV starts at
    // the bottom left. After step one, the *next* swap spans 256 or 4 slots.
    let center = |cell: usize| (2 * cell + 1) * 250 / 256;
    let span = [256, 4][side];
    for row in [0, 1, 126, 127] {
        for col in [0, 2, 64, 126] {
            let i = row * 128 + col;
            let x = side * 400 + 75 + center(col);
            let y = 374 - center(row);
            let start = 4 * (800 * y + x);
            let v = 1. - f64::from(values[i]) / SIZE as f64;
            let level = (255. * Color::new(v, v, v).convert_linear_to_srgb().r).round() as u8;
            let mut rgb = [level; 3];
            if !sorted {
                rgb = [0; 3];
                rgb[(i % span) / (span / 2)] = level;
            }
            for (got, want) in pixels[start..start + 3].iter().zip(rgb) {
                assert!(got.abs_diff(want) <= 2, "({x},{y}): {got} vs {want}");
            }
        }
    }
}

#[test]
fn local_and_global_sorts_finish_hold_and_restore_their_own_permutation() {
    pin_time(Some(0.));
    let mut app = example::init();
    assert_eq!(SIZE, 16_384);
    let initial = [read(&mut app, 0), read(&mut app, 1)];
    // FNV-style fold over the u32 keys from Three's deterministic shuffles.
    // The final draw of the first shuffle matters for the second seed.
    let fingerprint = |keys: &[u32]| {
        keys.iter().fold(0xcbf29ce484222325u64, |h, &key| {
            (h ^ u64::from(key)).wrapping_mul(0x100000001b3)
        })
    };
    assert_eq!(fingerprint(&initial[0]), 0x656175c9e2eb7e1b);
    assert_eq!(fingerprint(&initial[1]), 0x69ac46bfa2dd2a75);
    let sorted: Vec<_> = (0..SIZE as u32).collect();
    let mut first = initial.clone();
    for (side, span) in [128, 2].into_iter().enumerate() {
        let values = &mut first[side];
        let mut permutation = values.clone();
        permutation.sort_unstable();
        assert!(permutation == sorted);
        for chunk in values.chunks_mut(span) {
            chunk.sort_unstable();
        }
        assert!(*values != initial[side] && *values != sorted);
    }
    let mut times: Vec<u32> = (0..=11_500).step_by(100).collect();
    times.extend([99, 4499, 11_399]); // Just before step two and each reset.
    times.sort_unstable();
    for ms in times {
        pin_time(Some(f64::from(ms)));
        example::animate(&mut app);
        for (side, steps) in [36, 105].into_iter().enumerate() {
            let phase = (ms / 100 + 1) % (steps + 10);
            assert_eq!(
                app.canvases[side].step,
                phase.min(steps),
                "{side} at {ms} ms"
            );
            let expected = match phase {
                0 => &initial[side],
                1 => &first[side],
                n if n >= steps => &sorted,
                _ => continue,
            };
            assert!(
                read(&mut app, side) == *expected,
                "canvas {side} at {ms} ms"
            );
            if phase == 1 || phase == steps {
                check_pixels(&mut app, side, expected, phase == steps);
            }
        }
    }
}
