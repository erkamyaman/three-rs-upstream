//! The frozen upstream JPEG differs on Metal. Exercise all 21 live samples
//! independently so a black sample or a shared static fallback cannot pass.
#[path = "../examples/webgpu_materialx_noise.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn all_noise_samples_animate_including_the_hex_checkerboard() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    assert_eq!(app.spheres.len(), 21);
    page::animate(&mut app);
    let (width, height, initial) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    three_rs::testing::pin_time(Some(6000.));
    page::animate(&mut app);
    let changed = app.renderer.read_canvas_pixels().unwrap().2;
    let pixels_per_unit = 250. / (190. * 13.5_f64.to_radians().tan());
    for (i, sphere) in app.spheres.iter().enumerate() {
        let object = sphere.borrow();
        let x = (400. + pixels_per_unit * object.position.x).round() as usize;
        let y = (250. - pixels_per_unit * object.position.y).round() as usize;
        let mut delta = 0;
        for row in y - 14..y + 14 {
            for col in x - 14..x + 14 {
                let idx = (row * 800 + col) * 4;
                if (idx..idx + 3).any(|k| initial[k].abs_diff(changed[k]) > 32) {
                    delta += 1;
                }
            }
        }
        assert!(delta > 100, "sample {i}: just {delta} changed pixels");
    }
}
