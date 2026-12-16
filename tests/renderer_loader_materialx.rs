#[path = "../examples/webgpu_loader_materialx.rs"]
#[allow(dead_code)]
mod webgpu_loader_materialx;
#[ignore = "Run python3 tools/prepare-materialx.py first"]
#[test]
fn materialx_preserves_shader_ball_channels_and_both_visibility_switches() {
    use webgpu_loader_materialx::{animate, init, resize, set_visibility};
    // Compare visibility at the same instant, including animated graph inputs.
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    assert_eq!(app.models.len(), 37);
    for model in &app.models {
        for name in ["Calibration_Mesh", "Preview_Mesh"] {
            let node = model.get_object_by_name(name).expect("ShaderBall.glb mesh");
            let node = node.borrow();
            let geometry = node.geometry().unwrap();
            assert_eq!(
                geometry.get_attribute("tangent").unwrap().count(),
                geometry.position().unwrap().count()
            );
        }
    }
    let inspect = |name: &str| {
        let model = app.models.iter().find(|m| m.borrow().name == name).unwrap();
        let mesh = model.get_object_by_name("Preview_Mesh").unwrap();
        let node = mesh.borrow();
        node.mesh().unwrap().material.clone().unwrap()
    };
    assert!(inspect("standard_surface_brick_procedural.mtlx")
        .normal_node
        .is_some());
    assert!(inspect("standard_surface_texture_opacity_test.mtlx")
        .opacity_node
        .is_some());
    assert_eq!(
        inspect("standard_surface_thin_film_ior_clamp_test.mtlx").iridescence_ior,
        2.333
    );
    assert_eq!(
        inspect("open_pbr_surface_pearl.mtlx").iridescence_thickness_range,
        [420.; 2]
    );
    assert_eq!(inspect("gltf_pbr_glass_dispersion.mtlx").dispersion, 0.35);
    assert!(inspect("displacement.mtlx").position_node.is_some());
    resize(&mut app, 400., 250.);
    let mut render = |calibration, preview| {
        set_visibility(&mut app, calibration, preview);
        animate(&mut app);
        let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
        assert_eq!((w, h), (400, 250));
        pixels
    };
    let both = render(true, true);
    for pixels in [render(false, true), render(true, false)] {
        assert!(
            pixels
                .iter()
                .zip(&both)
                .filter(|(a, b)| a.abs_diff(**b) > 20)
                .count()
                > 500
        );
    }
    let restored = render(true, true);
    assert!(restored.iter().zip(&both).all(|(a, b)| a.abs_diff(*b) <= 2));
}
