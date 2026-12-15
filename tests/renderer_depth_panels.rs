//! A red/green screenshot cannot distinguish logarithmic from reversed Z.
//! Read all three depth attachments at the same rays and check the encodings.
#[path = "../examples/webgpu_camera_logarithmicdepthbuffer.rs"]
#[allow(dead_code)]
mod logarithmic;
#[path = "../examples/webgpu_reversed_depth_buffer.rs"]
#[allow(dead_code)]
mod reversed;
use std::f64::consts::FRAC_PI_6;
use three_rs::nodes::tsl::{depth_texture_load, float, screen_coordinate, vec4_join};
use three_rs::renderer::RenderTargetOptions;
use three_rs::{MeshBasicNodeMaterial, QuadMesh, RenderTarget, TextureType, Vector3};

#[test]
fn depth_encodings_keep_the_near_surface_visible_at_long_range() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = reversed::init();
    reversed::animate(&mut app);
    let (_, _, pixels) = app.renderer.read_canvas_pixels().unwrap();
    for (row, y) in [416usize, 283, 215, 141, 77].into_iter().enumerate() {
        for panel in 0..3 {
            let x = panel * 264;
            let rgb = |dx: usize| &pixels[(y * 800 + x + dx) * 4..][..3];
            assert_eq!(rgb(110), &[255, 0, 0]);
            assert_eq!(rgb(154), &[0, 255, 0]);
            // Plain depth can alias the two faces. Both improved encodings
            // must preserve the nearer red face in the overlap.
            if panel != 0 || row == 0 {
                assert_eq!(rgb(132), &[255, 0, 0]);
            }
        }
    }
    let mut depths = app
        .panels
        .targets
        .iter()
        .map(|rt| {
            let map = rt.depth_texture().unwrap();
            assert_eq!(map.texture_type(), TextureType::Float);
            depth_texture_load(&map, screen_coordinate())
        })
        .collect::<Vec<_>>();
    depths.push(float(1.));
    let mut material = MeshBasicNodeMaterial::new();
    material.fragment_node = Some(vec4_join(depths));
    let mut options = RenderTargetOptions::default();
    options.texture_type = TextureType::HalfFloat;
    let probe = RenderTarget::new_with_options(264, 500, options).unwrap();
    app.renderer.set_render_target(Some(probe.clone()));
    app.renderer.render_quad(&QuadMesh::new(material));
    app.renderer.set_render_target(None);
    let (_, _, depths) = app.renderer.read_target_pixels_rgba16f(&probe).unwrap();
    assert_eq!(&depths[..3], &[1., 1., 0.]);
    assert_eq!(app.renderer.clear_depth_value(), 1.);
    let (near, far) = (app.camera.near, app.camera.far);
    // Intersect the centre-column ray with the front plane, rotated by 30°.
    let slope = 0.5 / 250. * 36f64.to_radians().tan();
    for (row, y) in [416usize, 283, 215, 141, 77].into_iter().enumerate() {
        let scale = 1. + 50. * row as f64;
        let d = (12. + 800. * row as f64 - scale * 0.0001 / FRAC_PI_6.cos())
            / (1. - slope * FRAC_PI_6.tan());
        let standard = far / (far - near) * (1. - near / d);
        let log = (d / near).ln() / (far / near).ln();
        let offset = 4 * (y * 264 + 132);
        for (actual, expected) in
            depths[offset..offset + 3]
                .iter()
                .zip([standard, log, 1. - standard])
        {
            assert!(
                (*actual as f64 - expected).abs() < 0.001,
                "{actual} vs {expected} at row {row}"
            );
        }
    }
    reversed::resize(&mut app, 600., 320.);
    let project = |z| {
        Vector3::new(0., 0., z)
            .apply_matrix4(&app.reversed_camera.projection_matrix)
            .z
    };
    assert!((project(-near) - 1.).abs() < 1e-10);
    assert!(project(-far).abs() < 1e-10);
    three_rs::testing::pin_time(Some(650.));
    reversed::animate(&mut app);
    assert_eq!(app.panels.targets[2].size(), (198, 320));
    three_rs::testing::pin_time(None);
}

#[test]
fn split_windows_cover_the_same_frustum_while_zoom_and_pointer_change() {
    let mut app = logarithmic::init();
    logarithmic::animate(&mut app);
    let start = app.cameras[0].node.borrow().position;
    assert!((start.z - 1e-6 * 0.015_f64.exp()).abs() < 1e-15);
    logarithmic::resize(&mut app, 640., 360.);
    logarithmic::set_split(&mut app, 0.625);
    logarithmic::pointer_move(&mut app, 480., 90.);
    logarithmic::wheel(&mut app, 1.);
    logarithmic::animate(&mut app);
    let pos = app.cameras[0].node.borrow().position;
    assert_eq!(pos, app.cameras[1].node.borrow().position);
    assert!(pos.x > 0. && pos.y < 0.);
    assert!((app.zoom_speed - 0.095).abs() < 1e-10);
    assert_eq!(app.panels.targets[0].size(), (400, 360));
    assert_eq!(app.panels.targets[1].size(), (240, 360));
    let left = app.cameras[0].view.unwrap();
    let right = app.cameras[1].view.unwrap();
    assert_eq!(left.width, right.offset_x);
    assert_eq!(left.width + right.width, right.full_width);
    for split in [0., 1.] {
        logarithmic::set_split(&mut app, split);
        logarithmic::animate(&mut app);
        let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
        assert_eq!((w, h), (640, 360));
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 20)
                .count()
                > 10000
        );
    }
}
