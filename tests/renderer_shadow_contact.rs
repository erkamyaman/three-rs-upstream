//! Exercise the offscreen alpha before testing its effect on the floor.
#[path = "../examples/webgpu_shadow_contact.rs"]
#[allow(dead_code)]
mod page;

fn box_mask(app: &mut page::App) -> u8 {
    // The unrotated box spans y = -0.1 to 0.3. Its lower face is 0.2 above
    // the shadow camera. At x = 0.5, z = 0 this is texel (358, 256).
    app.renderer
        .read_render_target_pixels(&app.render_target, 358, 256, 1, 1, 0)
        .unwrap()[3]
}

#[test]
fn height_mask_blur_and_receiver_have_separate_controls() {
    let mut app = page::init();
    let color = app.renderer.clear_color();
    app.renderer.set_clear_color(color, 0.375);
    page::render(&mut app);
    assert!(app.renderer.render_target().is_none());
    assert_eq!(app.renderer.clear_alpha(), 0.375);
    assert!(app.renderer.auto_clear);
    assert!(app.scene.override_material.is_none());
    assert!(app.scene.background.is_some());
    assert_eq!(app.blur.texture().size(), (512, 512));
    // 255 * (1 - 0.2 / 0.3) = 85. A clamped opaque override gives 255.
    assert!(box_mask(&mut app).abs_diff(85) <= 1);
    let (_, _, soft) = app.renderer.read_canvas_pixels().unwrap();
    app.shadow_opacity.set(vec![0.]);
    page::render(&mut app);
    let (_, _, off) = app.renderer.read_canvas_pixels().unwrap();
    assert!(box_mask(&mut app).abs_diff(85) <= 1);
    // Compare the same pose. White floor pixels should lighten, but opaque
    // pixels well inside the meshes must not change with the receiver.
    let mut lit = 0;
    let mut opaque = 0;
    for (a, b) in soft
        .as_chunks::<4>()
        .0
        .iter()
        .zip(off.as_chunks::<4>().0.iter())
    {
        if b[..3] == [255; 3] && a[0] < 245 {
            lit += 1;
        }
        if b[0].abs_diff(b[2]) > 100 && a == b {
            opaque += 1;
        }
    }
    assert!(lit > 100, "no contact shadow disappeared");
    assert!(opaque > 100, "meshes missing or changed");
    app.shadow_opacity.set(vec![1.]);
    app.shadow_blur.set(vec![0.]);
    page::render(&mut app);
    let (_, _, sharp) = app.renderer.read_canvas_pixels().unwrap();
    assert!(soft != sharp, "blur had no effect on the receiver");
    app.shadow_darkness.set(vec![0.5]);
    page::render(&mut app);
    assert!(box_mask(&mut app).abs_diff(43) <= 1);
    page::resize(&mut app, 431., 263.);
    app.camera_helper.node.borrow_mut().visible = true;
    page::animate(&mut app);
    assert!(app.camera_helper.node.borrow().visible);
    assert_eq!(app.render_target.size(), (512, 512));
    let (w, h, _) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (431, 263));
    assert_eq!(app.meshes[0].borrow().rotation.y, 0.02);
}
