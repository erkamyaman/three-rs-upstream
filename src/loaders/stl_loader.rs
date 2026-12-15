//! Port of `three.js/examples/jsm/loaders/STLLoader.js`.
//!
//! The loader is synchronous, like `ObjLoader`. ASCII facets must each supply
//! one normal and three vertices. Three.js logs malformed faces and can reuse
//! the previous face's normal. Here a malformed solid or a non-finite coordinate
//! returns an error instead of passing corrupt triangles on to the renderer.

use std::path::Path;

use crate::core::{BufferAttribute, BufferGeometry};
use crate::error::Error;
use crate::math::{Color, ColorSpace};

const HEADER: usize = 84; // 80 bytes of text followed by the little-endian face count.
const FACE: usize = 50; // Normal, three vertices and the 16-bit attribute.

/// `STLLoader.parse()` result. Keep STL-specific fields off the shared geometry type.
#[derive(Debug, Clone, Default)]
pub struct Stl {
    /// Non-indexed triangles with per-vertex normals and optional linear RGB.
    pub geometry: BufferGeometry,
    /// `geometry.userData.groupNames`, in ASCII solid order, including empty groups.
    pub group_names: Vec<String>,
    /// `geometry.alpha` from a binary Magics header. Zero is a valid opacity.
    pub alpha: Option<f64>,
}

impl Stl {
    /// `geometry.hasColors` is true for files containing a Magics colour header.
    pub fn has_colors(&self) -> bool {
        self.alpha.is_some()
    }

    fn set_triangles(&mut self, positions: Vec<f32>, normals: Vec<f32>) {
        self.geometry
            .set_attribute("position", BufferAttribute::new(positions, 3));
        self.geometry
            .set_attribute("normal", BufferAttribute::new(normals, 3));
    }
}

/// `STLLoader` for binary and UTF-8 ASCII STL files.
#[derive(Debug, Clone, Default)]
pub struct StlLoader;

impl StlLoader {
    /// `new STLLoader()`.
    pub fn new() -> Self {
        Self
    }

    /// Load through the same native or preloaded asset interface as the other loaders.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Stl, Error> {
        self.parse(&crate::io::read(path.as_ref())?)
    }

    /// `STLLoader.parse( arrayBuffer )`. An exact binary length wins even if
    /// the file header starts with `solid`. Three.js reads the count before
    /// testing for text, so inputs shorter than 84 bytes fail for both formats.
    pub fn parse(&self, data: &[u8]) -> Result<Stl, Error> {
        let (header, body) = data
            .split_at_checked(HEADER)
            .ok_or_else(|| invalid("short header"))?;
        let faces = u32::from_le_bytes([header[80], header[81], header[82], header[83]]) as usize;
        // Compare in u64 so even u32::MAX faces cannot wrap on wasm32.
        let bytes = faces as u64 * FACE as u64;
        if bytes != body.len() as u64 {
            if let Some(offset) = header[..9].windows(5).position(|w| w == b"solid") {
                let text =
                    std::str::from_utf8(&data[offset..]).map_err(|_| invalid("invalid UTF-8"))?;
                return parse_ascii(text);
            }
            if bytes > body.len() as u64 {
                return Err(invalid("truncated binary facets"));
            }
        }
        // As in three.js, ignore padding after the declared faces.
        parse_binary(&header[..80], &body[..bytes as usize])
    }
}

fn invalid(reason: &str) -> Error {
    Error::UnsupportedFormat {
        what: "STL data",
        value: reason.into(),
    }
}

fn parse_binary(header: &[u8], body: &[u8]) -> Result<Stl, Error> {
    // Three.js tests offsets 0..70 (exclusive) and uses the last match.
    let rgba = header
        .windows(10)
        .take(70)
        .rfind(|s| s.starts_with(b"COLOR="))
        .map(|s| [s[6], s[7], s[8], s[9]].map(|c| f64::from(c) / 255.0));
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut colors = Vec::new();
    let components = (body.len() / FACE) * 9;
    for buffer in [&mut positions, &mut normals, &mut colors]
        .into_iter()
        .take(if rgba.is_some() { 3 } else { 2 })
    {
        buffer
            .try_reserve_exact(components)
            .map_err(|_| invalid("binary mesh too large"))?;
    }
    for face in body.as_chunks::<FACE>().0 {
        let mut values = [0.0; 12];
        for (v, bytes) in values.iter_mut().zip(face.as_chunks::<4>().0) {
            *v = f32::from_le_bytes(*bytes);
            if !v.is_finite() {
                return Err(invalid("non-finite binary component"));
            }
        }
        positions.extend_from_slice(&values[3..]);
        let rgb = rgba.map(|[r, g, b, _]| {
            let packed = u16::from_le_bytes([face[48], face[49]]);
            let [r, g, b] = if packed & 0x8000 == 0 {
                [0, 5, 10].map(|shift| f64::from((packed >> shift) & 31u16) / 31.0)
            } else {
                [r, g, b]
            };
            let mut color = Color::default();
            color.set_rgb(r, g, b, ColorSpace::Srgb);
            [color.r as f32, color.g as f32, color.b as f32]
        });
        for _ in 0..3 {
            normals.extend_from_slice(&values[..3]);
            if let Some(rgb) = rgb {
                colors.extend_from_slice(&rgb);
            }
        }
    }
    let mut stl = Stl::default();
    stl.set_triangles(positions, normals);
    if let Some([_, _, _, alpha]) = rgba {
        stl.geometry
            .set_attribute("color", BufferAttribute::new(colors, 3));
        stl.alpha = Some(alpha);
    }
    Ok(stl)
}

fn vector<'a>(
    tokens: &mut impl Iterator<Item = &'a str>,
    keyword: &str,
) -> Result<[f32; 3], Error> {
    if tokens.next() != Some(keyword) {
        return Err(invalid(&format!("expected {keyword}")));
    }
    let mut xyz = [0.0; 3];
    for value in &mut xyz {
        // parseFloat first produces a double, then Float32BufferAttribute rounds it.
        *value = tokens
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .ok_or_else(|| invalid("invalid ASCII component"))?;
    }
    Ok(xyz)
}

fn parse_ascii(mut text: &str) -> Result<Stl, Error> {
    if text.contains('\0') {
        return Err(invalid("NUL in ASCII data"));
    }
    let mut stl = Stl::default();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    while !text.is_empty() {
        let solid = text
            .strip_prefix("solid")
            .ok_or_else(|| invalid("expected solid"))?;
        let (block, rest) = solid
            .split_once("endsolid")
            .ok_or_else(|| invalid("unclosed solid"))?;
        // Match /solid\s(.+)/, including whitespace after the first separator.
        let name = solid[..block.len() + "endsolid".len()]
            .strip_prefix(char::is_whitespace)
            .and_then(|s| s.split(['\r', '\n']).next())
            .unwrap_or("");
        let start = positions.len() / 3;
        // Three.js can also read compact solids with the first facet on the
        // same line as the name. Do not treat that line as an empty mesh.
        let (title, body) = block.split_once(['\r', '\n']).unwrap_or((block, ""));
        let body = title.find("facet normal").map_or(body, |i| &block[i..]);
        let mut tokens = body.split_whitespace().peekable();
        while let Some(token) = tokens.next() {
            if token != "facet" {
                return Err(invalid("expected facet"));
            }
            let normal = vector(&mut tokens, "normal")?;
            let outer = tokens.next_if_eq(&"outer").is_some();
            if outer && tokens.next() != Some("loop") {
                return Err(invalid("expected outer loop"));
            }
            for _ in 0..3 {
                positions.extend_from_slice(&vector(&mut tokens, "vertex")?);
                normals.extend_from_slice(&normal);
            }
            if outer && tokens.next() != Some("endloop") {
                return Err(invalid("expected endloop"));
            }
            if tokens.next() != Some("endfacet") {
                return Err(invalid("expected endfacet"));
            }
        }
        stl.geometry
            .add_group(start, positions.len() / 3 - start, stl.group_names.len());
        stl.group_names.push(name.to_owned());
        // Consume the optional closing name, which may itself contain "solid".
        text = rest
            .split_once(['\r', '\n'])
            .map_or("", |(_, tail)| tail.trim_start());
    }
    stl.set_triangles(positions, normals);
    Ok(stl)
}
