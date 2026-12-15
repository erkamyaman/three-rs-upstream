//! Inspect all four depth maps independently of the final shaded image.
use three_rs::addons::csm::{breaks, SplitMode};
use three_rs::nodes::tsl::{depth_texture_load, float, uv, vec4_join};
use three_rs::{MeshBasicNodeMaterial, QuadMesh, RenderTarget};

#[path = "../examples/webgpu_shadowmap_csm.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn split_modes_match_three() {
    // CSMShadowNode._getBreaks with near=0.1, far=5000 and maxFar=1000.
    for (mode, expected) in [
        (SplitMode::Uniform, [0.250075, 0.50005, 0.750025, 1.]),
        (SplitMode::Logarithmic, [0.001, 0.01, 0.1, 1.]),
        (SplitMode::Practical, [0.1255375, 0.255025, 0.4250125, 1.]),
    ] {
        let splits = breaks(mode, 0.1, 1000., 4);
        assert_eq!(splits.len(), expected.len());
        for (actual, value) in splits.into_iter().zip(expected) {
            assert!((actual - value).abs() < 1e-12);
        }
    }
}

#[test]
fn every_cascade_captures_a_different_depth_map_and_the_floor_receives_shadows() {
    let mut app = page::init();
    page::animate(&mut app);
    assert!(app.renderer.render_target().is_none());
    assert!(app.scene.override_material.is_none());
    assert!(app.scene.background.is_some());
    assert!(app.renderer.shadow_map_enabled);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    let preview = RenderTarget::new(512, 512);
    let mut maps = Vec::new();
    for (i, target) in app.csm.targets().enumerate() {
        assert_eq!(target.size(), (2048, 2048));
        let depth = target.depth_texture().unwrap();
        // textureLoad avoids comparison filtering and reading the unused color attachment.
        let value = depth_texture_load(&depth, uv().mul(2048.));
        let mut material = MeshBasicNodeMaterial::new();
        material.fragment_node = Some(vec4_join(vec![value, float(0.), float(0.), float(1.)]));
        app.renderer.set_render_target(Some(preview.clone()));
        app.renderer.render_quad(&QuadMesh::new(material));
        app.renderer.set_render_target(None);
        let (_, _, pixels) = app.renderer.read_target_pixels(&preview).unwrap();
        let map: Vec<_> = pixels.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        assert!(
            map.iter().filter(|&&v| v > 0 && v < 255).count() > 20,
            "empty cascade {i}"
        );
        assert!(map.contains(&255), "no clear depth in cascade {i}");
        assert!(!maps.contains(&map), "duplicate cascade {i}");
        maps.push(map);
    }
    assert_eq!(maps.len(), 4);
    app.light.borrow_mut().cast_shadow = false;
    page::animate(&mut app);
    let (_, _, unshadowed) = app.renderer.read_canvas_pixels().unwrap();
    let lighter = lit
        .as_chunks::<4>()
        .0
        .iter()
        .zip(unshadowed.as_chunks::<4>().0.iter())
        .filter(|(a, b)| b[0].saturating_sub(a[0]) > 5)
        .count();
    assert!(lighter > 100, "shadows missing from the camera pass");
    app.light.borrow_mut().cast_shadow = true;
    app.orthographic = true;
    app.csm.mode = SplitMode::Uniform;
    page::resize(&mut app, 431., 263.);
    page::animate(&mut app);
    let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (431, 263));
    assert!(pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0].abs_diff(p[1]) > 70));
}
