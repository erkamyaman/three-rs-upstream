//! Merge each prop into a single indexed mesh. The flat partId attribute
//! selects its finishes inside a shared material for all instances.
use std::collections::HashMap;
use std::rc::Rc;
use three_rs::core::BufferAttribute;
use three_rs::{
    BufferGeometry, InstancedMesh, Matrix4, MeshStandardNodeMaterial, ObjectRef, Vector3,
};

pub fn instances(g: BufferGeometry, m: MeshStandardNodeMaterial, poses: &[Matrix4]) -> ObjectRef {
    let mesh = InstancedMesh::new(Rc::new(g), m, poses.len());
    {
        let mut obj = mesh.borrow_mut();
        obj.cast_shadow = true;
        obj.receive_shadow = true;
        obj.visible = !poses.is_empty();
        for (i, matrix) in poses.iter().enumerate() {
            obj.set_matrix_at(i, matrix);
        }
    }
    mesh
}

#[derive(Default)]
pub struct Parts {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    ids: Vec<f32>,
    indices: Vec<u32>,
}
impl Parts {
    pub fn add(&mut self, id: u8, g: &BufferGeometry) {
        let base = self.ids.len() as u32;
        self.positions
            .extend_from_slice(&g.position().unwrap().array());
        self.normals.extend_from_slice(&g.normal().unwrap().array());
        self.uvs.extend_from_slice(&g.uv().unwrap().array());
        if let Some(zones) = g.get_attribute("partId") {
            self.ids.extend_from_slice(&zones.array());
        } else {
            self.ids.resize(self.positions.len() / 3, id as f32);
        }
        let index = g.index.as_ref().unwrap();
        self.indices
            .extend((0..index.count()).map(|i| base + index.get_x(i) as u32));
    }
    pub fn build(self) -> BufferGeometry {
        let mut g = BufferGeometry::new();
        g.set_attribute("position", BufferAttribute::new(self.positions, 3));
        g.set_attribute("normal", BufferAttribute::new(self.normals, 3));
        g.set_attribute("uv", BufferAttribute::new(self.uvs, 2));
        g.set_attribute("partId", BufferAttribute::new(self.ids, 1));
        g.set_index(&self.indices);
        g
    }
}
pub fn get(a: &BufferAttribute, i: usize) -> Vector3 {
    Vector3::new(a.get_x(i), a.get_y(i), a.get_z(i))
}
/// BufferGeometryUtils.mergeVertices at its default tolerance. Trousers are
/// joined on position alone so new normals cross the seams between panels.
pub fn weld(g: &BufferGeometry, by_position: bool) -> BufferGeometry {
    let mut map = HashMap::new();
    let mut out = Parts::default();
    let p = g.position().unwrap();
    let n = g.normal().unwrap();
    let uv = g.uv().unwrap();
    let count = g.index.as_ref().map_or(p.count(), |a| a.count());
    for i in 0..count {
        let i = g.index.as_ref().map_or(i, |a| a.get_x(i));
        let v = get(p, i);
        let normal = if by_position {
            Vector3::default()
        } else {
            get(n, i)
        };
        let tex = if by_position {
            [0.; 2]
        } else {
            [uv.get_x(i), uv.get_y(i)]
        };
        let key = [v.x, v.y, v.z, normal.x, normal.y, normal.z, tex[0], tex[1]]
            .map(|x| (x * 10000. + 0.5) as i32);
        let j = *map.entry(key).or_insert_with(|| {
            let idx = out.ids.len() as u32;
            out.positions.extend(v.to_array().map(|x| x as f32));
            out.normals.extend(normal.to_array().map(|x| x as f32));
            out.uvs.extend(tex.map(|x| x as f32));
            out.ids.push(0.);
            idx
        });
        out.indices.push(j);
    }
    let mut mesh = out.build();
    mesh.delete_attribute("partId");
    if by_position {
        mesh.compute_vertex_normals();
    }
    mesh
}
