//! Local-space triangle sculpting for an untransformed mesh, as in
//! webgpu_sculpt. Positions are welded before building one-rings. Split and
//! collapse batches use disjoint neighborhoods to avoid transient cracks.
use std::collections::{HashMap, HashSet};
use three_rs::core::BufferAttribute;
use three_rs::math::{Box3, Ray};

const PATCH_FACES: usize = 128;
use three_rs::{BufferGeometry, Vector3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Clay,
    Brush,
    Inflate,
    Smooth,
    Flatten,
    Pinch,
    Crease,
    Drag,
    Scale,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub point: Vector3,
    pub normal: Vector3,
    pub radius: f64,
    pub direction: Vector3,
}

pub struct Sculptor {
    pub tool: Tool,
    pub size: f64,
    pub strength: f64,
    pub negative: bool,
    pub detail: f64,
    pub positions: Vec<Vector3>,
    pub normals: Vec<Vector3>,
    pub faces: Vec<[usize; 3]>,
    rings: Vec<Vec<usize>>,
    bounds: Vec<Box3>,
    pub(super) topology: u64,
}

fn delta(mut a: Vector3, b: Vector3) -> Vector3 {
    a.sub(&b);
    a
}
fn round(v: Vector3) -> Vector3 {
    Vector3::new(v.x as f32 as f64, v.y as f32 as f64, v.z as f32 as f64)
}
fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}
fn edges([a, b, c]: [usize; 3]) -> [(usize, usize, usize); 3] {
    [(a, b, c), (b, c, a), (c, a, b)]
}

impl Sculptor {
    pub fn new(source: &BufferGeometry) -> Self {
        let mut positions = Vec::new();
        let mut map = HashMap::new();
        // The sphere has duplicated corners on its UV seams. This page
        // sculpts an untextured unit sphere; drop UVs and weld on position.
        let attr = source.get_attribute("position").unwrap();
        let indices: Vec<usize> = (0..attr.count())
            .map(|i| {
                let p = Vector3::new(attr.get_x(i), attr.get_y(i), attr.get_z(i));
                let key = p.to_array().map(|v| (v * 5_000_000.).round() as i32);
                *map.entry(key).or_insert_with(|| {
                    positions.push(p);
                    positions.len() - 1
                })
            })
            .collect();
        let faces = indices.as_chunks::<3>().0.to_vec();
        let mut s = Self {
            tool: Tool::Clay,
            size: 50.,
            strength: 0.5,
            negative: false,
            detail: 0.75,
            positions,
            faces,
            normals: Vec::new(),
            rings: Vec::new(),
            bounds: Vec::new(),
            topology: 0,
        };
        s.rebuild();
        s
    }
    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.negative = matches!(tool, Tool::Flatten | Tool::Crease);
        self.size = match tool {
            Tool::Crease => 25.,
            Tool::Drag => 150.,
            _ => 50.,
        };
        self.strength = match tool {
            Tool::Inflate => 0.3,
            Tool::Smooth | Tool::Flatten | Tool::Pinch | Tool::Crease => 0.75,
            _ => 0.5,
        };
    }

    fn rebuild(&mut self) {
        self.topology += 1;
        self.rings.resize_with(self.positions.len(), Vec::new);
        for ring in &mut self.rings {
            ring.clear();
        }
        for &[a, b, c] in &self.faces {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                if !self.rings[x].contains(&y) {
                    self.rings[x].push(y);
                    self.rings[y].push(x);
                }
            }
        }
        self.update_normals();
    }
    fn update_normals(&mut self) {
        // The initial triangles follow the sphere's spatial order. Keep
        // bounds in these same blocks so picking skips distant regions
        // without changing which triangle wins a tie on a shared edge.
        self.bounds.clear();
        for patch in self.faces.chunks(PATCH_FACES) {
            let mut bounds = Box3::default();
            for &i in patch.iter().flatten() {
                bounds.expand_by_point(&self.positions[i]);
            }
            self.bounds.push(bounds);
        }
        self.normals.clear();
        self.normals.resize(self.positions.len(), Vector3::ZERO);
        for &[a, b, c] in &self.faces {
            let v = self.positions[a];
            let n = round(delta(self.positions[b], v).crossed(&delta(self.positions[c], v)));
            for i in [a, b, c] {
                self.normals[i].add(&n);
            }
        }
        for (n, ring) in self.normals.iter_mut().zip(&self.rings) {
            n.divide_scalar(ring.len().max(1) as f64);
            *n = round(*n);
        }
    }

    pub fn geometry(&self) -> BufferGeometry {
        let mut g = BufferGeometry::new();
        g.set_from_points(&self.positions);
        let normals: Vec<f32> = self
            .normals
            .iter()
            .flat_map(|n| n.normalized().to_array().map(|x| x as f32))
            .collect();
        g.set_attribute("normal", BufferAttribute::new(normals, 3));
        g.set_index(
            &self
                .faces
                .iter()
                .flatten()
                .map(|&i| i as u32)
                .collect::<Vec<_>>(),
        );
        g
    }
    pub fn pick(&self, ray: &Ray, radius: f64) -> Option<Hit> {
        let mut best = f64::INFINITY;
        let mut hit = None;
        let candidates = self
            .faces
            .chunks(PATCH_FACES)
            .zip(&self.bounds)
            .filter(|(_, bounds)| ray.intersects_box(bounds))
            .flat_map(|(patch, _)| patch);
        for &face in candidates {
            let [a, b, c] = face.map(|i| self.positions[i]);
            let Some(point) = ray.intersect_triangle(&a, &b, &c, false) else {
                continue;
            };
            let d = point.distance_to_squared(&ray.origin);
            if d >= best {
                continue;
            }
            best = d;
            let mut n = Vector3::ZERO;
            for i in face {
                let w = self.positions[i].distance_to(&point);
                if w == 0. {
                    n = self.normals[i];
                    break;
                }
                n.add_scaled_vector(&self.normals[i], 1. / w);
            }
            hit = Some(Hit {
                point,
                normal: n.normalized(),
                radius,
                direction: ray.direction,
            });
        }
        hit
    }

    fn split(&mut self, selected: &[(usize, usize)]) {
        let mut mids = HashMap::new();
        for &(a, b) in selected {
            let (pa, pb) = (self.positions[a], self.positions[b]);
            let (na, nb) = (self.normals[a].normalized(), self.normals[b].normalized());
            let angle = na.dot(&nb).clamp(-1., 1.).acos();
            let sign = if delta(pa, pb).dot(&delta(na, nb)) < 0. {
                -1.
            } else {
                1.
            };
            let mut n = self.normals[a];
            n.add(&self.normals[b]).normalize();
            let mut p = pa;
            p.lerp(&pb, 0.5)
                .add_scaled_vector(&n, sign * angle * 0.12 * pa.distance_to(&pb));
            mids.insert(edge(a, b), self.positions.len());
            self.positions.push(round(p));
        }
        for i in 0..self.faces.len() {
            for (a, b, c) in edges(self.faces[i]) {
                if let Some(&m) = mids.get(&edge(a, b)) {
                    self.faces[i] = [a, m, c];
                    self.faces.push([m, b, c]);
                    break;
                }
            }
        }
        self.rebuild();
    }

    fn collapse(&mut self, selected: &[(usize, usize)]) {
        let mut remap: Vec<_> = (0..self.positions.len()).collect();
        for &(a, b) in selected {
            let mut n = self.normals[a];
            n.add(&self.normals[b]).normalize();
            let mut ring = self.rings[a].clone();
            ring.extend(&self.rings[b]);
            ring.sort_unstable();
            ring.dedup();
            ring.retain(|&i| i != a && i != b);
            let mut center = Vector3::ZERO;
            for &i in &ring {
                center.add(&self.positions[i]);
            }
            center.divide_scalar(ring.len() as f64);
            let offset = n.dot(&delta(center, self.positions[a]));
            center.add_scaled_vector(&n, -offset);
            self.positions[a] = round(center);
            remap[b] = a;
        }
        let mut next = 0;
        for i in 0..self.positions.len() {
            if remap[i] == i {
                self.positions[next] = self.positions[i];
                remap[i] = next;
                next += 1;
            } else {
                // Edge endpoints are always in ascending order.
                remap[i] = remap[remap[i]];
            }
        }
        self.positions.truncate(next);
        self.faces.retain_mut(|f| {
            *f = f.map(|i| remap[i]);
            let [a, b, c] = *f;
            a != b && b != c && a != c
        });
        self.rebuild();
    }

    fn remesh(&mut self, hit: &Hit) {
        let radius2 = hit.radius * hit.radius;
        let high = radius2 * (1.1 - self.detail.clamp(0., 1.)) * 0.2;
        let low = high / 2.05_f64.powi(2);
        // Multiple split waves fill the brush footprint. The hysteresis
        // between split and collapse thresholds avoids oscillation.
        for _ in 0..8 {
            let mut splits = Vec::new();
            let mut short = Vec::new();
            let mut busy = HashSet::new();
            for (i, p) in self.positions.iter().enumerate() {
                if p.distance_to_squared(&hit.point) >= radius2 {
                    continue;
                }
                for &j in &self.rings[i] {
                    let d = p.distance_to_squared(&self.positions[j]);
                    if d > high && !busy.contains(&i) && !busy.contains(&j) {
                        busy.extend([i, j]);
                        splits.push(edge(i, j));
                    } else if d < low && i < j {
                        short.push((i, j));
                    }
                }
            }
            if !splits.is_empty() {
                self.split(&splits);
                continue;
            }
            let mut collapses = Vec::new();
            for (a, b) in short {
                let ra = &self.rings[a];
                let rb = &self.rings[b];
                if busy.contains(&a) || busy.contains(&b) || ra.len() <= 3 || rb.len() <= 3 {
                    continue;
                }
                // Link condition on the closed triangular surface. Both
                // endpoints must have exactly the two opposite neighbors.
                if ra.iter().filter(|i| rb.contains(i)).count() != 2 {
                    continue;
                }
                busy.extend([a, b]);
                busy.extend(ra.iter().copied());
                busy.extend(rb.iter().copied());
                collapses.push((a, b));
            }
            if !collapses.is_empty() {
                self.collapse(&collapses);
            }
            break;
        }
    }

    pub fn stamp(&mut self, hit: Hit, drag: Vector3, scale: f64) {
        if !hit.radius.is_finite() || hit.radius <= 0. {
            return;
        }
        if self.detail > 0. && self.tool != Tool::Smooth {
            self.remesh(&hit);
        }
        let sign = if self.negative { -1. } else { 1. };
        let strength = self.strength.clamp(0., 1.);
        let mut plane = Vector3::ZERO;
        let mut normal = Vector3::ZERO;
        let mut count = 0;
        let inside = |p: &Vector3| p.distance_to_squared(&hit.point) < hit.radius * hit.radius;
        let picked: Vec<_> = self
            .positions
            .iter()
            .enumerate()
            .filter(|(_, p)| inside(p))
            .map(|(i, _)| i)
            .collect();
        if matches!(self.tool, Tool::Clay | Tool::Flatten) {
            for &i in &picked {
                if self.normals[i].dot(&hit.direction) <= 0. {
                    plane.add(&self.positions[i]);
                    normal.add(&self.normals[i]);
                    count += 1;
                }
            }
            if count == 0 || normal.length_sq() == 0. {
                return;
            }
            normal.normalize();
            plane.divide_scalar(count as f64);
            if self.tool == Tool::Clay {
                plane.add_scaled_vector(&normal, sign * hit.radius * 0.1);
            }
        }
        let mut updates = Vec::with_capacity(picked.len());
        for i in picked {
            let mut p = self.positions[i];
            let to_center = delta(hit.point, p);
            let d = to_center.length() / hit.radius;
            let fall = 3. * d.powi(4) - 4. * d.powi(3) + 1.;
            let amount = sign * fall * strength * hit.radius * 0.1;
            match self.tool {
                Tool::Clay | Tool::Flatten => {
                    let dist = delta(p, plane).dot(&normal);
                    if dist * sign <= 0. {
                        p.add_scaled_vector(&normal, -fall * dist * strength);
                    }
                }
                Tool::Brush => {
                    p.add_scaled_vector(&hit.normal, amount);
                }
                Tool::Inflate => {
                    p.add_scaled_vector(&self.normals[i].normalized(), amount);
                }
                Tool::Smooth => {
                    let mut center = Vector3::ZERO;
                    for &j in &self.rings[i] {
                        center.add(&self.positions[j]);
                    }
                    center.divide_scalar(self.rings[i].len() as f64);
                    p.lerp(&round(center), strength);
                }
                Tool::Pinch => {
                    p.add_scaled_vector(&to_center, sign * fall * strength * 0.05);
                }
                Tool::Crease => {
                    p.add_scaled_vector(&to_center, fall * strength * 0.07);
                    p.add_scaled_vector(
                        &hit.normal,
                        sign * fall.powi(5) * strength * 0.07 * hit.radius,
                    );
                }
                Tool::Drag => {
                    p.add_scaled_vector(&drag, fall);
                }
                Tool::Scale => {
                    p.add_scaled_vector(&to_center, -0.01 * scale * fall);
                }
            }
            updates.push((i, round(p)));
        }
        for (i, p) in updates {
            self.positions[i] = p;
        }
        self.update_normals();
    }
}

impl Sculptor {
    /// Store the live triangle mesh, normalized vertex normals and the
    /// page's PBR material in a self-contained glTF 2 binary.
    pub fn export_glb(&self, material: &three_rs::MeshStandardNodeMaterial) -> Vec<u8> {
        let n = self.positions.len();
        let count = self.faces.len() * 3;
        let mut binary = Vec::with_capacity(24 * n + 4 * count);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &self.positions {
            for (k, x) in p.to_array().into_iter().enumerate() {
                min[k] = min[k].min(x as f32);
                max[k] = max[k].max(x as f32);
                binary.extend((x as f32).to_le_bytes());
            }
        }
        for normal in &self.normals {
            for x in normal.normalized().to_array() {
                binary.extend((x as f32).to_le_bytes());
            }
        }
        for &i in self.faces.iter().flatten() {
            binary.extend((i as u32).to_le_bytes());
        }
        let [r, g, b] = material.color.to_array();
        let doc = serde_json::json!({
            "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1},"indices":2,"material":0}]}],
            "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[r,g,b,1.],"roughnessFactor":material.roughness,"metallicFactor":material.metalness}}],
            "buffers":[{"byteLength":binary.len()}],
            "bufferViews":[
                {"buffer":0,"byteOffset":0,"byteLength":12*n,"target":34962},
                {"buffer":0,"byteOffset":12*n,"byteLength":12*n,"target":34962},
                {"buffer":0,"byteOffset":24*n,"byteLength":4*count,"target":34963}
            ],
            "accessors":[
                {"bufferView":0,"componentType":5126,"count":n,"type":"VEC3","min":min,"max":max},
                {"bufferView":1,"componentType":5126,"count":n,"type":"VEC3"},
                {"bufferView":2,"componentType":5125,"count":count,"type":"SCALAR"}
            ]
        });
        let mut json = serde_json::to_vec(&doc).unwrap();
        json.resize(json.len().next_multiple_of(4), b' ');
        let size = 28 + json.len() + binary.len();
        let mut glb = Vec::with_capacity(size);
        glb.extend(b"glTF");
        glb.extend(2u32.to_le_bytes());
        glb.extend((size as u32).to_le_bytes());
        for (tag, chunk) in [(b"JSON", json), (b"BIN\0", binary)] {
            glb.extend((chunk.len() as u32).to_le_bytes());
            glb.extend(tag);
            glb.extend(chunk);
        }
        glb
    }
}
