//! Indexed geometry for the seven teapot LODs, retaining the order of the
//! upstream patches. Workgroups cover 64 triangles, debug colors span 126.
use three_rs::nodes::tsl::{storage_data, storage_f32, StorageArray};
use three_rs::nodes::Type;
use three_rs::teapot_geometry;

pub const ERRORS: [f64; 7] = [0., 0.005, 0.015, 0.03, 0.06, 0.1, 0.2];
pub struct Geometry {
    pub vertices: StorageArray,
    pub uv: StorageArray,
    pub indices: StorageArray,
    pub ids: StorageArray,
    pub levels: StorageArray,
    pub bounds: StorageArray,
}

impl Geometry {
    pub fn new() -> Self {
        let mut vertices = Vec::new();
        let mut uv = Vec::new();
        let mut indices = Vec::new();
        let mut ids = Vec::new();
        let mut levels = Vec::new();
        let mut bounds = Vec::new();
        let mut meshlet = 1;
        for segments in [10, 8, 6, 5, 4, 3, 2] {
            let geom = teapot_geometry(1., segments);
            let positions = geom.position().unwrap();
            let tex = geom.get_attribute("uv").unwrap();
            let triangles = geom.index.as_ref().unwrap();
            let base = (vertices.len() / 4) as u32;
            let n = triangles.count() / 3;
            levels.extend([
                (indices.len() / 3) as u32,
                n as u32,
                (bounds.len() / 4) as u32,
                0,
            ]);
            for i in 0..positions.count() {
                vertices.extend([
                    positions.get_x(i) as f32,
                    positions.get_y(i) as f32,
                    positions.get_z(i) as f32,
                    1.,
                ]);
                uv.extend([tex.get_x(i) as f32, tex.get_y(i) as f32]);
            }
            for i in 0..n {
                if i != 0 && i % 126 == 0 {
                    meshlet += 1;
                }
                ids.push(meshlet);
                indices.extend((0..3).map(|v| base + triangles.get_x(i * 3 + v) as u32));
            }
            meshlet += 1;
            for first in (0..n).step_by(64) {
                // Average the triangle corners, including repeated vertices.
                let corners = (3 * first..3 * (first + 64).min(n)).map(|i| {
                    let v = triangles.get_x(i);
                    [positions.get_x(v), positions.get_y(v), positions.get_z(v)]
                });
                let mut center = [0.; 3];
                for point in corners.clone() {
                    for (c, v) in center.iter_mut().zip(point) {
                        *c += v;
                    }
                }
                for c in &mut center {
                    *c /= corners.len() as f64;
                }
                let r2 = corners
                    .map(|point| {
                        point
                            .into_iter()
                            .zip(center)
                            .map(|(x, c)| (x - c) * (x - c))
                            .sum::<f64>()
                    })
                    .fold(0., f64::max);
                bounds.extend(center.map(|v| v as f32));
                bounds.push(r2.sqrt() as f32);
            }
        }
        assert!(ids.len() <= 1 << super::TRI_BITS);
        Self {
            vertices: storage_f32(&vertices, Type::Vec4).to_read_only(),
            uv: storage_f32(&uv, Type::Vec2).to_read_only(),
            indices: storage_data(&indices, Type::U32).to_read_only(),
            ids: storage_data(&ids, Type::U32).to_read_only(),
            levels: storage_data(&levels, Type::UVec4).to_read_only(),
            bounds: storage_f32(&bounds, Type::Vec4).to_read_only(),
        }
    }
}
