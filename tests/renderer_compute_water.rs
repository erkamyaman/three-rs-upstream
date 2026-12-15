//! The first frame precedes any dispatch. Check every cell of subsequent
//! passes, including the edges and the center of a dragged ripple.
#[path = "../examples/webgpu_compute_water.rs"]
#[allow(dead_code)]
mod page;
use page::{Pool, DUCKS};
use three_rs::{Renderer, RendererParameters};

const W: usize = page::WIDTH as usize;

fn expected(current: &[f32], previous: &[f32], speed: f32) -> Vec<f32> {
    (0..W * W)
        .map(|i| {
            let x = i % W;
            let y = i / W;
            let n = current[(y + 1).min(W - 1) * W + x];
            let s = current[y.saturating_sub(1) * W + x];
            let e = current[y * W + (x + 1).min(W - 1)];
            let w = current[y * W + x.saturating_sub(1)];
            let world = |v: usize| (v as f32 / W as f32 - 0.5) * 6.;
            let phase =
                (world(x).hypot(world(y)) * std::f32::consts::PI / 0.12).min(std::f32::consts::PI);
            ((n + s + e + w) * 0.5 - previous[i]) * 0.96 + (phase.cos() + 1.) * 0.5 * speed
        })
        .collect()
}

fn close(x: f32, y: f32) {
    assert!((x - y).abs() < 2e-6, "actual {x}, expected {y}");
}

#[test]
fn full_grid_swaps_and_ducks_use_the_newest_heights() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    let initial: Vec<_> = (0..W * W)
        .map(|i| (i % W) as f32 * 0.0004 - (i / W) as f32 * 0.0008)
        .collect();
    let mut seeds = vec![0.; DUCKS * 8];
    seeds[8] = 2.799;
    seeds[12] = 0.2;
    let mut pool = Pool::new(&initial, &seeds);
    let mut prev = initial.clone();
    let mut current = initial;
    for (n, speed) in [0.1, 0., 0.].into_iter().enumerate() {
        pool.mouse_speed.set(vec![0., speed as f64]);
        pool.advance(&mut renderer, n == 0);
        let heights = renderer.read_storage_buffer(pool.active()).unwrap();
        let last = renderer.read_storage_buffer(&pool.previous).unwrap();
        let next = expected(&current, &prev, speed);
        for i in 0..W * W {
            close(heights[i], next[i]);
            close(last[i], current[i]);
        }
        prev = current;
        current = next;
        if n == 0 {
            let ducks = renderer.read_storage_buffer(&pool.instances).unwrap();
            let center = W / 2 * (W + 1);
            close(ducks[1], (current[center] - 0.04) * 0.98);
            close(
                ducks[0],
                (current[center - 1] - current[center + 1]) * W as f32 / 6. * 0.015,
            );
            close(
                ducks[2],
                (current[center - W] - current[center + W]) * W as f32 / 6. * 0.015,
            );
            close(ducks[8], 2.8);
            assert!(ducks[12] < 0.);
            seeds = ducks;
        }
    }
    assert_eq!(
        renderer.read_storage_buffer(&pool.instances).unwrap(),
        seeds
    );
}

#[test]
fn surface_drag_temporarily_takes_the_pointer_from_orbit() {
    let mut app = page::init();
    page::animate(&mut app);
    page::pointer_move(&mut app, 400., 250.);
    page::pointer_down(&mut app);
    page::animate(&mut app);
    assert!(!app.controls.enabled);
    page::pointer_move(&mut app, 420., 245.);
    page::animate(&mut app);
    page::pointer_up(&mut app);
    assert!(app.controls.enabled);
    page::set_wireframe(&mut app, true);
    app.ducks_enabled = false;
    page::animate(&mut app);
    assert!(!app.ducks.borrow().visible);
    assert!(
        app.border
            .borrow()
            .mesh()
            .unwrap()
            .material
            .as_ref()
            .unwrap()
            .wireframe
    );
}

#[test]
fn both_wave_directions_reuse_pipelines_and_keep_the_step_cadence() {
    let mut app = page::init();
    // Count the whole frame, including compute calls before render().
    app.renderer.info_mut().auto_reset = false;
    let mut current = app.renderer.read_storage_buffer(app.pool.active()).unwrap();
    let mut previous = app
        .renderer
        .read_storage_buffer(&app.pool.previous)
        .unwrap();
    let mut ducks = app
        .renderer
        .read_storage_buffer(&app.pool.instances)
        .unwrap();
    assert!(current.iter().any(|h| h.abs() > 0.01));
    assert_eq!(previous, current);
    assert_eq!(
        app.renderer
            .read_storage_buffer(&app.pool.heights[1])
            .unwrap(),
        current
    );
    assert!(ducks
        .as_chunks::<8>()
        .0
        .iter()
        .all(|d| d[1] == 0. && d[4] == 0. && d[5] == 0.));

    for frame in 1..=10 {
        app.renderer.info_mut().reset();
        page::animate(&mut app);
        let info = app.renderer.info();
        assert!(info.render.calls > 0);
        if frame > 1 {
            assert_eq!(
                info.build.total(),
                0,
                "frame {frame} built resources {info}"
            );
        }
        let heights = app.renderer.read_storage_buffer(app.pool.active()).unwrap();
        let updated = app
            .renderer
            .read_storage_buffer(&app.pool.instances)
            .unwrap();
        if frame % 2 == 0 {
            let next = expected(&current, &previous, 0.);
            for i in 0..W * W {
                close(heights[i], next[i]);
            }
            assert_ne!(updated, ducks);
            previous = current;
            current = heights;
            ducks = updated;
        } else {
            assert_eq!(updated, ducks);
            assert_eq!(heights, current);
        }
    }
}
