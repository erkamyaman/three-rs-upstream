#[path = "../examples/webgpu_compute_rasterizer_ibl.rs"]
#[allow(dead_code)]
mod webgpu_compute_rasterizer_ibl;

#[ignore = "Run node tools/prepare-rasterizer-ibl.mjs first"]
#[test]
fn ibl_visibility_tracks_previous_depth_and_the_indirect_hardware_queue() {
    use webgpu_compute_rasterizer_ibl::{
        animate, init, resize, set_grid, set_output, visibility, Grid, Mode, Output,
    };

    let mut app = init();
    set_grid(&mut app, Grid::Xyz);
    animate(&mut app);
    let first = app
        .renderer
        .read_storage_buffer_u32(&app.buffers.work_count)
        .unwrap()[0];
    let dispatch = app.renderer.read_indirect_buffer(&app.dispatch).unwrap();
    assert!(first > 65535 && first < 2_820_000);
    assert_eq!(dispatch, [65535, first.div_ceil(65535), 1]);
    let hardware = app
        .renderer
        .read_storage_buffer_u32(&app.buffers.hardware)
        .unwrap();
    let count = hardware[0];
    assert!((1..100_000).contains(&count));
    assert_eq!(
        app.renderer.read_indirect_buffer(&app.draw).unwrap(),
        [count * 3, 1, 0, 0]
    );
    assert!(hardware[1..=count as usize * 2]
        .as_chunks::<2>()
        .0
        .iter()
        .all(|p| p[0] < 15625 && p[1] < 643 * 64));
    let (t, i, z) = visibility(&app);
    let (t, i, z) = (t.clone(), i.clone(), z.clone());
    let triangles = app.renderer.read_storage_buffer_u32(&t).unwrap();
    let instances = app.renderer.read_storage_buffer_u32(&i).unwrap();
    assert!(triangles.iter().filter(|v| **v >> 16 != 0).count() > 100_000);
    assert!(instances.iter().all(|v| v & 0x1ffff < 15625));
    let depth = app.renderer.read_storage_buffer(&z).unwrap();
    assert!(depth.iter().all(|d| (0.0..=1.0).contains(d)));
    assert!(depth.iter().filter(|d| **d < 1.).count() > 50_000);
    // The second pass sees the first frame's depth. A constant far plane
    // would keep the same work count with this stationary camera.
    animate(&mut app);
    let next = app
        .renderer
        .read_storage_buffer_u32(&app.buffers.work_count)
        .unwrap()[0];
    assert!(next > 0 && next < first * 9 / 10, "work {first} -> {next}");
    let both = app.renderer.read_canvas_pixels().unwrap().2;
    for mode in [Mode::Software, Mode::Hardware] {
        app.mode = mode;
        animate(&mut app);
        let pixels = app.renderer.read_canvas_pixels().unwrap().2;
        assert!(
            pixels
                .iter()
                .zip(&both)
                .filter(|(a, b)| a.abs_diff(**b) > 32)
                .count()
                > 2000,
            "{mode:?} did not change the frame"
        );
    }
    app.mode = Mode::Both;
    resize(&mut app, 333., 227.);
    set_output(&mut app, Output::Meshlet);
    animate(&mut app);
    let (w, h, _) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (333, 227));
    let z = visibility(&app).2.clone();
    let depth = app.renderer.read_storage_buffer(&z).unwrap();
    // Verify every reduced level, including odd rows and columns, against
    // a CPU max reduction of the GPU-written half-resolution depth.
    let (mut start, mut w, mut h) = (0usize, 167usize, 114usize);
    while (w, h) != (1, 1) {
        let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
        let next = start + w * h;
        for y in 0..nh {
            for x in 0..nw {
                let at = |dx: usize, dy: usize| {
                    depth[start + (2 * y + dy).min(h - 1) * w + (2 * x + dx).min(w - 1)]
                };
                assert_eq!(
                    depth[next + y * nw + x],
                    at(0, 0).max(at(1, 0)).max(at(0, 1)).max(at(1, 1))
                );
            }
        }
        (start, w, h) = (next, nw, nh);
    }
    assert_eq!(start + 1, depth.len());
}
