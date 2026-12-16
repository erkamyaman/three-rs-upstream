//! Exercise both light-map targets, the averaging window and live emitters.
#[path = "../examples/webgpu_shadowmap_progressive.rs"]
#[allow(dead_code)]
mod page;
use three_rs::{RenderTarget, Renderer};

fn energy(renderer: &mut Renderer, target: &RenderTarget) -> f64 {
    let (w, h, values) = renderer.read_target_pixels_rgba16f(target).unwrap();
    assert_eq!((w, h), (1024, 1024));
    values
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| f64::from(p[0]))
        .sum()
}

#[test]
fn alternates_maps_and_blends_the_lit_surfaces() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let visible = app.light_map.light_map().clone();
    let debug = app.light_map.debug_map().clone();
    let advance = |app: &mut page::App| {
        // Hold the four lights fixed so each bake contributes the same
        // radiance. The page jitters them again after each update.
        for light in &app.lights {
            light.borrow_mut().position.set(200., 200., 200.);
        }
        page::animate(app);
    };
    app.blur_edges = false;
    app.blend_window = 4.;
    // Commit the initial camera pose and light target, which belongs to
    // the visible scene and normally updates after the first bake.
    app.controls.update(&mut app.camera, None);
    app.scene.update_matrix_world();
    let previous = RenderTarget::new(2, 2);
    app.renderer.set_render_target(Some(previous.clone()));
    app.light_map.update(
        &mut app.renderer,
        &mut app.camera,
        app.blend_window,
        app.blur_edges,
    );
    assert_eq!(
        previous.texture().id(),
        app.renderer.render_target().unwrap().texture().id()
    );
    app.renderer.set_render_target(None);
    let first = energy(&mut app.renderer, &visible);
    assert!(first > 1000., "first bake {first}");
    assert_eq!(energy(&mut app.renderer, &debug), 0.);
    advance(&mut app);
    assert_eq!(first, energy(&mut app.renderer, &visible));
    let second = energy(&mut app.renderer, &debug);
    assert!((second / first - 1.75).abs() < 0.003, "{first} {second}");
    advance(&mut app);
    let third = energy(&mut app.renderer, &visible);
    assert!((third / first - 2.3125).abs() < 0.003, "{first} {third}");

    app.enabled = false;
    advance(&mut app);
    assert_eq!(energy(&mut app.renderer, &debug), second);
    assert_eq!(energy(&mut app.renderer, &visible), third);
    app.enabled = true;
    app.blend_window = 1.;
    for light in &app.lights {
        light.borrow_mut().light_mut().unwrap().light.intensity = 0.;
    }
    advance(&mut app);
    assert_eq!(energy(&mut app.renderer, &debug), 0.);
    advance(&mut app);
    assert_eq!(energy(&mut app.renderer, &visible), 0.);
    three_rs::testing::pin_time(None);
}
