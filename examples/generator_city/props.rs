//! Street furniture in metres, one local model per instanced prop.
use super::parts::{get, weld, Parts};
use std::f64::consts::{FRAC_PI_2, TAU};
use three_rs::geometries::{
    box_geometry, cylinder_geometry as cylinder, cylinder_geometry_full, icosahedron_geometry,
    ring_geometry, sphere_geometry_full,
};
use three_rs::{BufferGeometry, Quaternion, Vector3};

fn cuboid(w: f64, h: f64, d: f64) -> BufferGeometry {
    box_geometry(w, h, d, 1, 1, 1)
}

pub fn streetlight() -> BufferGeometry {
    let mut g = Parts::default();
    g.add(0, cylinder(0.18, 0.22, 0.6, 8).translate(0., 0.3, 0.));
    g.add(0, cylinder(0.1, 0.17, 9., 8).translate(0., 4.5, 0.));
    let elbow = 2.4 * 0.35;
    for ((y, z), (y2, z2), r) in [
        ((8.6, 0.), (9.5, elbow), 0.07),
        ((9.5, elbow), (9.2, 2.4), 0.06),
    ] {
        let mut dir = Vector3::new(0., y2 - y, z2 - z);
        let len = dir.length();
        let mut q = Quaternion::default();
        q.set_from_unit_vectors(&Vector3::new(0., 1., 0.), dir.normalize());
        g.add(
            0,
            cylinder(r, r, len, 6)
                .apply_quaternion(&q)
                .translate(0., (y + y2) / 2., (z + z2) / 2.),
        );
    }
    g.add(0, cuboid(0.26, 0.16, 0.7).translate(0., 9.15, 2.6));
    g.add(1, cuboid(0.2, 0.05, 0.5).translate(0., 9.06, 2.6));
    g.build()
}

pub fn trafficlight() -> BufferGeometry {
    let mut g = Parts::default();
    g.add(0, cylinder(0.2, 0.26, 0.5, 8).translate(0., 0.25, 0.));
    g.add(0, cylinder(0.14, 0.168, 6.5, 8).translate(0., 3.25, 0.));
    g.add(
        0,
        cylinder(0.07, 0.1, 5.5, 8)
            .rotate_x(FRAC_PI_2)
            .translate(0., 6.2, 2.75),
    );
    g.add(0, cylinder(0.05, 0.05, 0.575, 6).translate(0., 5.9125, 4.9));
    g.add(0, cuboid(0.4, 0.42, 0.2).translate(0., 2.6, 0.24));
    g.add(0, cuboid(0.36, 0.95, 0.32).translate(0., 5.15, 4.9));
    for (id, y) in [(1, 5.43), (2, 5.15), (3, 4.87)] {
        g.add(
            id,
            cylinder(0.13, 0.13, 0.08, 12)
                .rotate_x(FRAC_PI_2)
                .translate(0., y, 4.71),
        );
    }
    g.build()
}

pub fn bench() -> BufferGeometry {
    let mut g = Parts::default();
    for x in [-0.83, 0.83] {
        g.add(1, cuboid(0.05, 0.45, 0.06).translate(x, 0.225, 0.2));
        g.add(1, cuboid(0.05, 0.85, 0.06).translate(x, 0.425, -0.2));
        g.add(1, cuboid(0.06, 0.05, 0.5).translate(x, 0.41, 0.));
        g.add(1, cuboid(0.05, 0.22, 0.05).translate(x, 0.56, 0.2));
        g.add(1, cuboid(0.05, 0.05, 0.46).translate(x, 0.67, 0.));
        g.add(
            1,
            cuboid(0.05, 0.16, 0.05)
                .rotate_x(-0.6)
                .translate(x, 0.63, 0.27),
        );
    }
    for i in 0..5 {
        g.add(
            0,
            cuboid(1.7, 0.03, 0.07).translate(0., 0.45, -0.18 + i as f64 * 0.09),
        );
    }
    for t in [0., 0.5, 1.] {
        g.add(
            0,
            cuboid(1.7, 0.09, 0.025).rotate_x(0.18).translate(
                0.,
                0.58 + t * 0.27,
                -0.19 - t * 0.06,
            ),
        );
    }
    g.build()
}

pub fn hydrant() -> BufferGeometry {
    let mut g = Parts::default();
    let r = 0.13;
    g.add(
        0,
        cylinder(r * 1.5, r * 1.7, 0.08, 12).translate(0., 0.04, 0.),
    );
    g.add(0, cylinder(r, r * 1.1, 0.55, 12).translate(0., 0.355, 0.));
    g.add(0, cylinder(r * 0.65, r, 0.12, 12).translate(0., 0.69, 0.));
    g.add(
        0,
        sphere_geometry_full(r * 0.65, 10, 4, 0., TAU, 0., FRAC_PI_2).translate(0., 0.75, 0.),
    );
    g.add(
        0,
        cylinder(r * 1.18, r * 1.18, 0.035, 12).translate(0., 0.645, 0.),
    );
    g.add(
        0,
        cylinder(r * 1.28, r * 1.28, 0.04, 12).translate(0., 0.11, 0.),
    );
    for (id, len, offset, rad) in [(0, 0.12, 0.16, 0.06), (1, 0.025, 0.232, 0.07)] {
        for x in [-offset, offset] {
            g.add(
                id,
                cylinder(rad, rad, len, 8)
                    .rotate_z(FRAC_PI_2)
                    .translate(x, 0.45, 0.),
            );
        }
        g.add(
            id,
            cylinder(rad + 0.015, rad + 0.015, len, 8)
                .rotate_x(FRAC_PI_2)
                .translate(0., 0.4, offset),
        );
    }
    g.add(1, cylinder(0.05, 0.05, 0.07, 6).translate(0., 0.87, 0.));
    g.build()
}

pub fn trashcan() -> BufferGeometry {
    let mut g = Parts::default();
    let r = 0.28;
    g.add(
        0,
        cylinder_geometry_full(r, r * 0.92, 0.8, 16, 1, true, 0., TAU).translate(0., 0.4, 0.),
    );
    g.add(
        1,
        cylinder(r + 0.03, r + 0.03, 0.07, 16).translate(0., 0.8, 0.),
    );
    g.add(
        1,
        cylinder(r * 0.92, r * 0.86, 0.06, 16).translate(0., 0.03, 0.),
    );
    g.add(
        2,
        cylinder(r * 0.86, r * 0.7, 0.72, 12).translate(0., 0.4, 0.),
    );
    g.add(
        2,
        &weld(
            icosahedron_geometry(r * 0.82, 1)
                .scale(1., 0.55, 1.)
                .translate(0.02, 0.82, -0.01),
            false,
        ),
    );
    g.build()
}

fn crown(r: f64, x: f64, y: f64, z: f64) -> BufferGeometry {
    let mut g = weld(icosahedron_geometry(r, 1).scale(1., 0.82, 1.), false);
    let positions = g.get_attribute_mut("position").unwrap();
    for i in 0..positions.count() {
        let mut v = get(positions, i);
        let h = (v.x * 127.1 + v.y * 311.7 + v.z * 74.7).sin() * 43758.5453;
        v.multiply_scalar(0.86 + (h - h.floor()) * 0.3);
        positions.set_xyz(i, v.x, v.y, v.z);
    }
    g.translate(x, y, z);
    g.compute_vertex_normals();
    let positions = g.position().unwrap().clone();
    let normals = g.get_attribute_mut("normal").unwrap();
    for i in 0..positions.count() {
        let mut v = get(&positions, i);
        v.sub(&Vector3::new(0., 3.9, 0.1)).normalize();
        let mut n = get(normals, i);
        n.multiply_scalar(0.45).add_scaled_vector(&v, 0.55);
        normals.set_xyz(i, n.x, n.y, n.z);
    }
    g.normalize_normals();
    g
}

pub fn street_tree() -> BufferGeometry {
    let mut g = Parts::default();
    g.add(0, cylinder(0.24, 0.3, 0.05, 10).translate(0., 0.025, 0.));
    g.add(
        2,
        ring_geometry(0.24, 0.62, 16, 4)
            .rotate_x(-FRAC_PI_2)
            .translate(0., 0.045, 0.),
    );
    g.add(
        0,
        cylinder(0.18 * 1.15, 0.18 * 1.6, 0.22, 8).translate(0., 0.11, 0.),
    );
    g.add(
        0,
        cylinder(0.18 * 0.55, 0.18 * 1.1, 2.6, 8).translate(0., 1.3, 0.),
    );
    for (rx, rz, len) in [
        (0.5, 0.2, 1.5),
        (-0.45, -0.3, 1.4),
        (0.1, -0.55, 1.2),
        (-0.15, 0.5, 1.3),
    ] {
        g.add(
            0,
            cylinder(0.03, 0.07, len, 5)
                .translate(0., len / 2., 0.)
                .rotate_x(rx)
                .rotate_z(rz)
                .translate(0., 2.45, 0.),
        );
    }
    for (r, x, y, z) in [
        (2.15, 0., 3.9, 0.1),
        (1.5, 1.15, 4.35, 0.5),
        (1.45, -1.05, 3.55, -0.5),
        (1.3, 0.35, 4.75, -0.65),
        (1.25, -0.35, 4.5, 0.9),
        (1.1, 0.9, 3.3, -0.85),
    ] {
        g.add(1, &crown(r, x, y, z));
    }
    g.build()
}
