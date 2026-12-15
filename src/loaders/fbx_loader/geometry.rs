use super::{invalid, Error, Graph, Id, Node, Skeleton};
use crate::core::{BufferAttribute, BufferGeometry, ObjectRef, TypedArray};
use crate::extras::shape_utils::triangulate_shape;
use crate::math::{Matrix4, Vector2, Vector3};
use std::collections::HashMap;

fn index(v: f64, count: usize) -> Result<usize, Error> {
    if v < 0. || v >= count as f64 || v.fract() != 0. {
        return Err(invalid("invalid geometry index"));
    }
    Ok(v as usize)
}

struct Layer<'a> {
    values: &'a [f64],
    indices: Option<&'a [f64]>,
    by_vertex: bool,
}
impl<'a> Layer<'a> {
    fn new(node: &'a Node, values: &str, indices: &str) -> Result<Self, Error> {
        let by_vertex = match node.need("MappingInformationType")?.text(0)? {
            "ByPolygonVertex" => false,
            "ByVertice" | "ByVertex" => true,
            _ => return Err(invalid("unsupported attribute mapping")),
        };
        let indices = match node.need("ReferenceInformationType")?.text(0)? {
            "IndexToDirect" => Some(node.array(indices)?),
            "Direct" => None,
            _ => return Err(invalid("unsupported attribute reference")),
        };
        Ok(Self {
            values: node.array(values)?,
            indices,
            by_vertex,
        })
    }
    fn read<const N: usize>(&self, corner: usize, vertex: usize) -> Result<[f32; N], Error> {
        let i = if self.by_vertex { vertex } else { corner };
        let i = match self.indices {
            Some(ix) => index(
                *ix.get(i).ok_or_else(|| invalid("missing corner index"))?,
                self.values.len() / N,
            )?,
            None => i,
        };
        let values = self
            .values
            .get(i * N..i * N + N)
            .ok_or_else(|| invalid("missing corner data"))?;
        Ok(std::array::from_fn(|c| values[c] as f32))
    }
}

fn triangles(face: &[usize], positions: &[f64]) -> Vec<[usize; 3]> {
    if face.len() == 3 {
        return vec![[0, 1, 2]];
    }
    // Project onto the face tangent plane using Newell's normal before
    // triangulating. The diagonal affects both interpolated normals and UVs.
    let points: Vec<_> = face
        .iter()
        .map(|i| Vector3::new(positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]))
        .collect();
    let mut n = Vector3::ZERO;
    for (p, q) in points.iter().zip(points.iter().cycle().skip(1)) {
        n.x += (p.y - q.y) * (p.z + q.z);
        n.y += (p.z - q.z) * (p.x + q.x);
        n.z += (p.x - q.x) * (p.y + q.y);
    }
    n.normalize();
    let up = if n.z.abs() > 0.5 {
        Vector3::new(0., 1., 0.)
    } else {
        Vector3::new(0., 0., 1.)
    };
    let t = up.crossed(&n).normalized();
    let b = n.crossed(&t).normalized();
    let mut contour = points
        .iter()
        .map(|p| Vector2::new(p.dot(&t), p.dot(&b)))
        .collect();
    triangulate_shape(&mut contour, &mut [])
}

#[derive(Clone, Default)]
struct Influence {
    ids: [u32; 4],
    weights: [f32; 4],
}

impl Graph<'_> {
    fn clusters(
        &self,
        id: Id,
        bones: &HashMap<Id, ObjectRef>,
        count: usize,
    ) -> Result<(Vec<Influence>, Skeleton), Error> {
        let skin = self.single(id, "Deformer")?;
        if self.objects[&skin].text(2)? != "Skin" {
            return Err(invalid("expected skin deformer"));
        }
        let mut mapped = vec![Vec::<(u32, f64)>::new(); count];
        let mut inverse = Vec::new();
        let mut joints = Vec::new();
        for (i, cluster) in self.children(skin, "Deformer").into_iter().enumerate() {
            joints.push(
                bones
                    .get(&cluster)
                    .ok_or_else(|| invalid("missing cluster joint"))?
                    .clone(),
            );
            let node = self.objects[&cluster];
            let elements = node
                .array("TransformLink")?
                .try_into()
                .map_err(|_| invalid("expected bind matrix"))?;
            let mut matrix = Matrix4 { elements };
            if matrix.determinant() == 0. {
                return Err(invalid("singular bind matrix"));
            }
            matrix.invert();
            inverse.push(matrix);
            if node.child("Indexes").is_none() {
                continue;
            }
            let indices = node.array("Indexes")?;
            let weights = node.array("Weights")?;
            if indices.len() != weights.len() {
                return Err(invalid("invalid skin weights"));
            }
            for (&point, &weight) in indices.iter().zip(weights) {
                mapped[index(point, count)?].push((i as u32, weight));
            }
        }
        if joints.is_empty() {
            return Err(invalid("missing skin clusters"));
        }
        let influences = mapped
            .into_iter()
            .map(|mut row| {
                if row.len() > 4 {
                    row.sort_by(|a, b| b.1.total_cmp(&a.1));
                }
                let mut influence = Influence::default();
                for (i, (joint, weight)) in row.into_iter().take(4).enumerate() {
                    influence.ids[i] = joint;
                    influence.weights[i] = weight as f32;
                }
                influence
            })
            .collect();
        Ok((influences, Skeleton::new(joints, Some(inverse))))
    }

    pub(super) fn geometry(
        &self,
        id: Id,
        bones: &HashMap<Id, ObjectRef>,
    ) -> Result<(BufferGeometry, Option<Skeleton>), Error> {
        let geo = self.objects[&id];
        let coordinates = geo.array("Vertices")?;
        let indices = geo.array("PolygonVertexIndex")?;
        if !coordinates.len().is_multiple_of(3) || indices.is_empty() || indices.len() > 1_000_000 {
            return Err(invalid("invalid mesh size"));
        }
        if self.children(id, "Deformer").is_empty() {
            return Ok((mesh_geometry(geo, coordinates, indices, &[])?, None));
        }
        let count = coordinates.len() / 3;
        let (influences, skeleton) = self.clusters(id, bones, count)?;
        let data = mesh_geometry(geo, coordinates, indices, &influences)?;
        Ok((data, Some(skeleton)))
    }
}

fn mesh_geometry(
    geo: &Node,
    coordinates: &[f64],
    indices: &[f64],
    influences: &[Influence],
) -> Result<BufferGeometry, Error> {
    let normal = Layer::new(geo.need("LayerElementNormal")?, "Normals", "NormalsIndex")?;
    let uv = geo
        .child("LayerElementUV")
        .map(|node| Layer::new(node, "UV", "UVIndex"))
        .transpose()?;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();
    let mut start = 0;
    let mut face = Vec::new();
    for (corner, &v) in indices.iter().enumerate() {
        face.push(index(
            if v < 0. { -1. - v } else { v },
            coordinates.len() / 3,
        )?);
        if face.len() > 1024 {
            return Err(invalid("polygon too large"));
        }
        if v >= 0. {
            continue;
        }
        if face.len() < 3 {
            return Err(invalid("short polygon"));
        }
        for triangle in triangles(&face, coordinates) {
            for offset in triangle {
                let i = face[offset];
                positions.extend(coordinates[i * 3..i * 3 + 3].iter().map(|v| *v as f32));
                let [x, y, z] = normal.read(start + offset, i)?;
                let n = Vector3::new(x as f64, y as f64, z as f64).normalized();
                normals.extend(n.to_array().map(|c| c as f32));
                if let Some(layer) = &uv {
                    uvs.extend(layer.read::<2>(start + offset, i)?);
                }
                if let Some(influence) = influences.get(i) {
                    joints.extend(influence.ids);
                    weights.extend(influence.weights);
                }
            }
        }
        face.clear();
        start = corner + 1;
    }
    if !face.is_empty() || positions.is_empty() {
        return Err(invalid("incomplete or empty mesh"));
    }
    let mut data = BufferGeometry::new();
    data.set_attribute("position", BufferAttribute::new(positions, 3));
    data.set_attribute("normal", BufferAttribute::new(normals, 3));
    if uv.is_some() {
        data.set_attribute("uv", BufferAttribute::new(uvs, 2));
    }
    if !joints.is_empty() {
        data.set_attribute(
            "skinIndex",
            BufferAttribute::from_typed(TypedArray::U32(joints), 4, false),
        );
        data.set_attribute("skinWeight", BufferAttribute::new(weights, 4));
    }
    Ok(data)
}
