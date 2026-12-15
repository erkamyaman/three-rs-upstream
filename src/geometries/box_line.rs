//! Port of the addon `three.js/examples/jsm/geometries/BoxLineGeometry.js`.

use crate::core::{BufferAttribute, BufferGeometry};

/// `new BoxLineGeometry()`, a unit box with one segment on each axis.
pub fn box_line_geometry_default() -> BufferGeometry {
    box_line_geometry(1.0, 1.0, 1.0, 1, 1, 1)
}

/// A rectangular grid on each face for `LineSegments`. Each slice is a
/// closed rectangle. Like Three, this emits the twelve outer edges twice
/// and retains the order of the x, y and z slices.
pub fn box_line_geometry(
    width: f64,
    height: f64,
    depth: f64,
    width_segments: usize,
    height_segments: usize,
    depth_segments: usize,
) -> BufferGeometry {
    let mut vertices = Vec::new();
    let mut rectangle = |a: [f64; 3], b, c, d| {
        for point in [a, b, b, c, c, d, d, a] {
            vertices.extend(point.map(|component| component as f32));
        }
    };
    let (w, h, d) = (width / 2.0, height / 2.0, depth / 2.0);
    // Repeated addition matches the JS rounding at each subdivision.
    let mut x = -w;
    let dx = width / width_segments as f64;
    for _ in 0..=width_segments {
        rectangle([x, -h, -d], [x, h, -d], [x, h, d], [x, -h, d]);
        x += dx;
    }
    let mut y = -h;
    let dy = height / height_segments as f64;
    for _ in 0..=height_segments {
        rectangle([-w, y, -d], [w, y, -d], [w, y, d], [-w, y, d]);
        y += dy;
    }
    let mut z = -d;
    let dz = depth / depth_segments as f64;
    for _ in 0..=depth_segments {
        rectangle([-w, -h, z], [-w, h, z], [w, h, z], [w, -h, z]);
        z += dz;
    }
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute("position", BufferAttribute::new(vertices, 3));
    geometry
}
