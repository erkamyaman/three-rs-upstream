//! FBXLoader subset for binary and ASCII FBX 7.x meshes. Supports Y-up
//! meshes with one untextured Phong material, linear skin clusters and
//! synchronized XYZ translation/rotation keys on a single layer per take.
//! Nonzero pivots, nonuniform inherited bone scales and constraints are
//! outside this subset.
mod animation;
mod ascii;
mod binary;
mod geometry;

use crate::animation::{property_binding::sanitize_node_name, AnimationClip};
use crate::core::ObjectRef;
use crate::math::{Color, ColorSpace, Euler, EulerOrder, Quaternion, Vector3};
use crate::objects::{Bone, Group, Skeleton, SkinnedMesh};
use crate::{Error, Mesh, MeshPhongNodeMaterial};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::rc::Rc;

/// FBX scene root and animation stacks.
pub struct Fbx {
    /// Imported model hierarchy.
    pub scene: ObjectRef,
    /// One animation per take.
    pub animations: Vec<AnimationClip>,
}

/// Synchronous loader for binary and ASCII FBX 7.x meshes.
#[derive(Default, Clone, Debug)]
pub struct FbxLoader;
impl FbxLoader {
    /// Construct a loader with no external resources.
    pub fn new() -> Self {
        Self
    }
    /// Read a character from disk or the viewer's preloaded asset table.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Fbx, Error> {
        self.parse(&crate::io::read(path.as_ref())?)
    }
    /// Decode a static mesh or a skinned character. External textures are unsupported.
    pub fn parse(&self, bytes: &[u8]) -> Result<Fbx, Error> {
        let root = if bytes.starts_with(b"Kaydara FBX Binary") {
            binary::parse(bytes)?
        } else {
            ascii::parse(bytes)?
        };
        let graph = Graph::new(&root)?;
        graph.scene()
    }
}
fn invalid(reason: &str) -> Error {
    Error::UnsupportedFormat {
        what: "FBX data",
        value: reason.into(),
    }
}
enum Value {
    Integer(i64),
    Number(f64),
    Text(String),
    Array(Vec<f64>),
    Raw,
}
#[derive(Default)]
struct Node {
    name: String,
    props: Vec<Value>,
    children: Vec<Node>,
}
impl Node {
    fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.name == name)
    }
    fn need(&self, name: &str) -> Result<&Self, Error> {
        self.child(name)
            .ok_or_else(|| invalid(&format!("missing {name}")))
    }
    fn text(&self, i: usize) -> Result<&str, Error> {
        match self.props.get(i) {
            Some(Value::Text(s)) => Ok(s),
            _ => Err(invalid("expected string")),
        }
    }
    fn integer(&self, i: usize) -> Result<i64, Error> {
        match self.props.get(i) {
            Some(Value::Integer(v)) => Ok(*v),
            _ => Err(invalid("expected integer")),
        }
    }
    fn number(&self, i: usize) -> Result<f64, Error> {
        match self.props.get(i) {
            Some(Value::Number(v)) if v.is_finite() => Ok(*v),
            Some(Value::Integer(v)) => Ok(*v as f64),
            _ => Err(invalid("invalid number")),
        }
    }
    fn array(&self, key: &str) -> Result<&[f64], Error> {
        match self.need(key)?.props.first() {
            Some(Value::Array(a)) => Ok(a),
            _ => Err(invalid("expected array")),
        }
    }
    fn property(&self, key: &str) -> Option<&Self> {
        self.child("Properties70")?
            .children
            .iter()
            .find(|p| p.name == "P" && p.text(0).ok() == Some(key))
    }
    fn scalar(&self, key: &str, default: f64) -> Result<f64, Error> {
        self.property(key).map_or(Ok(default), |p| p.number(4))
    }
    fn vector(&self, key: &str, default: Vector3) -> Result<Vector3, Error> {
        self.property(key).map_or(Ok(default), |p| {
            Ok(Vector3::new(p.number(4)?, p.number(5)?, p.number(6)?))
        })
    }
    fn rotation(&self, angles: Vector3) -> Result<Quaternion, Error> {
        let order = match self.scalar("RotationOrder", 0.)? {
            0. => EulerOrder::ZYX,
            1. => EulerOrder::YZX,
            2. => EulerOrder::XZY,
            3. => EulerOrder::ZXY,
            4. => EulerOrder::YXZ,
            5. => EulerOrder::XYZ,
            _ => return Err(invalid("unsupported Euler order")),
        };
        let quaternion = |v: Vector3, order| {
            *Quaternion::default().set_from_euler(&Euler::new_with_order(
                v.x.to_radians(),
                v.y.to_radians(),
                v.z.to_radians(),
                order,
            ))
        };
        let mut q = quaternion(angles, order);
        if self.property("PreRotation").is_some() {
            q.premultiply(&quaternion(
                self.vector("PreRotation", Vector3::ZERO)?,
                EulerOrder::ZYX,
            ));
        }
        if self.property("PostRotation").is_some() {
            q.multiply(
                quaternion(self.vector("PostRotation", Vector3::ZERO)?, EulerOrder::ZYX).invert(),
            );
        }
        Ok(q)
    }
    fn apply_transform(&self, object: &ObjectRef) -> Result<(), Error> {
        for key in [
            "GeometricTranslation",
            "GeometricRotation",
            "RotationPivot",
            "ScalingPivot",
            "ScalingOffset",
            "RotationOffset",
        ] {
            if self.vector(key, Vector3::ZERO)? != Vector3::ZERO {
                return Err(invalid("unsupported pivot or geometric transform"));
            }
        }
        let mut n = object.borrow_mut();
        n.name = sanitize_node_name(self.text(1)?);
        n.position = self.vector("Lcl Translation", Vector3::ZERO)?;
        n.scale = self.vector("Lcl Scaling", Vector3::new(1., 1., 1.))?;
        n.set_rotation_from_quaternion(
            &self.rotation(self.vector("Lcl Rotation", Vector3::ZERO)?)?,
        );
        Ok(())
    }
    fn material(&self) -> Result<MeshPhongNodeMaterial, Error> {
        if !self
            .need("ShadingModel")?
            .text(0)?
            .eq_ignore_ascii_case("phong")
        {
            return Err(invalid("expected Phong material"));
        }
        let color = |key: &str, default: Color| -> Result<Color, Error> {
            let mut result = default;
            if let Some(c) = self
                .property(key)
                .or_else(|| self.property(&format!("{key}Color")))
            {
                result.set_rgb(c.number(4)?, c.number(5)?, c.number(6)?, ColorSpace::Srgb);
            }
            Ok(result)
        };
        let mut material =
            MeshPhongNodeMaterial::phong(color("Diffuse", Color::from_hex(0xffffff))?);
        material.specular = color("Specular", material.specular)?;
        material.emissive = color("Emissive", material.emissive)?;
        material.shininess = self.scalar("Shininess", material.shininess)?;
        material.opacity = self.scalar("Opacity", 1.)?;
        material.transparent = material.opacity < 1.;
        Ok(material)
    }
}

type Id = i64;
struct Graph<'a> {
    objects: BTreeMap<Id, &'a Node>,
    children: HashMap<Id, Vec<(Id, &'a str)>>,
    parents: HashMap<Id, Vec<Id>>,
}
impl<'a> Graph<'a> {
    fn new(root: &'a Node) -> Result<Self, Error> {
        if let Some(global) = root.child("GlobalSettings") {
            if global.scalar("UpAxis", 1.)? != 1. {
                return Err(invalid("expected Y-up character"));
            }
        }
        let mut graph = Self {
            objects: BTreeMap::new(),
            children: HashMap::new(),
            parents: HashMap::new(),
        };
        for obj in &root.need("Objects")?.children {
            if matches!(obj.name.as_str(), "Texture" | "Video" | "Constraint") {
                return Err(invalid("textures and constraints are unsupported"));
            }
            let id = obj.integer(0)?;
            if id == 0 || graph.objects.insert(id, obj).is_some() {
                return Err(invalid("duplicate or invalid object id"));
            }
        }
        for edge in &root.need("Connections")?.children {
            if edge.name != "C" {
                continue;
            }
            let child = edge.integer(1)?;
            let parent = edge.integer(2)?;
            let has_child = graph.objects.contains_key(&child);
            let has_parent = parent == 0 || graph.objects.contains_key(&parent);
            // Static exports sometimes retain an edge between an omitted
            // animation layer and its omitted stack. Neither belongs to
            // this model. Reject dangling edges incident to a live object.
            if !has_child && !has_parent {
                continue;
            }
            if !has_child || !has_parent {
                return Err(invalid("missing connection endpoint"));
            }
            let label = if edge.props.len() > 3 {
                edge.text(3)?
            } else {
                ""
            };
            graph
                .children
                .entry(parent)
                .or_default()
                .push((child, label));
            graph.parents.entry(child).or_default().push(parent);
        }
        Ok(graph)
    }
    fn children(&self, id: Id, kind: &str) -> Vec<Id> {
        self.children
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|(child, _)| (self.objects[child].name == kind).then_some(*child))
            .collect()
    }
    fn parents(&self, id: Id, kind: &str) -> Vec<Id> {
        self.parents
            .get(&id)
            .into_iter()
            .flatten()
            .filter(|id| self.objects.get(*id).is_some_and(|o| o.name == kind))
            .copied()
            .collect()
    }
    fn single(&self, id: Id, kind: &str) -> Result<Id, Error> {
        match self.children(id, kind).as_slice() {
            [child] => Ok(*child),
            _ => Err(invalid(&format!("expected one connected {kind}"))),
        }
    }
    fn scene(&self) -> Result<Fbx, Error> {
        let scene = Group::new();
        let mut models = BTreeMap::new();
        let mut bones = HashMap::new();
        for (&id, model) in &self.objects {
            if model.name != "Model" {
                continue;
            }
            let node = match model.text(2)? {
                "LimbNode" => {
                    let mut joint = Bone::new();
                    // A bone shared across two skins gets one nested local
                    // identity bone per additional cluster, as in buildSkeleton.
                    for (index, cluster) in self.parents(id, "Deformer").into_iter().enumerate() {
                        if index != 0 {
                            let parent = Bone::new();
                            parent.add(&joint);
                            joint = parent;
                        }
                        joint.borrow_mut().name = sanitize_node_name(model.text(1)?);
                        if bones.insert(cluster, joint.clone()).is_some() {
                            return Err(invalid("ambiguous bone cluster"));
                        }
                    }
                    joint
                }
                "Null" | "Root" => Group::new(),
                "Mesh" => continue,
                _ => return Err(invalid("unsupported model kind")),
            };
            model.apply_transform(&node)?;
            models.insert(id, node);
        }
        let mut bindings = Vec::new();
        let mut has_mesh = false;
        for (&id, model) in &self.objects {
            if model.name != "Model" || model.text(2)? != "Mesh" {
                continue;
            }
            let geometry = self.single(id, "Geometry")?;
            let mat = self.objects[&self.single(id, "Material")?].material()?;
            let (data, skeleton) = self.geometry(geometry, &bones)?;
            let mesh = if let Some(skeleton) = skeleton {
                let mesh = SkinnedMesh::new(Rc::new(data), mat);
                mesh.borrow_mut()
                    .payload
                    .skinned_mesh_mut()
                    .unwrap()
                    .normalize_skin_weights();
                bindings.push((mesh.clone(), skeleton));
                mesh
            } else {
                Mesh::new(Rc::new(data), mat)
            };
            model.apply_transform(&mesh)?;
            models.insert(id, mesh);
            has_mesh = true;
        }
        if !has_mesh {
            return Err(invalid("no mesh"));
        }
        let mut parents = HashMap::new();
        for &id in models.keys() {
            let edges = self.parents(id, "Model");
            match edges.as_slice() {
                [] => {}
                [parent] => {
                    parents.insert(id, *parent);
                }
                _ => return Err(invalid("multiple model parents")),
            }
        }
        for (&id, node) in &models {
            let mut ancestor = id;
            for _ in 0..128 {
                let Some(&parent) = parents.get(&ancestor) else {
                    break;
                };
                ancestor = parent;
            }
            if parents.contains_key(&ancestor) {
                return Err(invalid("cyclic or excessive hierarchy"));
            }
            let parent = parents
                .get(&id)
                .and_then(|id| models.get(id))
                .unwrap_or(&scene);
            parent.add(node);
        }
        scene.update_matrix_world(true);
        for (mesh, skeleton) in bindings {
            let bind = mesh.borrow().matrix_world;
            SkinnedMesh::bind(&mesh, Rc::new(RefCell::new(skeleton)), Some(bind));
        }
        Ok(Fbx {
            scene,
            animations: self.animations()?,
        })
    }
}
