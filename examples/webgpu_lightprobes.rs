//! Three.js webgpu_lightprobes. A 6×6×6 irradiance volume fills a Cornell box.
mod probes {
    include!("shared/light_probes.rs");
}
pub use probes::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_6, FRAC_PI_8, PI};
use three_rs::{box_geometry, plane_geometry, sphere_geometry, Vector3};

pub fn init() -> App {
    let mut app = probes::setup(
        8.,
        vec![(Vector3::new(0., 2.45, 0.), Vector3::new(5.6, 4.7, 5.6), 0.)],
    );
    let scene = &app.scene;
    for (color, height, at, rx, ry) in [
        (0xcccccc, 6., [0., 0., 0.], -FRAC_PI_2, 0.),
        (0xcccccc, 6., [0., 5., 0.], FRAC_PI_2, 0.),
        (0xcccccc, 5., [0., 2.5, -3.], 0., 0.),
        (0xcccccc, 5., [0., 2.5, 3.], 0., PI),
        (0xff0000, 5., [-3., 2.5, 0.], 0., FRAC_PI_2),
        (0x00ff00, 5., [3., 2.5, 0.], 0., -FRAC_PI_2),
    ] {
        probes::mesh(
            scene,
            plane_geometry(6., height, 1, 1),
            probes::standard(color),
            at,
            false,
            true,
        )
        .borrow_mut()
        .set_rotation(rx, ry, 0.);
    }
    for (height, at, angle) in [
        (2.5, [-0.8, 1.25, -0.8], FRAC_PI_8),
        (1.2, [1., 0.6, 0.5], -FRAC_PI_6),
    ] {
        probes::mesh(
            scene,
            box_geometry(1.2, height, 1.2, 1, 1, 1),
            probes::standard(0xeeeeee),
            at,
            true,
            true,
        )
        .borrow_mut()
        .set_rotation(0., angle, 0.);
    }
    probes::mesh(
        scene,
        sphere_geometry(0.5, 32, 32),
        probes::standard(0xeeeeee),
        [1., 1.9, 0.5],
        true,
        true,
    );
    probes::light(scene, 0., 0xffffff, 40., 10., 0., -0.02);
    bake(&mut app, 6);
    app
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_lightprobes.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
