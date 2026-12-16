//! The CPU side of VXGISceneCollector. Sample each source triangle once at
//! its UV centroid before subdivision, so splitting preserves its material.
use crate::core::{BufferAttribute, BufferGeometry, Group, Layers, ObjectRef};
use crate::materials::{MaterialKind, MeshBasicNodeMaterial, Side};
use crate::math::{Box3, Color, ColorSpace, Matrix3, Matrix4, Vector2, Vector3};
use crate::textures::{Texture, Wrapping};
use std::collections::HashMap;

pub(super) type Triangle = [[f32; 4]; 5];

pub(super) struct Grid {
    pub min: [f32; 3],
    pub voxel: f32,
    pub size: [u32; 3],
    pub levels: u32,
    pub triangles: Vec<Triangle>,
}

fn meshes(root: &ObjectRef, mut f: impl FnMut(&crate::objects::Mesh, Matrix4)) {
    root.traverse_visible(&mut |node| {
        let object = node.borrow();
        if object.payload.is_batched_mesh() || !Layers::default().test(&object.layers) {
            return;
        }
        if let Some(mesh) = object.mesh() {
            if let Some(instanced) = object.payload.instanced_mesh() {
                for i in 0..instanced.count {
                    let mut world = object.matrix_world;
                    world.multiply(&instanced.matrix_at(i));
                    f(mesh, world);
                }
            } else {
                f(mesh, object.matrix_world);
            }
        }
    });
}

impl Grid {
    pub fn new(root: &ObjectRef, resolution: u32) -> Self {
        let mut bounds = Box3::default();
        meshes(root, |mesh, matrix| {
            if let Some(pos) = mesh.geometry.position() {
                for i in 0..pos.count() {
                    let mut point = pos.get_vector3(i);
                    point.apply_matrix4(&matrix);
                    assert!(
                        point.to_array().iter().all(|&v| (v as f32).is_finite()),
                        "VXGI requires finite world-space vertices"
                    );
                    bounds.expand_by_point(&point);
                }
            }
        });
        if bounds.is_empty() {
            bounds.min.set_scalar(-1.);
            bounds.max.set_scalar(1.);
        }
        let extent = bounds.get_size();
        let resolution = resolution.max(8);
        let voxel = extent.x.max(extent.y).max(extent.z) / resolution as f64;
        assert!(
            voxel as f32 > 0. && (voxel as f32).is_finite(),
            "VXGI requires finite, nonzero bounds"
        );
        let levels = (resolution.ilog2() - 2).min(8);
        let multiple = 1 << (levels - 1);
        // Pad by one voxel on either side. Every level must have whole
        // 2x2x2 children, even when the input is a flat mesh.
        let size = extent
            .to_array()
            .map(|x| ((x / voxel).ceil() as u32 + 2).next_multiple_of(multiple));
        let mut triangles = Vec::new();
        let mut samples = HashMap::new();
        meshes(root, |mesh, matrix| {
            let geometry = &mesh.geometry;
            let Some(position) = geometry.position() else {
                return;
            };
            let count = geometry
                .index
                .as_ref()
                .map_or_else(|| position.count(), |ix| ix.count());
            let full = [Group {
                start: 0,
                count,
                material_index: 0,
            }];
            let groups = if mesh.material.is_some() || geometry.groups.is_empty() {
                &full[..]
            } else {
                &geometry.groups
            };
            let range = geometry.draw_range;
            let limit = range
                .start
                .saturating_add(range.count.unwrap_or(count))
                .min(count);
            for group in groups {
                let Some(mat) = mesh
                    .material
                    .as_ref()
                    .or_else(|| mesh.materials.get(group.material_index))
                else {
                    continue;
                };
                if !mat.visible || (mat.transparent && mat.opacity < 0.1) {
                    continue;
                }
                let start = range.start.max(group.start);
                let end = limit.min(group.start.saturating_add(group.count));
                for i in (start..end.saturating_sub(2)).step_by(3) {
                    let ix = [i, i + 1, i + 2]
                        .map(|j| geometry.index.as_ref().map_or(j, |ix| ix.get_x(j)));
                    let vertices = ix.map(|v| *position.get_vector3(v).apply_matrix4(&matrix));
                    let mut edges = Box3::default();
                    for v in &vertices {
                        edges.expand_by_point(v);
                    }
                    if edges.min.distance_to_squared(&edges.max) < 1e-14 {
                        continue;
                    }
                    let Some(surface) = surface(mat, geometry, ix, &mut samples) else {
                        continue;
                    };
                    // 16 half-voxel edges per dispatch thread at most.
                    split(&mut triangles, vertices, surface, (8. * voxel).powi(2));
                }
            }
        });
        Self {
            min: bounds.min.to_array().map(|x| (x - voxel) as f32),
            voxel: voxel as f32,
            size,
            levels,
            triangles,
        }
    }
}

// For decoded glTF images the browser draws the image into a 64x64
// canvas. Chromium's mip reduction rounds each 2x2 level down, *before*
// premultiplication in the canvas. Averaging the full footprint at once
// changes the mask at triangle centroids near alphaTest.
fn image_pixels(data: &[u8], mut w: usize, mut h: usize) -> Vec<[u8; 4]> {
    let mut pixels = data.as_chunks::<4>().0.to_vec();
    while w >= 128 && h >= 128 {
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let i = 2 * (y * w + x);
                let a = pixels[i];
                let b = pixels[i + 1];
                let c = pixels[i + w];
                let d = pixels[i + w + 1];
                pixels[y * (w / 2) + x] = std::array::from_fn(|k| {
                    ((a[k] as u16 + b[k] as u16 + c[k] as u16 + d[k] as u16) / 4) as u8
                });
            }
        }
        w /= 2;
        h /= 2;
    }
    // For non-square and non-power-of-two images, sample the remaining
    // level by pixel centre. Most glTF maps reach 64x64 exactly.
    let mut canvas = Vec::with_capacity(64 * 64);
    for y in 0..64 {
        for x in 0..64 {
            let mut pixel = pixels[((2 * y + 1) * h / 128) * w + (2 * x + 1) * w / 128];
            let alpha = pixel[3] as u32;
            if alpha < 255 {
                for c in &mut pixel[..3] {
                    let channel = (*c as u32 * alpha + 127) / 255;
                    *c = ((channel * 255 + alpha / 2) / alpha.max(1)) as u8;
                }
            }
            canvas.push(pixel);
        }
    }
    canvas
}

struct Sampler {
    pixels: Vec<[u8; 4]>,
    size: [usize; 2],
    matrix: Matrix3,
    flip: bool,
    wrap: [Wrapping; 2],
    srgb: bool,
}

impl Sampler {
    fn new(map: &Texture) -> Option<Self> {
        let inner = map.borrow_mut_inner();
        let data = inner.data.as_deref()?;
        let (w, h) = (inner.width as usize, inner.height as usize);
        if w == 0 || h == 0 || data.len() != 4 * w * h {
            return None;
        }
        let (size, pixels) = if !inner.generate_mipmaps {
            ([w, h], data.as_chunks::<4>().0.to_vec())
        } else {
            ([64, 64], image_pixels(data, w, h))
        };
        Some(Self {
            pixels,
            size,
            matrix: inner.matrix,
            flip: inner.flip_y,
            wrap: [inner.wrap_s, inner.wrap_t],
            srgb: inner.color_space == ColorSpace::Srgb,
        })
    }
    fn sample(&self, uv: &BufferAttribute, ix: [usize; 3], color: &mut Color) -> f64 {
        let mut coord = Vector2::default();
        for i in ix {
            coord.x += uv.get_x(i);
            coord.y += uv.get_y(i);
        }
        coord.multiply_scalar(1. / 3.).apply_matrix3(&self.matrix);
        let pixel = |mut v: f64, n: usize| {
            if !(0.0..=1.0).contains(&v) {
                v = match self.wrap[n] {
                    Wrapping::Repeat => v - v.floor(),
                    Wrapping::MirroredRepeat => 1. - (1. - v.rem_euclid(2.)).abs(),
                    Wrapping::ClampToEdge => v.clamp(0., 1.),
                };
            }
            if n == 1 && self.flip {
                v = 1. - v;
            }
            ((v * self.size[n] as f64) as usize).min(self.size[n] - 1)
        };
        let [r, g, b, a] = self.pixels[pixel(coord.x, 0) + pixel(coord.y, 1) * self.size[0]];
        let mut tint = Color::new(r as f64 / 255., g as f64 / 255., b as f64 / 255.);
        if self.srgb {
            tint.convert_srgb_to_linear();
        }
        color.multiply(&tint);
        a as f64 / 255.
    }
}

fn surface(
    mat: &MeshBasicNodeMaterial,
    geom: &BufferGeometry,
    ix: [usize; 3],
    cache: &mut HashMap<usize, Option<Sampler>>,
) -> Option<[[f32; 4]; 2]> {
    let mut sample = |texture: &Option<Texture>, color: &mut Color| {
        let Some(map) = texture else { return 1. };
        let Some(sampler) = cache.entry(map.id()).or_insert_with(|| Sampler::new(map)) else {
            return 1.;
        };
        let uv = match map.channel() {
            0 => geom.uv(),
            n => geom.get_attribute(&format!("uv{n}")),
        };
        uv.map_or(1., |uv| sampler.sample(uv, ix, color))
    };
    let mut albedo = mat.color;
    let alpha = sample(&mat.map, &mut albedo) * if mat.transparent { mat.opacity } else { 1. };
    if alpha < mat.alpha_test.max(0.1) {
        return None;
    }
    let mut emission = mat.emissive;
    if mat.kind == MaterialKind::Basic {
        emission = albedo;
        albedo.set_scalar(0.);
    } else {
        emission.multiply_scalar(mat.emissive_intensity);
        sample(&mat.emissive_map, &mut emission);
    }
    let side = match mat.side {
        Side::Front => 0.,
        Side::Back => 1.,
        Side::Double => 2.,
    };
    let rgba = |c: Color, a| [c.r as f32, c.g as f32, c.b as f32, a];
    Some([rgba(albedo, side), rgba(emission, 0.)])
}

fn split(out: &mut Vec<Triangle>, vertices: [Vector3; 3], surface: [[f32; 4]; 2], max_sq: f64) {
    let [a, b, c] = vertices;
    let ab = a.distance_to_squared(&b);
    let bc = b.distance_to_squared(&c);
    let ca = c.distance_to_squared(&a);
    let longest = ab.max(bc).max(ca);
    if longest <= max_sq {
        let [a, b, c] = vertices.map(|p| [p.x as f32, p.y as f32, p.z as f32, 0.]);
        out.push([a, b, c, surface[0], surface[1]]);
        return;
    }
    // Preserve the upstream LIFO order when multiple faces touch a voxel.
    let mid = |a: Vector3, b: Vector3| {
        let mut m = a;
        m.add(&b).multiply_scalar(0.5);
        assert!(m != a && m != b, "VXGI mesh exceeds world-space precision");
        m
    };
    let pair = if ab == longest {
        let m = mid(a, b);
        [[m, b, c], [a, m, c]]
    } else if bc == longest {
        let m = mid(b, c);
        [[a, m, c], [a, b, m]]
    } else {
        let m = mid(c, a);
        [[m, b, c], [a, b, m]]
    };
    for triangle in pair {
        split(out, triangle, surface, max_sq);
    }
}

#[cfg(test)]
mod tests {
    use super::image_pixels;

    #[test]
    fn gltf_alpha_masks_round_at_each_mip_before_the_canvas_readback() {
        let mut data = vec![0; 256 * 256 * 4];
        for y in 0..4 {
            for x in 0..4 {
                let i = (y * 256 + x) * 4;
                // The 4x4 average is 128, but the 2x2 reductions give
                // 127, 127, 127, 128. This pixel must fail alphaTest=0.5.
                let a = 128 + u8::from(x >= 2 && y >= 2) - u8::from(x % 2 == 0 && y % 2 == 0);
                data[i..i + 4].copy_from_slice(&[255, 0, 0, a]);
            }
        }
        let result = image_pixels(&data, 256, 256);
        assert_eq!(result.len(), 64 * 64);
        assert_eq!(result[0], [255, 0, 0, 127]);
        assert_eq!(result[1], [0; 4]);
    }
}
