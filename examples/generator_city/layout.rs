//! The four blocks of CityGenerator.js. A single stream drives the tower
//! dimensions first and then the street furniture along each block edge.
use super::skyscraper::Building;
use three_rs::math::math_utils::SeededRandom;
use three_rs::{Matrix4, Quaternion, Vector3};

pub const STREET: f64 = 22.;
pub const BLOCK_W: f64 = 90.;
pub const BLOCK_D: f64 = 60.;
pub const CITY_W: f64 = BLOCK_W * 2. + STREET;
pub const CITY_D: f64 = BLOCK_D * 2. + STREET;
pub const WALK: f64 = 5.;
pub const CURB: f64 = 0.15;
pub const LOT_X: f64 = (BLOCK_W - 2. * WALK) / 3.;
pub const LOT_Z: f64 = (BLOCK_D - 2. * WALK) / 2.;
const UP: Vector3 = Vector3::new(0., 1., 0.);

#[derive(Default)]
pub struct Layout {
    pub towers: Vec<(Building, Vector3)>,
    pub slabs: Vec<Matrix4>,
    pub lights: Vec<Matrix4>,
    pub signals: Vec<Matrix4>,
    pub cans: Vec<Matrix4>,
    pub benches: Vec<Matrix4>,
    pub hydrants: Vec<Matrix4>,
    pub trees: Vec<Matrix4>,
    pub people: Vec<Matrix4>,
    pub cars: Vec<(Matrix4, u32)>,
}

fn place(x: f64, y: f64, z: f64, fx: f64, fz: f64) -> Matrix4 {
    let mut forward = Vector3::new(fx, 0., fz);
    forward.normalize();
    let mut right = Vector3::default();
    right.cross_vectors(&UP, &forward).normalize();
    *Matrix4::identity()
        .make_basis(&right, &UP, &forward)
        .set_position(x, y, z)
}

fn yaw(x: f64, z: f64, turn: f64, scale: f64) -> Matrix4 {
    let mut q = Quaternion::default();
    q.set_from_axis_angle(&UP, turn * std::f64::consts::TAU);
    *Matrix4::identity().compose(
        &Vector3::new(x, CURB, z),
        &q,
        &Vector3::new(scale, scale, scale),
    )
}

fn paint(r: f64) -> u32 {
    for (threshold, color) in [
        (0.22, 0xf5c518),
        (0.42, 0x111216),
        (0.59, 0xe9e8e3),
        (0.72, 0xb2b5b8),
        (0.84, 0x3e4247),
        (0.90, 0x74787c),
        (0.95, 0x1c2a3f),
        (0.98, 0x571f1f),
    ] {
        if r < threshold {
            return color;
        }
    }
    0x5c4834
}

fn blocks() -> impl Iterator<Item = (f64, f64)> {
    [-CITY_W / 2., STREET / 2.]
        .into_iter()
        .flat_map(|x| [-CITY_D / 2., STREET / 2.].into_iter().map(move |z| (x, z)))
}
impl Layout {
    pub fn new(seed: u32) -> Self {
        let mut random = SeededRandom::new(seed.max(1));
        let mut result = Layout::default();
        for (x, z) in blocks() {
            result.slabs.push(*Matrix4::identity().make_translation(
                x + BLOCK_W / 2.,
                0.,
                z + BLOCK_D / 2.,
            ));
            for cx in [-1, 0, 1] {
                for cz in [-1, 1] {
                    let tall = random.draw();
                    let width = LOT_X - (0.4 + random.draw());
                    let depth = LOT_Z - (0.4 + random.draw());
                    let tower = Building {
                        seed: (random.draw() * 100000.).floor() as u32,
                        width,
                        depth,
                        height: 38. + tall * tall * 114.,
                        floor_height: 3.4 + random.draw() * 1.8,
                        bay_width: 1.9 + random.draw() * 2.1,
                        pier: Some([0.4 + random.draw() * 0.5, 0.3 + random.draw() * 0.4]),
                        chamfer: if cx == 0 { 0. } else { 3. + random.draw() * 4. },
                        corner: [cx, cz],
                        setback: if random.draw() < 0.4 {
                            0.8 + random.draw() * 2.
                        } else {
                            0.
                        },
                        course_every: if random.draw() < 0.85 {
                            3 + (random.draw() * 6.).floor() as usize
                        } else {
                            0
                        },
                    };
                    let px = x
                        + WALK
                        + match cx {
                            -1 => width / 2.,
                            1 => 3. * LOT_X - width / 2.,
                            _ => 1.5 * LOT_X,
                        };
                    let pz = z
                        + WALK
                        + if cz < 0 {
                            depth / 2.
                        } else {
                            2. * LOT_Z - depth / 2.
                        };
                    result.towers.push((tower, Vector3::new(px, CURB, pz)));
                }
            }
        }
        for (x, z) in blocks() {
            for (x, z, nx, nz, len) in [
                (x, z, 0., -1., BLOCK_W),
                (x, z + BLOCK_D, 0., 1., BLOCK_W),
                (x, z, -1., 0., BLOCK_D),
                (x + BLOCK_W, z, 1., 0., BLOCK_D),
            ] {
                result.edge(&mut random, x, z, nx, nz, len);
            }
            for (ix, iz) in [(1., 1.), (-1., 1.), (1., -1.), (-1., -1.)] {
                let px = x + if ix < 0. { BLOCK_W } else { 0. };
                let pz = z + if iz < 0. { BLOCK_D } else { 0. };
                if ix == iz {
                    result
                        .signals
                        .push(place(px + ix * 1.4, CURB, pz + iz * 1.4, -ix, -iz));
                }
                result
                    .cans
                    .push(place(px + ix * 2.2, CURB, pz + iz * 2.2, ix, iz));
            }
        }
        result
    }
    fn edge(&mut self, random: &mut SeededRandom, x: f64, z: f64, nx: f64, nz: f64, len: f64) {
        let (dx, dz) = (nz.abs(), nx.abs());
        let along = |t: f64, side: f64| (x + dx * t - nx * side, z + dz * t - nz * side);
        let walk = |t, side| {
            let (x, z) = along(t, side);
            place(x, CURB, z, nx, nz)
        };
        let lamps = (len / 30.).round() as usize;
        for i in 0..lamps {
            self.lights
                .push(walk(len * (i as f64 + 0.5) / lamps as f64, 0.8));
        }
        let trees = (len / 16.).round() as usize;
        for i in 0..trees {
            let t = len * (i as f64 + 0.5) / trees as f64 + 5.;
            if t > 7. && t < len - 7. && random.draw() < 0.85 {
                let (x, z) = along(t, 1.5);
                self.trees
                    .push(yaw(x, z, random.draw(), 0.8 + random.draw() * 0.5));
            }
        }
        let hydrant = len * (0.25 + random.draw() * 0.5);
        self.hydrants.push(walk(hydrant, 0.7));
        if random.draw() < 0.4 {
            self.benches
                .push(walk(len * (0.3 + random.draw() * 0.4), 1.7));
        }
        let pedestrians = (len / 9.).round() as usize;
        for i in 0..pedestrians {
            if random.draw() < 0.7 {
                let (x, z) = along(
                    len * (i as f64 + random.draw()) / pedestrians as f64,
                    0.9 + random.draw() * (WALK - 2.),
                );
                self.people
                    .push(yaw(x, z, random.draw(), 0.92 + random.draw() * 0.16));
            }
        }
        let direction = (nx + nz).signum();
        for (start, spacing, offset, chance) in [(9., 5.8, 1.5, 0.72), (14., 13., 5.5, 0.4)] {
            let mut t = start;
            while t < len - start {
                if (offset > 2. || (t - hydrant).abs() > 3.) && random.draw() < chance {
                    let (x, z) = along(t, -offset);
                    self.cars.push((
                        place(x, 0., z, dx * direction, dz * direction),
                        paint(random.draw()),
                    ));
                }
                t += spacing;
            }
        }
    }
}
