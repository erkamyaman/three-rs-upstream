//! Skin a sequence of equal-sized sections, after examples/jsm/geometries/LoftGeometry.js.
use crate::core::BufferAttribute;
use crate::extras::shape_utils::{is_clock_wise, triangulate_shape};
use crate::{BufferGeometry, Vector2, Vector3};

/// A closed wall and either, both or neither end cap.
#[derive(Clone, Copy, Debug)]
pub struct LoftOptions {
    /// Wrap the last point of each section back to its first.
    pub closed: bool,
    /// Add a flat cap facing away from the second section.
    pub cap_start: bool,
    /// Add a flat cap facing away from the penultimate section.
    pub cap_end: bool,
}
impl Default for LoftOptions {
    fn default() -> Self {
        Self {
            closed: true,
            cap_start: false,
            cap_end: false,
        }
    }
}

#[derive(Default)]
struct Surface {
    positions: Vec<f32>,
    uvs: Vec<f32>,
    indices: Vec<u32>,
}
impl Surface {
    fn vertex(&mut self, p: Vector3, u: f64, v: f64) {
        self.positions.extend(p.to_array().map(|c| c as f32));
        self.uvs.extend([u as f32, v as f32]);
    }
    fn cap(&mut self, section: &[Vector3], neighbor: &[Vector3]) {
        // Newell's method works for concave as well as convex sections.
        let mut normal = Vector3::default();
        let mut center = Vector3::default();
        let mut adjacent = Vector3::default();
        for (i, p) in section.iter().enumerate() {
            let q = section[(i + 1) % section.len()];
            center.add(p);
            adjacent.add(&neighbor[i]);
            normal.x += (p.y - q.y) * (p.z + q.z);
            normal.y += (p.z - q.z) * (p.x + q.x);
            normal.z += (p.x - q.x) * (p.y + q.y);
        }
        normal.normalize();
        center.divide_scalar(section.len() as f64);
        adjacent.divide_scalar(section.len() as f64).sub(&center);
        if normal.dot(&adjacent) > 0. {
            normal.negate();
        }
        let mut tangent = if normal.x.abs() > 0.9 {
            Vector3::new(0., 1., 0.)
        } else {
            Vector3::new(1., 0., 0.)
        };
        let mut bitangent = Vector3::default();
        bitangent.cross_vectors(&normal, &tangent).normalize();
        tangent.cross_vectors(&bitangent, &normal);
        let mut points = section.to_vec();
        let mut contour = section
            .iter()
            .map(|&p| {
                let mut d = p;
                d.sub(&center);
                Vector2::new(d.dot(&tangent), d.dot(&bitangent))
            })
            .collect::<Vec<_>>();
        if is_clock_wise(&contour) {
            contour.reverse();
            points.reverse();
        }
        let faces = triangulate_shape(&mut contour, &mut []);
        let mut min = Vector2::new(f64::INFINITY, f64::INFINITY);
        let mut max = Vector2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for v in &contour {
            min.min(v);
            max.max(v);
        }
        let width = (max.x - min.x).max(f64::EPSILON);
        let height = (max.y - min.y).max(f64::EPSILON);
        let offset = (self.positions.len() / 3) as u32;
        // Separate cap vertices keep the boundary sharp.
        for (&p, v) in points.iter().zip(&contour) {
            self.vertex(p, (v.x - min.x) / width, (v.y - min.y) / height);
        }
        for face in faces {
            self.indices.extend(face.map(|index| offset + index as u32));
        }
    }
}

/// Join rows of 3D points, with UVs proportional to arc length in each
/// direction. Returns an empty geometry for incomplete or uneven rows.
pub fn loft_geometry(sections: &[Vec<Vector3>], options: LoftOptions) -> BufferGeometry {
    let mut geometry = BufferGeometry::new();
    let rows = sections.len();
    if rows < 2 {
        return geometry;
    }
    let columns = sections[0].len();
    if columns < 2 || sections.iter().any(|s| s.len() != columns) {
        return geometry;
    }
    let stride = columns + usize::from(options.closed);
    let mut surface = Surface::default();
    let mut u = vec![0.; rows];
    for (i, pair) in sections.windows(2).enumerate() {
        let distance = pair[0]
            .iter()
            .zip(&pair[1])
            .map(|(a, b)| a.distance_to(b))
            .sum::<f64>();
        u[i + 1] = u[i] + distance / columns as f64;
    }
    let at = |distances: &[f64], i: usize| {
        let last = distances.len() - 1;
        if distances[last] > 0. {
            distances[i] / distances[last]
        } else {
            i as f64 / last as f64
        }
    };
    let mut v = vec![0.; stride];
    for (i, section) in sections.iter().enumerate() {
        for j in 1..stride {
            v[j] = v[j - 1] + section[j % columns].distance_to(&section[j - 1]);
        }
        for j in 0..stride {
            surface.vertex(section[j % columns], at(&u, i), at(&v, j));
            if i + 1 < rows && j + 1 < stride {
                let a = (i * stride + j) as u32;
                let d = a + stride as u32;
                surface.indices.extend([a, a + 1, d, a + 1, d + 1, d]);
            }
        }
    }
    if options.cap_start {
        surface.cap(&sections[0], &sections[1]);
    }
    if options.cap_end {
        surface.cap(&sections[rows - 1], &sections[rows - 2]);
    }
    geometry.set_index(&surface.indices);
    geometry.set_attribute("position", BufferAttribute::new(surface.positions, 3));
    geometry.set_attribute("uv", BufferAttribute::new(surface.uvs, 2));
    geometry.compute_vertex_normals();
    // At a closed seam the same point has UVs at both ends of [0,1].
    if options.closed {
        let normals = geometry.get_attribute_mut("normal").unwrap();
        for i in 0..rows {
            let a = i * stride;
            let b = a + columns;
            let mut v = Vector3::new(
                normals.get_x(a) + normals.get_x(b),
                normals.get_y(a) + normals.get_y(b),
                normals.get_z(a) + normals.get_z(b),
            );
            v.normalize();
            for index in [a, b] {
                normals.set_xyz(index, v.x, v.y, v.z);
            }
        }
    }
    geometry
}
