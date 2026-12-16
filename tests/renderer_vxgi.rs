//! The archived JPEG also fails for the current JS. Reproduce the 64-voxel
//! scene's dispatch geometry and first-frame color bleed, then switch to fixed
//! phases to compare bounces and light motion without temporal history.
#[path = "../examples/webgpu_vxgi.rs"]
#[allow(dead_code)]
mod page;
use three_rs::addons::vxgi::VoxelView;

fn draw(app: &mut page::App) -> Vec<u8> {
    let t = std::time::Instant::now();
    page::animate(app);
    let pixels = app.renderer.read_canvas_pixels().unwrap().2;
    eprintln!("VXGI frame {:?} {:?}", t.elapsed(), app.pipeline.gi.grid());
    pixels
}

fn changed(a: &[u8], b: &[u8], threshold: u8) -> usize {
    a.iter()
        .zip(b)
        .filter(|(x, y)| x.abs_diff(**y) > threshold)
        .count()
}

#[test]
fn cornell_volume_responds_to_bounces_light_motion_and_resize() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let first = draw(&mut app);
    // Upstream GPU captures bind two u32 arrays of 1,161,216 bytes and a
    // 151,680-byte buffer with five vec4s per subdivided triangle.
    assert_eq!(app.pipeline.gi.grid(), Some(([72, 56, 72], 1896)));
    for (x, y, w, h, expected) in [
        (100, 108, 150, 220, [162, 26, 25]),
        (390, 25, 140, 115, [188, 191, 185]),
        (500, 100, 180, 320, [58, 148, 57]),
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
                .all(|(a, b)| a.abs_diff(b) < 8),
            "{mean:?}"
        );
    }
    draw(&mut app);
    let mut settings = app.pipeline.gi.settings();
    settings.temporal = false;
    app.pipeline.gi.set_settings(settings);
    app.pipeline.output = page::vxgi::Output::Indirect;
    let bounce = draw(&mut app);
    settings.directional_radiance = true;
    app.pipeline.gi.set_settings(settings);
    let anisotropic = draw(&mut app);
    assert!(changed(&bounce, &anisotropic, 5) > 10000);
    settings.directional_radiance = false;
    app.pipeline.gi.set_settings(settings);
    assert_eq!(draw(&mut app), bounce);
    settings.bounces = 0;
    app.pipeline.gi.set_settings(settings);
    let single = draw(&mut app);
    assert!(changed(&bounce, &single, 5) > 20000);
    app.light.borrow_mut().position.x = 4.;
    let moved = draw(&mut app);
    assert!(changed(&single, &moved, 5) > 10000);
    app.light.borrow_mut().position.x = 0.;
    assert_eq!(draw(&mut app), single);
    app.light.borrow_mut().cast_shadow = false;
    let fallback = draw(&mut app);
    assert!(changed(&single, &fallback, 3) > 1000);
    app.pipeline.output = page::vxgi::Output::Occlusion;
    let ao = draw(&mut app);
    assert!(ao
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0] == p[1] && p[0] == p[2] && p[0] < 192));
    app.pipeline.output = page::vxgi::Output::Direct;
    let direct = draw(&mut app);
    assert!(changed(&ao, &direct, 10) > 100000);
    settings.debug = VoxelView::Opacity;
    app.pipeline.gi.set_settings(settings);
    page::resize(&mut app, 183., 107.);
    let opacity = draw(&mut app);
    assert_eq!(opacity.len(), 183 * 107 * 4);
    settings.debug = VoxelView::Radiance;
    app.pipeline.gi.set_settings(settings);
    assert!(changed(&opacity, &draw(&mut app), 10) > 1000);
}
