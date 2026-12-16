//! Two rooms lit by independently captured light probe volumes with a
//! one-unit falloff at their shared doorway, from Three.js webgpu_lightprobes_complex.
mod probes {
    include!("shared/light_probes.rs");
}
pub use probes::*;
use std::f64::consts::FRAC_PI_2;
use three_rs::geometries::{cone_geometry, cylinder_geometry};
use three_rs::materials::Side;
use three_rs::{
    box_geometry, plane_geometry, sphere_geometry, torus_knot_geometry, Color,
    MeshStandardNodeMaterial, Vector3,
};

pub fn init() -> App {
    let size = Vector3::new(7.8, 4.7, 7.6);
    let mut app = probes::setup(
        16.,
        vec![
            (Vector3::new(-3.9, 2.45, 0.), size, 1.),
            (Vector3::new(3.9, 2.45, 0.), size, 1.),
        ],
    );
    let scene = &app.scene;
    let mut room = probes::standard(0xcccccc);
    room.side = Side::Back;
    probes::mesh(
        scene,
        box_geometry(16., 5., 8., 1, 1, 1),
        room,
        [0., 2.5, 0.],
        false,
        true,
    );
    for (x, hex, angle) in [(-7.99, 0xdd2200, FRAC_PI_2), (7.99, 0x0044ff, -FRAC_PI_2)] {
        probes::mesh(
            scene,
            plane_geometry(8., 5., 1, 1),
            probes::standard(hex),
            [x, 2.5, 0.],
            false,
            false,
        )
        .borrow_mut()
        .set_rotation(0., angle, 0.);
    }
    let block = |[w, h, d]: [f64; 3], at, color, receive| {
        probes::mesh(
            scene,
            box_geometry(w, h, d, 1, 1, 1),
            probes::standard(color),
            at,
            true,
            receive,
        );
    };
    let gap = 1.25;
    for side in [-1., 1.] {
        block(
            [0.3, 5., 4. - gap],
            [0., 2.5, side * (gap + (4. - gap) * 0.5)],
            0xcccccc,
            true,
        );
    }
    block([0.3, 1.2, 2. * gap], [0., 4.4, 0.], 0xcccccc, true);
    for x in [-6., -2., 2., 6.] {
        for z in [-2.5, 2.5] {
            probes::mesh(
                scene,
                cylinder_geometry(0.3, 0.3, 4., 16),
                probes::standard(0xeeeeee),
                [x, 2., z],
                true,
                true,
            );
        }
    }
    block([2.4, 0.12, 1.4], [-4., 1., 0.], 0x886644, true);
    for x in [-5.05, -2.95] {
        for z in [-0.55, 0.55] {
            block([0.1, 1., 0.1], [x, 0.5, z], 0x886644, false);
        }
    }
    probes::mesh(
        scene,
        sphere_geometry(0.35, 32, 32),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffd700), 0.4, 0.3),
        [-4., 1.41, 0.],
        true,
        true,
    );
    for (width, height) in [(1.5, 0.5), (1., 1.), (0.5, 1.5)] {
        block([width, height, 1.], [-7., height * 0.5, 0.], 0xeeeeee, true);
    }
    block([0.8, 1.2, 0.8], [4., 0.6, 0.], 0xeeeeee, true);
    probes::mesh(
        scene,
        torus_knot_geometry(0.3, 0.1, 64, 16, 2., 3.),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xff44aa), 0.5, 0.2),
        [4., 1.65, 0.],
        true,
        true,
    );
    probes::mesh(
        scene,
        cone_geometry(0.4, 2.5, 5, 1),
        probes::standard(0xeeeeee),
        [6.5, 1.25, -1.5],
        true,
        true,
    );
    probes::light(scene, -4., 0xffaa44, 30., 12., -0.002, 0.);
    probes::light(scene, 4., 0x88bbff, 30., 12., -0.002, 0.);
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
        .unwrap_or_else(|| "target/webgpu_lightprobes_complex.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
