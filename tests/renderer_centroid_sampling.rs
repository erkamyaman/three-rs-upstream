//! Sample locations and the provoking vertex for flat/either can vary by GPU.
//! Check the shader choice and each panel's own resolve, without requiring a
//! particular number of pixels to change at the edges.

use three_rs::materials::{setup, SetupContext};
use three_rs::nodes::NodeBuilder;
use three_rs::testing::{pin_time, DeterministicRandom};
use three_rs::Color;

#[path = "../examples/webgpu_centroid_sampling.rs"]
#[allow(dead_code)]
mod example;

use example::{App, Sampling};

fn check_shader(app: &App, sampling: Sampling) {
    let face = app.faces[0].borrow();
    let flow = setup(face.material().unwrap(), &SetupContext::default(), None);
    let program = NodeBuilder::new().build(&flow);
    for stage in [program.vertex_wgsl, program.fragment_wgsl] {
        let wgsl: String = stage.split_whitespace().collect();
        let mode = match sampling {
            Sampling::Normal => {
                assert!(!wgsl.contains("@interpolate("));
                continue;
            }
            Sampling::Centroid => "perspective,centroid",
            Sampling::Sample => "perspective,sample",
            Sampling::FlatFirst => "flat,first",
            Sampling::FlatEither => "flat,either",
        };
        assert!(
            wgsl.contains(&format!("@interpolate({mode})testUV:")),
            "{stage}"
        );
    }
}

fn check_panels(app: &mut App, sampling: Sampling, width: u32, height: u32) {
    example::animate(app);
    assert_eq!(app.sampling, sampling);
    assert_eq!(app.faces.len(), 100);
    check_shader(app, sampling);
    let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (width, height));
    assert_ne!(app.targets[0].texture().id(), app.targets[1].texture().id());
    let half = w / 2;
    assert_eq!(app.camera.aspect, f64::from(half) / f64::from(h));
    for (side, target) in app.targets.iter().enumerate() {
        assert_eq!(target.size(), (half, h));
        assert_eq!(target.samples().max(1), [1, 4][side]);
        // The page has a 24px header and a 1px border between the canvases.
        let rgb = |x: u32, y: u32| {
            let x = side as u32 * (half + 1) + x;
            let i = (4 * ((24 + y) * w + x)) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        // Check the composite against its source, including resolved edges.
        let (_, _, linear) = app.renderer.read_target_pixels_rgba16f(target).unwrap();
        for y in (h / 4..3 * h / 4).step_by(5) {
            for x in (half / 4..3 * half / 4).step_by(5) {
                let i = (4 * (y * half + x)) as usize;
                let [r, g, b] = [linear[i], linear[i + 1], linear[i + 2]].map(f64::from);
                // Three's output transform applies sRGB between undoing and
                // restoring premultiplication on partially covered pixels.
                let alpha = f64::from(linear[i + 3]);
                assert!((0.0..=1.0).contains(&alpha));
                let mut color = if alpha == 0. {
                    Color::new(0., 0., 0.)
                } else {
                    Color::new(r / alpha, g / alpha, b / alpha)
                };
                color.convert_linear_to_srgb();
                for (got, want) in rgb(x, y).into_iter().zip([color.r, color.g, color.b]) {
                    let want = want * alpha * 255.;
                    assert!(
                        want.is_finite() && (f64::from(got) - want).abs() < 3.,
                        "{sampling:?} panel {side} at ({x},{y}): {got} vs {want}"
                    );
                }
            }
        }

        // Project one point inside each triangle of every face. The camera
        // looks down -Z at distance 50 with a vertical field of view of 60°.
        let scale = f64::from(h) * 3_f64.sqrt() / 100.;
        let palette = [[255u8, 0, 0], [0, 128, 0], [0, 0, 255], [255, 255, 0]];
        let mut random = DeterministicRandom::new();
        let mut flat_tiles = [None; 2];
        for x in -5..5 {
            for y in -5..5 {
                let tile = (random.next() * 4.) as usize;
                for offset in [-0.4, 0.4] {
                    let col = f64::from(half) / 2. + (f64::from(2 * x) + offset) * scale;
                    let row = f64::from(h) / 2. - (f64::from(2 * y) - offset) * scale;
                    let got = rgb(col as u32, row as u32);
                    let found = palette
                        .iter()
                        .position(|expected| {
                            got.into_iter()
                                .zip(expected)
                                .all(|(a, &b)| a.abs_diff(b) <= 2)
                        })
                        .unwrap_or_else(|| {
                            panic!("{sampling:?} panel {side} face ({x},{y}): {got:?}")
                        });
                    let expected = match sampling {
                        // Every first vertex is either the same wrapped texture
                        // corner (triangle 0) or the atlas center (triangle 1).
                        Sampling::FlatFirst => {
                            *flat_tiles[usize::from(offset > 0.)].get_or_insert(found)
                        }
                        Sampling::FlatEither => continue,
                        _ => tile,
                    };
                    assert_eq!(found, expected, "{sampling:?} panel {side} face ({x},{y})");
                }
            }
        }
    }
}

#[test]
fn both_panels_follow_sampling_and_resize() {
    pin_time(Some(0.));
    let mut app = example::init();
    check_panels(&mut app, Sampling::Normal, 800, 500);
    for mode in [
        Sampling::Centroid,
        Sampling::Sample,
        Sampling::FlatFirst,
        Sampling::FlatEither,
    ] {
        example::set_sampling(&mut app, mode);
        check_panels(&mut app, mode, 800, 500);
    }
    example::resize(&mut app, 640., 360.);
    check_panels(&mut app, Sampling::FlatEither, 640, 360);
    example::set_sampling(&mut app, Sampling::Normal);
    check_panels(&mut app, Sampling::Normal, 640, 360);
}
