//! TerrainGenerator.js. Evaluate in double precision but keep both the
//! sampled field and each thermal erosion delta in float32, like Float32Array.
use super::{bind, bump};
use std::rc::Rc;
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::core::BufferAttribute;
use three_rs::math::math_utils::SeededRandom;
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::tsl::{
    block, camera_position, color, distance, float, if_then, mix, normal_world, position_world,
    saturation, smoothstep, to_var, uniform_value,
};
use three_rs::nodes::Type;
use three_rs::{BufferGeometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef};

pub const SIZE: f64 = 900.;
pub const SEGMENTS: usize = 512;
const N: usize = SEGMENTS + 1;
const CELL: f64 = SIZE / SEGMENTS as f64;

pub struct Terrain {
    heights: Vec<f32>,
    pub min: f64,
    pub max: f64,
}

fn terrain_height(seed: u32, erosion: f64, valley_bias: f64) -> impl Fn(f64, f64) -> f64 {
    let perlin = ImprovedNoise::new();
    let mut rng = SeededRandom::new(seed.max(1));
    let offset_x = rng.draw() * 256.;
    let offset_z = rng.draw() * 256.;
    let slice = rng.draw() * 256.;
    move |world_x, world_z| {
        let warp = |x: f64, z: f64, slice: f64| {
            let a = perlin.noise(x + offset_x, z + offset_z, slice);
            let b = perlin.noise(x * 1.97 + offset_x, z * 1.97 + offset_z, slice + 1.7);
            (a + 0.5 * b) / 1.5
        };
        let (x, z) = (world_x * 0.0065, world_z * 0.0065);
        let mut px = x + 0.35 * warp(x + 1.3, z + 7.2, slice + 40.);
        let mut pz = z + 0.35 * warp(x + 5.2, z + 1.3, slice + 70.);
        let (mut sum, mut dx, mut dz, mut freq, mut amp) = (0., 0., 0., 1., 1.);
        let epsilon = 0.004;
        for i in 0..5 {
            let zr = slice + (i as f64) * 1.7;
            let (bx, bz) = (px * freq + offset_x, pz * freq + offset_z);
            let n = perlin.noise(bx, bz, zr);
            dx += (perlin.noise(bx + epsilon, bz, zr) - n) / epsilon * freq;
            dz += (perlin.noise(bx, bz + epsilon, zr) - n) / epsilon * freq;
            sum += amp * n / (1. + erosion * (dx * dx + dz * dz));
            (px, pz) = (0.8 * px - 0.6 * pz, 0.6 * px + 0.8 * pz);
            freq *= 1.97;
            amp *= 0.5;
        }
        let height = ((sum * 0.5 + 0.5) * 1.1).min(1.).powf(valley_bias);
        (height - 0.15) * 150.
    }
}

fn erode(h: &mut [f32]) {
    let mut delta = vec![0_f32; N * N];
    for _ in 0..12 {
        delta.fill(0.);
        for z in 0..N {
            for x in 0..N {
                let i = z * N + x;
                // Clamp boundary samples to self for zero downhill flow.
                let neighbours = [
                    i - usize::from(x > 0),
                    i + usize::from(x < SEGMENTS),
                    i - N * usize::from(z > 0),
                    i + N * usize::from(z < SEGMENTS),
                ];
                let mut sum = 0.;
                let mut peak = 0_f64;
                let excess = neighbours.map(|j| {
                    let d = (h[i] as f64 - h[j] as f64 - CELL).max(0.);
                    sum += d;
                    peak = peak.max(d);
                    d
                });
                if sum == 0. {
                    continue;
                }
                let moved = 0.5 * peak;
                delta[i] = (delta[i] as f64 - moved) as f32;
                for (j, d) in neighbours.into_iter().zip(excess) {
                    if d > 0. {
                        delta[j] = (delta[j] as f64 + moved * d / sum) as f32;
                    }
                }
            }
        }
        for (v, d) in h.iter_mut().zip(&delta) {
            *v += *d;
        }
    }
}

fn coord(i: usize) -> f64 {
    i as f64 * CELL - 0.5 * SIZE
}

impl Terrain {
    pub fn new(seed: u32, erosion: f64, valley_bias: f64) -> Self {
        let height = terrain_height(seed, erosion, valley_bias);
        let mut heights: Vec<_> = (0..N * N)
            .map(|i| height(coord(i % N), coord(i / N)) as f32)
            .collect();
        erode(&mut heights);
        let min = heights.iter().copied().fold(f32::INFINITY, f32::min) as f64;
        let max = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max) as f64;
        Self { heights, min, max }
    }

    pub fn height(&self, x: f64, z: f64) -> f64 {
        let grid = |p: f64| {
            let f = ((p + SIZE * 0.5) / SIZE * SEGMENTS as f64).clamp(0., SEGMENTS as f64);
            let i = (f as usize).min(SEGMENTS - 1);
            (i, f - i as f64)
        };
        let (ix, tx) = grid(x);
        let (iz, tz) = grid(z);
        let i = iz * N + ix;
        let sample =
            |k: usize| self.heights[k] as f64 * (1. - tx) + self.heights[k + 1] as f64 * tx;
        sample(i) * (1. - tz) + sample(i + N) * tz
    }

    pub fn slope(&self, x: f64, z: f64) -> f64 {
        let hx = self.height(x + CELL, z) - self.height(x - CELL, z);
        let hz = self.height(x, z + CELL) - self.height(x, z - CELL);
        2. * CELL / (hx * hx + 4. * CELL * CELL + hz * hz).sqrt()
    }

    pub fn mesh(&self) -> ObjectRef {
        let mut positions = Vec::with_capacity(N * N * 3);
        let mut normals = Vec::with_capacity(N * N * 3);
        let mut indices = Vec::with_capacity(SEGMENTS * SEGMENTS * 6);
        let h = |x: usize, z: usize| self.heights[z * N + x] as f64;
        for z in 0..N {
            let (back, front) = (z.saturating_sub(1), (z + 1).min(SEGMENTS));
            for x in 0..N {
                let (left, right) = (x.saturating_sub(1), (x + 1).min(SEGMENTS));
                let nx = (h(left, z) - h(right, z)) / ((right - left) as f64 * CELL);
                let nz = (h(x, back) - h(x, front)) / ((front - back) as f64 * CELL);
                let length = (nx * nx + 1. + nz * nz).sqrt();
                positions.extend([coord(x) as f32, h(x, z) as f32, coord(z) as f32]);
                normals.extend([
                    (nx / length) as f32,
                    (1. / length) as f32,
                    (nz / length) as f32,
                ]);
                if z == SEGMENTS || x == SEGMENTS {
                    continue;
                }
                let a = (z * N + x) as u32;
                let b = a + 1;
                let c = a + N as u32;
                let d = c + 1;
                indices.extend(if (x + z) % 2 == 0 {
                    [a, c, b, b, c, d]
                } else {
                    [a, c, d, a, d, b]
                });
            }
        }
        let mut g = BufferGeometry::new();
        g.set_attribute("position", BufferAttribute::new(positions, 3));
        g.set_attribute("normal", BufferAttribute::new(normals, 3));
        g.set_index(&indices);
        let mesh = Mesh::new(Rc::new(g), material(self.min, self.max));
        mesh.borrow_mut().cast_shadow = true;
        mesh.borrow_mut().receive_shadow = true;
        mesh
    }
}

fn material(min: f64, max: f64) -> MeshStandardNodeMaterial {
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    let world = position_world();
    let distance = bind(distance(&world, camera_position()));
    let min = uniform_value(Type::F32, vec![min]);
    let max = uniform_value(Type::F32, vec![max]);
    let altitude = bind(world.y().sub(&min).div(max.sub(min)).clamp(0., 1.));
    let flat = bind(normal_world().y().clamp(0., 1.));
    let steep = bind(flat.one_minus());
    let noise = |scale| bind(mx_noise_float(world.xz().mul(scale), 1., 0.));
    let detail = noise(0.05);
    let grain = noise(0.18);
    let broad = noise(0.012);
    let band_a = world
        .y()
        .mul(0.5)
        .add(world.x().mul(0.08))
        .add(world.z().mul(0.05))
        .add(detail.mul(3.))
        .add(broad.mul(4.))
        .sin();
    let band_b = world.y().mul(1.4).add(grain.mul(2.)).sin();
    let strata = band_a.mul(0.6).add(band_b.mul(0.4)).mul(0.5).add(0.5);
    let lichen = smoothstep(0.45, 0.72, &grain)
        .mul(smoothstep(0.62, 0.32, &steep))
        .mul(smoothstep(0.66, 0.34, &altitude));
    let rock = bind(
        mix(color(0x716e68), color(0x6c7355), lichen.mul(0.45))
            .mul(strata.mul(0.36).add(0.8))
            .mul(grain.mul(0.18).add(1.)),
    );
    let dry = smoothstep(0.15, 0.75, &broad).mul(smoothstep(0.22, 0.5, &altitude));
    let mut surface = mix(color(0x6e7253), color(0x8a8550), dry);
    let forest = smoothstep(0.16, 0.34, &altitude)
        .mul(smoothstep(0.5, 0.72, &flat))
        .mul(0.75);
    surface = mix(surface, color(0x39402f), forest);
    surface = mix(
        surface,
        &rock,
        smoothstep(0.46, 0.64, altitude.add(detail.mul(0.06))),
    );
    surface = mix(surface, rock, smoothstep(0.34, 0.62, &steep));
    let scree = smoothstep(0.42, 0.7, &steep)
        .mul(smoothstep(0.35, 0.7, &flat))
        .mul(detail.mul(0.5).add(0.5));
    surface = mix(surface, color(0x837a6f), scree.mul(0.5));
    let snow = bind(
        smoothstep(
            0.56,
            0.78,
            altitude.add(detail.mul(0.08)).add(grain.mul(0.05)),
        )
        .mul(smoothstep(0.45, 0.75, &flat)),
    );
    let snow_color = mix(
        color(0xe9ecf0),
        color(0xccd6e2),
        smoothstep(0.2, 0.7, &grain).mul(0.6),
    );
    surface = mix(surface, snow_color, &snow);
    let cavity = smoothstep(0.24, 0.06, &altitude).mul(flat);
    surface = surface
        .mul(cavity.mul(0.32).one_minus())
        .mul(broad.mul(0.5).add(0.5).mul(0.3).add(0.84))
        .mul(grain.mul(0.5).add(0.5).mul(0.12).add(0.94));
    let aerial = bind(smoothstep(180., 820., &distance));
    surface = saturation(surface, aerial.one_minus().mul(0.5).add(0.5));
    material.color_node = Some(mix(surface, color(0xcfc8ba), aerial.mul(0.62)));
    material.roughness_node = Some(mix(0.95, 0.72, &snow));

    let fade = bind(smoothstep(420., 60., &distance));
    let grain_fade = bind(smoothstep(180., 40., &distance));
    let strength = mix(mix(0.25, 0.55, steep), 0.04, snow);
    let relief = to_var(None, float(0.));
    let fine = mx_noise_float(world.mul(1.7), 1., 0.)
        .mul(0.5)
        .mul(&grain_fade);
    let relief = block(
        vec![
            relief.clone(),
            if_then(
                fade.greater_than(0.01),
                vec![
                    relief.assign(mx_noise_float(world.mul(0.6), 1., 0.)),
                    if_then(grain_fade.greater_than(0.01), vec![relief.add_assign(fine)]),
                ],
            ),
        ],
        relief,
    );
    material.normal_node = Some(bump(bind(relief), strength.mul(fade).mul(0.25)));
    material
}
