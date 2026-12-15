//! The original ASCII FBX is unskinned. Its UVs drive a second diffuse lobe
//! whose thickness controls can be varied without rebuilding the material.
#[path = "../examples/webgpu_materials_sss.rs"]
#[allow(dead_code)]
mod page;

use three_rs::loaders::FbxLoader;

fn frame(app: &mut page::App) -> Vec<u8> {
    page::animate(app);
    app.renderer.read_canvas_pixels().unwrap().2
}

#[test]
fn thickness_changes_red_and_green_scattering_under_live_lights() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    {
        let model = app.model.borrow();
        assert_eq!(model.name, "Stanford_Bunny");
        assert!(model.payload.skinned_mesh().is_none());
        let geometry = &model.mesh().unwrap().geometry;
        for key in ["position", "normal", "uv"] {
            assert_eq!(geometry.get_attribute(key).unwrap().count(), 91014);
        }
        assert!(geometry.get_attribute("skinWeight").is_none());
    }
    let reference = frame(&mut app);
    for (uniform, initial, changed) in [
        (app.attenuation.clone(), 0.8, 0.),
        (app.distortion.clone(), 0.1, 0.8),
        (app.ambient.clone(), 0.4, 1.),
        (app.power.clone(), 2., 8.),
        (app.scale.clone(), 16., 0.),
    ] {
        uniform.set(vec![changed]);
        let updated = frame(&mut app);
        let mut changed_pixels = 0;
        for (a, b) in reference
            .as_chunks::<4>()
            .0
            .iter()
            .zip(updated.as_chunks::<4>().0)
        {
            // The thickness tint has no blue contribution.
            assert_eq!(a[2..], b[2..]);
            if a[..2] != b[..2] {
                changed_pixels += 1;
            }
        }
        assert!(
            changed_pixels > 100,
            "{initial} to {changed}: {changed_pixels} changed pixels"
        );
        uniform.set(vec![initial]);
    }
    assert_eq!(reference, frame(&mut app));
    three_rs::testing::pin_time(Some(5000.));
    assert!(reference != frame(&mut app));
    three_rs::testing::pin_time(None);
}

#[test]
fn ascii_fbx_rejects_inconsistent_arrays_and_partial_connections() {
    let file = std::fs::read_to_string(
        three_rs::testing::three_js_dir().join("examples/models/fbx/stanford-bunny.fbx"),
    )
    .unwrap();
    let loader = FbxLoader::new();
    for (original, broken) in [
        ("Vertices: *45774", "Vertices: *45775"),
        ("Vertices: *45774", "Vertices: *45773"),
        ("-230.728103637695", "NaN"),
        ("1938977120,2709857248", "1938977120,42"),
    ] {
        assert!(file.contains(original));
        assert!(loader
            .parse(file.replacen(original, broken, 1).as_bytes())
            .is_err());
    }
}
