//! ObjectLoader for a single serialized Mesh with BufferGeometry, Phong
//! materials and local 2D textures. UUIDs resolve within each resource table.
//! The scene graph uses its own runtime identities and material labels.

use super::{BufferGeometryLoader, TextureLoader};
use crate::core::{BufferGeometry, ObjectRef};
use crate::materials::{DepthFunc, MeshPhongNodeMaterial, Side};
use crate::math::{Color, ColorSpace, EulerOrder, Matrix4};
use crate::objects::Mesh;
use crate::textures::{MinFilter, Texture, TextureFilter, Wrapping};
use crate::Error;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Component, Path};
use std::rc::Rc;

fn invalid(reason: impl Into<String>) -> Error {
    Error::Object {
        reason: reason.into(),
    }
}

fn string<'a>(v: &'a Value, field: &str) -> Result<&'a str, Error> {
    v[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid(format!("missing or invalid {field}")))
}

fn integer(v: &Value, field: &str, default: u32) -> Result<u32, Error> {
    match v.get(field) {
        Some(n) => n
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or_else(|| invalid(format!("invalid {field}"))),
        None => Ok(default),
    }
}

fn number(v: &Value, field: &str, default: f64) -> Result<f64, Error> {
    match v.get(field) {
        Some(n) => n
            .as_f64()
            .ok_or_else(|| invalid(format!("invalid {field}"))),
        None => Ok(default),
    }
}

fn flag(v: &Value, field: &str, default: bool) -> Result<bool, Error> {
    match v.get(field) {
        Some(b) => b
            .as_bool()
            .ok_or_else(|| invalid(format!("invalid {field}"))),
        None => Ok(default),
    }
}

fn array<'a>(v: &'a Value, field: &str) -> Result<&'a [Value], Error> {
    match v.get(field) {
        None => Ok(&[]),
        Some(a) => a
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| invalid(format!("invalid {field}"))),
    }
}

fn numbers<const N: usize>(v: &Value, field: &str, default: [f64; N]) -> Result<[f64; N], Error> {
    if v.get(field).is_none() {
        return Ok(default);
    }
    numeric_array(array(v, field)?, field)
}

fn numeric_array<const N: usize>(values: &[Value], field: &str) -> Result<[f64; N], Error> {
    if values.len() != N {
        return Err(invalid(format!("{field} must have {N} numbers")));
    }
    let mut result = [0.; N];
    for (n, value) in result.iter_mut().zip(values) {
        *n = value
            .as_f64()
            .ok_or_else(|| invalid(format!("invalid {field}")))?;
    }
    Ok(result)
}

fn resources<T>(
    json: &Value,
    field: &str,
    mut parse: impl FnMut(&Value) -> Result<T, Error>,
) -> Result<HashMap<String, T>, Error> {
    let mut result = HashMap::new();
    for row in array(json, field)? {
        let uuid = string(row, "uuid")?;
        if result.contains_key(uuid) {
            return Err(invalid(format!("duplicate {field} UUID {uuid}")));
        }
        result.insert(uuid.to_owned(), parse(row)?);
    }
    Ok(result)
}

fn lookup<'a, T>(items: &'a HashMap<String, T>, field: &str, id: &Value) -> Result<&'a T, Error> {
    let key = id
        .as_str()
        .ok_or_else(|| invalid(format!("expected {field} UUID")))?;
    items
        .get(key)
        .ok_or_else(|| invalid(format!("unknown {field} UUID {key}")))
}

/// Read Three.js Object JSON from a file or a value. This subset accepts a
/// root Mesh, a single material or a material array, and a local image table.
/// Nested objects and procedural geometries return an error.
#[derive(Default)]
pub struct ObjectLoader;

impl ObjectLoader {
    /// An independent stateless loader.
    pub fn new() -> Self {
        Self
    }

    /// Read JSON and resolve local images relative to the containing folder.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<ObjectRef, Error> {
        let path = path.as_ref();
        let text = crate::io::read_to_string(path)?;
        let json = serde_json::from_str(&text).map_err(|source| Error::Json {
            path: Some(path.to_owned()),
            source,
        })?;
        self.parse(&json, path.parent().unwrap_or(Path::new("")))
    }

    /// Load an object from parsed JSON and its image resource directory.
    pub fn parse(&self, json: &Value, resource_path: impl AsRef<Path>) -> Result<ObjectRef, Error> {
        let root = &json["object"];
        if string(root, "type")? != "Mesh" || !array(root, "children")?.is_empty() {
            return Err(invalid("expected a single Mesh"));
        }
        let geometries = resources(json, "geometries", |row| geometry(row).map(Rc::new))?;
        let geometry = lookup(&geometries, "geometry", &root["geometry"])?;
        let images = resources(json, "images", |row| {
            let url = string(row, "url")?;
            let path = Path::new(url);
            if url.contains([':', '\\'])
                || path
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
            {
                return Err(invalid(format!(
                    "expected a relative image path, got {url}"
                )));
            }
            TextureLoader::new().load(resource_path.as_ref().join(path))
        })?;
        let textures = resources(json, "textures", |row| texture(row, &images))?;
        let materials = resources(json, "materials", |row| {
            MaterialLoader::new().parse(row, &textures)
        })?;
        let material = |id: &Value| lookup(&materials, "material", id).cloned();
        let object = if let Some(ids) = root["material"].as_array() {
            let list = ids.iter().map(material).collect::<Result<Vec<_>, _>>()?;
            if list.is_empty()
                || geometry
                    .groups
                    .iter()
                    .any(|g| g.material_index >= list.len())
            {
                return Err(invalid(
                    "group material index is outside the material array",
                ));
            }
            Mesh::with_materials(geometry.clone(), list)
        } else {
            Mesh::new(geometry.clone(), material(&root["material"])?)
        };
        let mut node = object.borrow_mut();
        node.name = root["name"].as_str().unwrap_or_default().to_owned();
        node.layers.mask = integer(root, "layers", 1)?;
        node.visible = flag(root, "visible", true)?;
        node.cast_shadow = flag(root, "castShadow", false)?;
        node.receive_shadow = flag(root, "receiveShadow", false)?;
        node.frustum_culled = flag(root, "frustumCulled", true)?;
        node.render_order = number(root, "renderOrder", 0.)?;
        if let Some(user_data) = root.get("userData") {
            node.user_data = user_data
                .as_object()
                .ok_or_else(|| invalid("expected userData object"))?
                .clone();
        }
        let [x, y, z] = numbers(root, "up", [0., 1., 0.])?;
        node.up.set(x, y, z);
        if root.get("matrix").is_some() {
            node.matrix_auto_update = flag(root, "matrixAutoUpdate", true)?;
            let mut matrix = Matrix4::identity();
            matrix.from_array(&numbers(root, "matrix", [0.; 16])?, 0);
            if node.matrix_auto_update {
                node.apply_matrix4(&matrix);
            } else {
                node.matrix = matrix;
            }
        } else {
            let [x, y, z] = numbers(root, "position", [0.; 3])?;
            node.position.set(x, y, z);
            let [x, y, z] = numbers(root, "scale", [1.; 3])?;
            node.scale.set(x, y, z);
            // ObjectLoader reads rotation before quaternion. When both
            // are present the quaternion wins but retains the Euler order.
            if root.get("rotation").is_some() {
                let rotation = array(root, "rotation")?;
                let angles = if rotation.len() == 4 {
                    node.rotation.order = match rotation[3].as_str() {
                        Some("XYZ") => EulerOrder::XYZ,
                        Some("XZY") => EulerOrder::XZY,
                        Some("YXZ") => EulerOrder::YXZ,
                        Some("YZX") => EulerOrder::YZX,
                        Some("ZXY") => EulerOrder::ZXY,
                        Some("ZYX") => EulerOrder::ZYX,
                        _ => return Err(invalid("invalid Euler order")),
                    };
                    &rotation[..3]
                } else {
                    rotation
                };
                let [x, y, z] = numeric_array(angles, "rotation")?;
                node.set_rotation(x, y, z);
            }
            if root.get("quaternion").is_some() {
                let [x, y, z, w] = numbers(root, "quaternion", [0., 0., 0., 1.])?;
                node.quaternion.set(x, y, z, w);
                node.sync_rotation_from_quaternion();
            }
        }
        drop(node);
        Ok(object)
    }
}

fn geometry(row: &Value) -> Result<BufferGeometry, Error> {
    if string(row, "type")? != "BufferGeometry" {
        return Err(invalid("only BufferGeometry is supported"));
    }
    let data = &row["data"];
    let attrs = data["attributes"]
        .as_object()
        .ok_or_else(|| invalid("missing geometry attributes"))?;
    let vertices = array(&data["attributes"]["position"], "array")?.len() / 3;
    if vertices == 0 || data.get("morphAttributes").is_some() {
        return Err(invalid("expected nonempty static geometry"));
    }
    for (key, attr) in attrs {
        let size = integer(attr, "itemSize", 0)? as usize;
        let expected = match key.as_str() {
            "normal" | "position" => 3,
            "uv" | "uv1" | "uv2" | "uv3" => 2,
            _ => size,
        };
        if size != expected
            || !(1..=4).contains(&size)
            || string(attr, "type")? != "Float32Array"
            || flag(attr, "isInstancedBufferAttribute", false)?
            || flag(attr, "isInterleavedBufferAttribute", false)?
            || size.checked_mul(vertices) != Some(array(attr, "array")?.len())
        {
            return Err(invalid(format!(
                "inconsistent Float32Array attribute {key}"
            )));
        }
    }
    let mut count = vertices;
    if let Some(index) = data.get("index") {
        let indices = array(index, "array")?;
        let max = match string(index, "type")? {
            "Uint16Array" => u16::MAX as u64,
            "Uint32Array" => u32::MAX as u64,
            _ => return Err(invalid("invalid geometry index type")),
        };
        if indices
            .iter()
            .any(|n| !n.as_u64().is_some_and(|i| i <= max && i < vertices as u64))
        {
            return Err(invalid("geometry index out of bounds"));
        }
        count = indices.len();
    }
    let mut result = BufferGeometryLoader::new().parse(row)?;
    for group in array(data, "groups")? {
        let start = integer(group, "start", 0)? as usize;
        let len = integer(group, "count", 0)? as usize;
        if len == 0 || start.checked_add(len).is_none_or(|end| end > count) {
            return Err(invalid("geometry group out of bounds"));
        }
        result.add_group(start, len, integer(group, "materialIndex", 0)? as usize);
    }
    Ok(result)
}

fn texture(row: &Value, images: &HashMap<String, Texture>) -> Result<Texture, Error> {
    let image = lookup(images, "image", &row["image"])?;
    if integer(row, "mapping", 300)? != 300
        || integer(row, "format", 1023)? != 1023
        || integer(row, "type", 1009)? != 1009
    {
        return Err(invalid(
            "expected UVMapping with an unsigned byte RGBA image",
        ));
    }
    let channel = integer(row, "channel", 0)?;
    if channel > 1 {
        return Err(invalid(format!("unsupported texture channel {channel}")));
    }
    // One image may back several textures with distinct UV transforms.
    let texture = image.clone_texture();
    let wrap = |n| match n {
        1000. => Ok(Wrapping::Repeat),
        1001. => Ok(Wrapping::ClampToEdge),
        1002. => Ok(Wrapping::MirroredRepeat),
        _ => Err(invalid("invalid texture wrapping")),
    };
    let [s, t] = numbers(row, "wrap", [1001.; 2])?;
    texture.set_wrapping(wrap(s)?, wrap(t)?);
    let [x, y] = numbers(row, "repeat", [1.; 2])?;
    texture.set_repeat(x, y);
    let [x, y] = numbers(row, "offset", [0.; 2])?;
    texture.set_offset(x, y);
    let [x, y] = numbers(row, "center", [0.; 2])?;
    texture.set_center(x, y);
    texture.set_rotation(number(row, "rotation", 0.)?);
    texture.set_channel(channel as usize);
    texture.set_generate_mipmaps(flag(row, "generateMipmaps", true)?);
    texture.set_flip_y(flag(row, "flipY", true)?);
    texture.set_anisotropy(
        u16::try_from(integer(row, "anisotropy", 1)?).map_err(|_| invalid("invalid anisotropy"))?,
    );
    texture.set_min_filter(match integer(row, "minFilter", 1008)? {
        1003 => MinFilter::Nearest,
        1004 => MinFilter::NearestMipmapNearest,
        1005 => MinFilter::NearestMipmapLinear,
        1006 => MinFilter::Linear,
        1007 => MinFilter::LinearMipmapNearest,
        1008 => MinFilter::LinearMipmapLinear,
        _ => return Err(invalid("invalid minFilter")),
    });
    texture.set_mag_filter(match integer(row, "magFilter", 1006)? {
        1003 => TextureFilter::Nearest,
        1006 => TextureFilter::Linear,
        _ => return Err(invalid("invalid magFilter")),
    });
    texture.set_color_space(
        match row.get("colorSpace").and_then(Value::as_str).unwrap_or("") {
            "" => ColorSpace::NoColorSpace,
            "srgb" => ColorSpace::Srgb,
            "srgb-linear" => ColorSpace::LinearSrgb,
            _ => return Err(invalid("unsupported colorSpace")),
        },
    );
    Ok(texture)
}

/// The MeshPhongMaterial subset of three.js MaterialLoader.
#[derive(Default)]
pub struct MaterialLoader;

impl MaterialLoader {
    /// Construct a stateless material reader.
    pub fn new() -> Self {
        Self
    }

    /// Resolve texture UUIDs from the supplied table, preserving shared handles.
    pub fn parse(
        &self,
        row: &Value,
        textures: &HashMap<String, Texture>,
    ) -> Result<MeshPhongNodeMaterial, Error> {
        if string(row, "type")? != "MeshPhongMaterial" {
            return Err(invalid("only MeshPhongMaterial is supported"));
        }
        let map = |key: &str| {
            row.get(key)
                .map(|id| lookup(textures, key, id).cloned())
                .transpose()
        };
        let mut material =
            MeshPhongNodeMaterial::phong(Color::from_hex(integer(row, "color", 0xffffff)?));
        material.specular = Color::from_hex(integer(row, "specular", 0x111111)?);
        material.emissive = Color::from_hex(integer(row, "emissive", 0)?);
        material.shininess = number(row, "shininess", 30.)?;
        material.emissive_intensity = number(row, "emissiveIntensity", 1.)?;
        material.opacity = number(row, "opacity", 1.)?;
        material.transparent = flag(row, "transparent", false)?;
        material.flat_shading = flag(row, "flatShading", false)?;
        material.vertex_colors = flag(row, "vertexColors", false)?;
        material.fog = flag(row, "fog", true)?;
        material.alpha_test = number(row, "alphaTest", 0.)?;
        material.alpha_map = map("alphaMap")?;
        material.map = map("map")?;
        material.light_map = map("lightMap")?;
        material.light_map_intensity = number(row, "lightMapIntensity", 1.)?;
        material.bump_map = map("bumpMap")?;
        material.bump_scale = number(row, "bumpScale", 1.)?;
        material.displacement_map = map("displacementMap")?;
        material.displacement_scale = number(row, "displacementScale", 1.)?;
        material.displacement_bias = number(row, "displacementBias", 0.)?;
        material.specular_map = map("specularMap")?;
        material.emissive_map = map("emissiveMap")?;
        material.ao_map = map("aoMap")?;
        material.ao_map_intensity = number(row, "aoMapIntensity", 1.)?;
        material.normal_map = map("normalMap")?;
        let [x, y] = numbers(row, "normalScale", [1., 1.])?;
        material.normal_scale.set(x, y);
        material.depth_test = flag(row, "depthTest", true)?;
        material.depth_write = flag(row, "depthWrite", true)?;
        material.depth_func = match integer(row, "depthFunc", 3)? {
            0 => DepthFunc::Never,
            1 => DepthFunc::Always,
            2 => DepthFunc::Less,
            3 => DepthFunc::LessEqual,
            4 => DepthFunc::Equal,
            5 => DepthFunc::GreaterEqual,
            6 => DepthFunc::Greater,
            7 => DepthFunc::NotEqual,
            _ => return Err(invalid("invalid depthFunc")),
        };
        material.side = match integer(row, "side", 0)? {
            0 => Side::Front,
            1 => Side::Back,
            2 => Side::Double,
            _ => return Err(invalid("invalid side")),
        };
        Ok(material)
    }
}
