//! Ports of `EdgesGeometry.js` and `WireframeGeometry.js` in three.js.

use std::collections::{HashMap, HashSet};

use crate::core::{BufferAttribute, BufferGeometry, Group};
use crate::math::{Triangle, Vector3, DEG2RAD};

// Three keys edges by coordinates, so vertices split at UV or normal seams
// still meet. Its string keys collapse signed zero and all NaN payloads.
// Use the f64 bits to retain precision until the final Float32BufferAttribute.
type Key = [u64; 3];

fn key(point: Vector3) -> Key {
    point.to_array().map(|value| {
        if value == 0.0 {
            0
        } else if value.is_nan() {
            f64::NAN.to_bits()
        } else {
            value.to_bits()
        }
    })
}

fn segment(a: Vector3, b: Vector3) -> [f32; 6] {
    [a.x, a.y, a.z, b.x, b.y, b.z].map(|v| v as f32)
}

// Both constructors ignore drawRange. Only indexed WireframeGeometry
// follows groups, including their order and any overlaps.
fn triangles(source: &BufferGeometry, groups: &[Group], mut visit: impl FnMut([Vector3; 3])) {
    let Some(position) = source.position() else {
        return;
    };
    if position.item_size < 3 {
        return;
    }
    let count = position.count();
    let index = source.index.as_ref();
    let limit = index.map_or(count, |i| i.count());
    let mut range = |start: usize, end: usize| {
        for i in (start..end.saturating_sub(2)).step_by(3) {
            let indices = [i, i + 1, i + 2].map(|j| index.map_or(j, |idx| idx.get_x(j)));
            if indices.iter().all(|&j| j < count) {
                visit(indices.map(|j| position.get_vector3(j)));
            }
        }
    };
    if index.is_some() && !groups.is_empty() {
        for group in groups {
            range(
                group.start,
                group.start.saturating_add(group.count).min(limit),
            );
        }
    } else {
        range(0, limit);
    }
}

fn lines(vertices: Vec<f32>) -> BufferGeometry {
    let mut result = BufferGeometry::new();
    result.set_attribute("position", BufferAttribute::new(vertices, 3));
    result
}

/// `new EdgesGeometry( geometry )`, with Three's one-degree threshold.
pub fn edges_geometry_default(geometry: &BufferGeometry) -> BufferGeometry {
    edges_geometry(geometry, 1.0)
}

/// `new EdgesGeometry( geometry, thresholdAngle )`. Emits pairs of endpoints
/// for creases and open boundaries. The threshold is in degrees. Four-place
/// rounding affects edge matching only; emitted endpoints keep their positions.
pub fn edges_geometry(geometry: &BufferGeometry, threshold_angle: f64) -> BufferGeometry {
    let threshold_dot = (DEG2RAD * threshold_angle).cos();
    let mut vertices = Vec::new();
    // Three assigns null to a matched edge. Keep its slot occupied so a
    // third face with the same winding cannot reinsert it. The separate
    // vector retains the JS insertion order for unmatched boundaries.
    let mut slots = HashMap::<(Key, Key), usize>::new();
    let mut pending = Vec::<Option<([f32; 6], Vector3)>>::new();
    triangles(geometry, &[], |points| {
        let keys = points.map(|mut p| {
            p.multiply_scalar(10_000.0).round();
            key(p)
        });
        if keys[0] == keys[1] || keys[1] == keys[2] || keys[2] == keys[0] {
            return;
        }
        let normal = Triangle::static_get_normal(&points[0], &points[1], &points[2]);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (keys[i], keys[j]);
            if let Some((_, sibling)) = slots.get(&(b, a)).and_then(|&slot| pending[slot].take()) {
                if normal.dot(&sibling) <= threshold_dot {
                    vertices.extend(segment(points[i], points[j]));
                }
            } else {
                slots.entry((a, b)).or_insert_with(|| {
                    pending.push(Some((segment(points[i], points[j]), normal)));
                    pending.len() - 1
                });
            }
        }
    });
    for (edge, _) in pending.into_iter().flatten() {
        vertices.extend(edge);
    }
    lines(vertices)
}

/// `new WireframeGeometry( geometry )`. Each distinct undirected edge
/// appears once, in the direction and order first seen in the triangles.
pub fn wireframe_geometry(geometry: &BufferGeometry) -> BufferGeometry {
    lines(wireframe_positions(geometry))
}

// The wide-line addon can use these positions directly as its instance data.
pub(crate) fn wireframe_positions(geometry: &BufferGeometry) -> Vec<f32> {
    let mut vertices = Vec::new();
    let mut seen = HashSet::new();
    triangles(geometry, &geometry.groups, |points| {
        let keys = points.map(key);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (keys[i], keys[j]);
            if seen.insert(if a <= b { (a, b) } else { (b, a) }) {
                vertices.extend(segment(points[i], points[j]));
            }
        }
    });
    vertices
}
