//! Port of `three.js/examples/jsm/loaders/PLYLoader.js` for ASCII and both
//! binary byte orders. Triangles and quads retain Three's corner ordering.
//! Face UVs and colours require a non-indexed mesh. Per-vertex attributes,
//! including custom attributes, expand with the same index list. Three attaches
//! custom attributes after expansion, which can leave their counts mismatched.
//!
//! The port has no Float64 GPU attribute. Doubles are read at full precision
//! and stored as Float32. Incomplete records, polygons beyond quads, and
//! invalid indices return errors rather than producing partial meshes.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::core::{ArrayKind, BufferAttribute, BufferGeometry, TypedArray};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

/// `PLYLoader` for Stanford polygon files and point clouds.
#[derive(Debug, Default, Clone)]
pub struct PlyLoader {
    names: HashMap<String, String>,
    custom: Vec<(String, Vec<String>)>,
}

impl PlyLoader {
    /// `new PLYLoader()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `setPropertyNameMapping`: rename source properties before resolving columns.
    pub fn set_property_name_mapping(&mut self, mapping: &[(&str, &str)]) -> &mut Self {
        self.names = mapping
            .iter()
            .map(|&(a, b)| (a.to_owned(), b.to_owned()))
            .collect();
        self
    }

    /// `setCustomPropertyNameMapping`: map scalar vertex columns to additional attributes.
    pub fn set_custom_property_name_mapping(&mut self, mapping: &[(&str, &[&str])]) -> &mut Self {
        self.custom = mapping
            .iter()
            .map(|&(name, cols)| {
                (
                    name.to_owned(),
                    cols.iter().map(|s| s.to_string()).collect(),
                )
            })
            .collect();
        self
    }

    /// Read a native file or preloaded web asset.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<BufferGeometry, Error> {
        self.parse(&crate::io::read(path.as_ref())?)
    }

    /// `PLYLoader.parse( arrayBuffer )`, including any comments and extra elements.
    pub fn parse(&self, data: &[u8]) -> Result<BufferGeometry, Error> {
        let (elements, mut input) = header(data, &self.names)?;
        let vertex_count = elements
            .iter()
            .find(|e| e.name == "vertex")
            .ok_or_else(|| invalid("missing vertex element"))?
            .count;
        let mut geometry = BufferGeometry::new();
        let mut indices = Vec::new();
        let mut corners = Vec::new();
        for element in elements {
            let mut columns = element.attributes(&self.custom)?;
            let mut row = vec![0.; element.properties.len()];
            for _ in 0..element.count {
                let mut face = Face::default();
                for (prop, value) in element.properties.iter().zip(&mut row) {
                    if let Some(count) = prop.count {
                        let n = input.read(count)?;
                        if n < 0.0 {
                            return Err(invalid("negative list length"));
                        }
                        if element.name == "face"
                            && matches!(prop.name, "vertex_index" | "vertex_indices" | "texcoord")
                        {
                            face.read_list(prop, n as usize, vertex_count, &mut input)?;
                        } else {
                            // Skip extra lists without allocating from file-supplied counts.
                            for _ in 0..n as usize {
                                input.read(prop.ty)?;
                            }
                        }
                    } else {
                        *value = input.read(prop.ty)?;
                    }
                }
                let order = if element.name == "face" {
                    face.order()?
                } else {
                    &[]
                };
                for &i in order {
                    indices.push(face.vertices[i]);
                }
                for column in &mut columns {
                    column.append(&row, &face, order)?;
                }
            }
            for column in columns {
                if element.name == "face" {
                    corners.push(column);
                } else {
                    column.install(&mut geometry);
                }
            }
        }
        if !input.exhausted() {
            return Err(invalid("unexpected trailing records"));
        }
        if !indices.is_empty() {
            geometry.set_index(&indices);
            if !corners.is_empty() {
                geometry = geometry.to_non_indexed();
                for column in corners {
                    column.install(&mut geometry);
                }
            }
        }
        geometry.compute_bounding_sphere();
        Ok(geometry)
    }
}

fn invalid(reason: &str) -> Error {
    Error::UnsupportedFormat {
        what: "PLY data",
        value: reason.into(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scalar {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Scalar {
    fn parse(name: &str) -> Result<Self, Error> {
        Ok(match name {
            "char" | "int8" => Self::I8,
            "uchar" | "uint8" => Self::U8,
            "short" | "int16" => Self::I16,
            "ushort" | "uint16" => Self::U16,
            "int" | "int32" => Self::I32,
            "uint" | "uint32" => Self::U32,
            "float" | "float32" => Self::F32,
            "double" | "float64" => Self::F64,
            _ => return Err(invalid("unknown scalar type")),
        })
    }

    fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    fn kind(self) -> ArrayKind {
        match self {
            Self::I8 => ArrayKind::I8,
            Self::U8 => ArrayKind::U8,
            Self::I16 => ArrayKind::I16,
            Self::U16 => ArrayKind::U16,
            Self::I32 => ArrayKind::I32,
            Self::U32 => ArrayKind::U32,
            Self::F32 | Self::F64 => ArrayKind::F32,
        }
    }
}

enum Input<'a> {
    Ascii(std::str::SplitWhitespace<'a>),
    Binary { body: &'a [u8], little: bool },
}

impl Input<'_> {
    fn read(&mut self, ty: Scalar) -> Result<f64, Error> {
        // parseFloat yields a double before the final typed-array conversion.
        let value = match self {
            Self::Ascii(tokens) => {
                let s = tokens
                    .next()
                    .ok_or_else(|| invalid("truncated ASCII record"))?;
                match ty {
                    Scalar::I8 => s.parse::<i8>().ok().map(f64::from),
                    Scalar::U8 => s.parse::<u8>().ok().map(f64::from),
                    Scalar::I16 => s.parse::<i16>().ok().map(f64::from),
                    Scalar::U16 => s.parse::<u16>().ok().map(f64::from),
                    Scalar::I32 => s.parse::<i32>().ok().map(f64::from),
                    Scalar::U32 => s.parse::<u32>().ok().map(f64::from),
                    Scalar::F32 | Scalar::F64 => s.parse::<f64>().ok(),
                }
                .ok_or_else(|| invalid("invalid ASCII number"))?
            }
            Self::Binary { body, little } => {
                macro_rules! read {
                    ($ty:ty) => {{
                        let (word, rest) = body
                            .split_first_chunk()
                            .ok_or_else(|| invalid("truncated binary record"))?;
                        *body = rest;
                        if *little {
                            <$ty>::from_le_bytes(*word)
                        } else {
                            <$ty>::from_be_bytes(*word)
                        }
                    }};
                }
                match ty {
                    Scalar::I8 => f64::from(read!(i8)),
                    Scalar::U8 => f64::from(read!(u8)),
                    Scalar::I16 => f64::from(read!(i16)),
                    Scalar::U16 => f64::from(read!(u16)),
                    Scalar::I32 => f64::from(read!(i32)),
                    Scalar::U32 => f64::from(read!(u32)),
                    Scalar::F32 => f64::from(read!(f32)),
                    Scalar::F64 => read!(f64),
                }
            }
        };
        if !value.is_finite() {
            return Err(invalid("non-finite value"));
        }
        Ok(value)
    }

    fn exhausted(&mut self) -> bool {
        match self {
            Self::Ascii(tokens) => tokens.next().is_none(),
            Self::Binary { body, .. } => body.is_empty(),
        }
    }
}

struct Property<'a> {
    name: &'a str,
    ty: Scalar,
    count: Option<Scalar>,
}
struct Element<'a> {
    name: &'a str,
    count: usize,
    properties: Vec<Property<'a>>,
}

fn header<'a>(
    mut data: &'a [u8],
    names: &'a HashMap<String, String>,
) -> Result<(Vec<Element<'a>>, Input<'a>), Error> {
    let newline = if data.starts_with(b"ply\r\n") || data.starts_with(b"ply\n") {
        b'\n'
    } else {
        b'\r'
    };
    let mut format = None;
    let mut elements: Vec<Element<'a>> = Vec::new();
    let mut seen = HashSet::new();
    let mut fields = HashSet::new();
    for line_no in 0.. {
        let end = data
            .iter()
            .position(|&b| b == newline)
            .ok_or_else(|| invalid("missing end_header"))?;
        let line = std::str::from_utf8(&data[..end]).map_err(|_| invalid("invalid header text"))?;
        data = &data[end + 1..];
        let words: Vec<_> = line.split_whitespace().collect();
        if line_no == 0 && words != ["ply"] {
            return Err(invalid("missing ply signature"));
        }
        match words.as_slice() {
            ["ply"] if line_no == 0 => {}
            [] | ["comment" | "obj_info", ..] => {}
            ["format", encoding, "1.0"] if format.is_none() => format = Some(*encoding),
            ["element", name, count] => {
                if !seen.insert(*name) {
                    return Err(invalid("duplicate element"));
                }
                fields.clear();
                elements.push(Element {
                    name,
                    count: count
                        .parse()
                        .map_err(|_| invalid("invalid element count"))?,
                    properties: Vec::new(),
                });
            }
            ["property", spec @ ..] => {
                let element = elements
                    .last_mut()
                    .ok_or_else(|| invalid("property without element"))?;
                let (count, ty, name) = match spec {
                    [ty, name] => (None, *ty, *name),
                    ["list", n, ty, name] => {
                        let count = Scalar::parse(n)?;
                        if count.is_float() {
                            return Err(invalid("non-integer list count"));
                        }
                        (Some(count), *ty, *name)
                    }
                    _ => return Err(invalid("invalid property")),
                };
                let name = names.get(name).map_or(name, String::as_str);
                if !fields.insert(name) {
                    return Err(invalid("duplicate property"));
                }
                element.properties.push(Property {
                    name,
                    ty: Scalar::parse(ty)?,
                    count,
                });
            }
            ["end_header"] => break,
            _ => return Err(invalid("invalid header directive")),
        }
    }
    if elements
        .iter()
        .any(|e| e.count > 0 && e.properties.is_empty())
    {
        return Err(invalid("empty element layout"));
    }
    let input = match format {
        Some("ascii") => Input::Ascii(
            std::str::from_utf8(data)
                .map_err(|_| invalid("invalid ASCII text"))?
                .split_whitespace(),
        ),
        Some("binary_little_endian") => Input::Binary {
            body: data,
            little: true,
        },
        Some("binary_big_endian") => Input::Binary {
            body: data,
            little: false,
        },
        _ => return Err(invalid("missing or unsupported format")),
    };
    Ok((elements, input))
}

#[derive(Default)]
struct Face {
    vertices: [u32; 4],
    count: usize,
    uv: [f64; 8],
    uv_count: usize,
}

impl Face {
    fn read_list(
        &mut self,
        prop: &Property<'_>,
        n: usize,
        vertex_count: usize,
        input: &mut Input<'_>,
    ) -> Result<(), Error> {
        if prop.name == "texcoord" {
            if n != 6 && n != 8 {
                return Err(invalid("expected six or eight UV components"));
            }
            for coord in &mut self.uv[..n] {
                *coord = input.read(prop.ty)?;
            }
            self.uv_count = n;
        } else {
            if self.count != 0 || !(3..=4).contains(&n) || prop.ty.is_float() {
                return Err(invalid("expected one list of triangle or quad indices"));
            }
            for index in &mut self.vertices[..n] {
                let v = input.read(prop.ty)?;
                if v < 0. || v >= vertex_count as f64 {
                    return Err(invalid("vertex index out of range"));
                }
                *index = v as u32;
            }
            self.count = n;
        }
        Ok(())
    }

    // The same corner order drives positions, texture coordinates and colours.
    fn order(&self) -> Result<&'static [usize], Error> {
        if self.uv_count != 0 && self.uv_count != 2 * self.count {
            return Err(invalid("face UV count does not match its corners"));
        }
        match self.count {
            3 => Ok(&[0, 1, 2]),
            4 => Ok(&[0, 1, 2, 0, 2, 3]),
            _ => Err(invalid("missing face vertex list")),
        }
    }
}

struct Attribute<'a> {
    name: &'a str,
    ty: Scalar,
    columns: Vec<usize>,
    values: Vec<f64>,
}

impl Element<'_> {
    fn attributes<'a>(
        &self,
        custom: &'a [(String, Vec<String>)],
    ) -> Result<Vec<Attribute<'a>>, Error> {
        let mut attrs = Vec::new();
        let mut add = |name: &'a str, aliases: &[&[&str]]| -> Result<(), Error> {
            // Match Three's alias priority, independently of file order.
            let columns: Option<Vec<_>> = aliases
                .iter()
                .map(|names| {
                    names
                        .iter()
                        .find_map(|&s| self.properties.iter().position(|p| p.name == s))
                })
                .collect();
            let Some(columns) = columns else {
                if name == "position" || !matches!(name, "normal" | "uv" | "color") {
                    return Err(invalid("missing vertex property"));
                }
                return Ok(());
            };
            if columns.is_empty() || columns.iter().any(|&i| self.properties[i].count.is_some()) {
                return Err(invalid("expected scalar vertex property"));
            }
            let mut ty = self.properties[columns[0]].ty;
            if !matches!(name, "position" | "normal" | "uv" | "color")
                && columns.iter().any(|&i| self.properties[i].ty != ty)
            {
                ty = Scalar::F32;
            }
            attrs.push(Attribute {
                name,
                ty,
                columns,
                values: Vec::new(),
            });
            Ok(())
        };
        if self.name == "vertex" {
            add(
                "position",
                &[
                    &["x", "px", "posx"],
                    &["y", "py", "posy"],
                    &["z", "pz", "posz"],
                ],
            )?;
            add(
                "normal",
                &[&["nx", "normalx"], &["ny", "normaly"], &["nz", "normalz"]],
            )?;
            add(
                "uv",
                &[
                    &["s", "u", "texture_u", "tx"],
                    &["t", "v", "texture_v", "ty"],
                ],
            )?;
        }
        if matches!(self.name, "vertex" | "face") {
            add(
                "color",
                &[
                    &["red", "diffuse_red", "r", "diffuse_r"],
                    &["green", "diffuse_green", "g", "diffuse_g"],
                    &["blue", "diffuse_blue", "b", "diffuse_b"],
                ],
            )?;
        }
        if self.name == "vertex" {
            let mut used = HashSet::new();
            for (name, props) in custom {
                if !used.insert(name)
                    || matches!(name.as_str(), "" | "position" | "normal" | "uv" | "color")
                    || !(1..=4).contains(&props.len())
                {
                    return Err(invalid("invalid custom attribute"));
                }
                let aliases: Vec<_> = props.iter().map(|s| [s.as_str()]).collect();
                add(
                    name,
                    &aliases.iter().map(|a| a.as_slice()).collect::<Vec<_>>(),
                )?;
            }
        } else if self.name == "face" {
            if let Some(uv) = self.properties.iter().find(|p| p.name == "texcoord") {
                if uv.count.is_none() {
                    return Err(invalid("expected UV list"));
                }
                attrs.push(Attribute {
                    name: "uv",
                    ty: uv.ty,
                    columns: Vec::new(),
                    values: Vec::new(),
                });
            }
        }
        Ok(attrs)
    }
}

impl Attribute<'_> {
    fn append(&mut self, row: &[f64], face: &Face, order: &[usize]) -> Result<(), Error> {
        let start = self.values.len();
        if self.columns.is_empty() {
            for &i in order {
                self.values.extend_from_slice(&face.uv[2 * i..2 * i + 2]);
            }
        } else if self.name == "color" {
            let scale = match self.ty {
                Scalar::U16 => 1.0 / 65535.,
                Scalar::F32 | Scalar::F64 => 1.,
                _ => 1.0 / 255.,
            };
            let mut color = Color::default();
            color.set_rgb(
                row[self.columns[0]] * scale,
                row[self.columns[1]] * scale,
                row[self.columns[2]] * scale,
                ColorSpace::Srgb,
            );
            let rgb = [color.r, color.g, color.b].map(|v| {
                let value = v * (1. / scale);
                // Vertex integers use Math.round. Face integers truncate in their typed array.
                if order.is_empty() && !self.ty.is_float() {
                    (value + 0.5).floor()
                } else {
                    value
                }
            });
            for _ in 0..order.len().max(1) {
                self.values.extend_from_slice(&rgb);
            }
        } else {
            self.values.extend(self.columns.iter().map(|&i| row[i]));
        }
        if self.values[start..]
            .iter()
            .any(|v| !(*v as f32).is_finite())
        {
            return Err(invalid("attribute outside Float32 range"));
        }
        Ok(())
    }

    fn install(self, geometry: &mut BufferGeometry) {
        if self.values.is_empty() && self.name != "position" {
            return;
        }
        let size = if self.columns.is_empty() {
            2
        } else {
            self.columns.len()
        };
        let normalized = self.name == "color" && !self.ty.is_float();
        geometry.set_attribute(
            self.name,
            BufferAttribute::from_typed(
                TypedArray::from_f64(self.ty.kind(), &self.values),
                size,
                normalized,
            ),
        );
    }
}
