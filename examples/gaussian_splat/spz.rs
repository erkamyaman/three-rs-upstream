//! Gzipped SPZ v3 with up to two bands of real spherical harmonics.
//! The model stores fixed-point centres and smallest-three quaternions.
use std::io::Read;
use three_rs::Vector3;

#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub struct Splat {
    pub position: [f32; 3],
    pub color: u32,
    pub cov: [f32; 6],
    pub sh: [u32; 6],
}

impl Splat {
    pub fn center(&self) -> Vector3 {
        let [x, y, z] = self.position.map(f64::from);
        Vector3::new(x, -y, -z)
    }
    pub fn radius(&self) -> f64 {
        2. * f64::from(self.cov[0].max(self.cov[3]).max(self.cov[5])).sqrt()
    }
}

// Three frames the camera using the point centres. The sorter expands
// this sphere to cover the footprints of the projected ellipsoids.
pub fn bounds(splats: &[Splat], footprints: bool) -> (Vector3, f64) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for s in splats {
        let r = if footprints { s.radius() } else { 0. };
        for (i, c) in s.center().to_array().into_iter().enumerate() {
            lo[i] = lo[i].min(c - r);
            hi[i] = hi[i].max(c + r);
        }
    }
    let [x, y, z] = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    let center = Vector3::new(x, y, z);
    let radius = splats
        .iter()
        .map(|s| s.center().distance_to(&center) + if footprints { s.radius() } else { 0. })
        .fold(0., f64::max);
    (center, radius)
}

fn covariance(word: u32, scale: &[u8]) -> [f32; 6] {
    let largest = (word >> 30) as usize;
    let mut q = [0.; 4];
    let mut bits = word;
    let mut sum = 0.;
    for i in (0..4).rev() {
        if i == largest {
            continue;
        }
        let u = f64::from(bits & 511) / 511. * std::f64::consts::FRAC_1_SQRT_2;
        q[i] = if bits & 512 != 0 { -u } else { u };
        sum += u * u;
        bits >>= 10;
    }
    q[largest] = (1. - sum).max(0.).sqrt();
    let [x, y, z, w] = q.map(|v| v / (sum + q[largest] * q[largest]).sqrt());
    let mut axes = [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y - z * w),
            2. * (x * z + y * w),
        ],
        [
            2. * (x * y + z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z - x * w),
        ],
        [
            2. * (x * z - y * w),
            2. * (y * z + x * w),
            1. - 2. * (x * x + y * y),
        ],
    ];
    for (i, byte) in scale.iter().enumerate() {
        let s = (f64::from(*byte) / 16. - 10.).exp() as f32;
        for axis in &mut axes {
            axis[i] *= f64::from(s);
        }
    }
    [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
        .map(|(i, j)| (0..3).map(|k| axes[i][k] * axes[j][k]).sum::<f64>() as f32)
}

pub fn decode(gz: &[u8]) -> Result<Vec<Splat>, &'static str> {
    let mut input = flate2::read::GzDecoder::new(gz);
    let mut h = [0u8; 16];
    input.read_exact(&mut h).map_err(|_| "short SPZ header")?;
    let n = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
    if &h[..4] != b"NGSP"
        || h[4..8] != 3u32.to_le_bytes()
        || h[12] > 2
        || h[13] > 23
        || h[14] & 0x82 != 0
        || n == 0
        || n > 1_000_000
    {
        return Err("unsupported SPZ header");
    }
    let stride = [0, 9, 24][h[12] as usize];
    let expected = n * (20 + stride);
    let mut data = Vec::with_capacity(expected);
    input
        .take((expected + 1) as u64)
        .read_to_end(&mut data)
        .map_err(|_| "invalid SPZ data")?;
    if data.len() != expected {
        return Err("wrong SPZ payload length");
    }
    let (positions, data) = data.split_at(n * 9);
    let (alpha, data) = data.split_at(n);
    let (colors, data) = data.split_at(n * 3);
    let (scales, data) = data.split_at(n * 3);
    let (rotations, bands) = data.split_at(n * 4);
    let mut splats = Vec::with_capacity(n);
    let unit = 1. / (1u32 << h[13]) as f32;
    for i in 0..n {
        let position = std::array::from_fn(|j| {
            let offset = i * 9 + j * 3;
            let v = &positions[offset..offset + 3];
            (i32::from_le_bytes([0, v[0], v[1], v[2]]) >> 8) as f32 * unit
        });
        let mut rgba = [0u8; 4];
        for j in 0..3 {
            let v = f64::from(colors[3 * i + j]);
            rgba[j] = ((v - 127.5) * (0.2820947917738781 / 0.15) + 127.5).round_ties_even() as u8;
        }
        rgba[3] = alpha[i];
        let q = u32::from_le_bytes(rotations[4 * i..4 * i + 4].try_into().unwrap());
        let mut coeffs = [128u8; 24];
        coeffs[..stride].copy_from_slice(&bands[i * stride..(i + 1) * stride]);
        splats.push(Splat {
            position,
            color: u32::from_le_bytes(rgba),
            cov: covariance(q, &scales[3 * i..3 * i + 3]),
            sh: std::array::from_fn(|j| {
                u32::from_le_bytes(coeffs[4 * j..4 * j + 4].try_into().unwrap())
            }),
        });
    }
    Ok(splats)
}

/// Return the nearest visible ellipsoid surface instead of its centre.
/// The half turn about X flips the XY and XZ covariance terms.
pub fn pick(splats: &[Splat], ray: &three_rs::math::Ray) -> Option<Vector3> {
    let mut nearest = f64::INFINITY;
    for s in splats {
        if s.color >> 24 < 51 {
            continue;
        }
        let center = s.center();
        if ray.distance_sq_to_point(&center) > s.radius().powi(2) {
            continue;
        }
        let [xx, xy, xz, yy, yz, zz] = s.cov.map(f64::from);
        let floor = xx.max(yy).max(zz) * 1e-4;
        let mut m = three_rs::Matrix3::identity();
        m.set(
            xx + floor,
            -xy,
            -xz,
            -xy,
            yy + floor,
            yz,
            -xz,
            yz,
            zz + floor,
        );
        if m.determinant() <= 0. {
            continue;
        }
        m.invert();
        let mut o = ray.origin;
        o.sub(&center);
        let mut d = ray.direction;
        d.apply_matrix3(&m);
        let a = ray.direction.dot(&d);
        if a <= 0. {
            continue;
        }
        let b = o.dot(&d);
        let mut offset = o;
        let c = o.dot(offset.apply_matrix3(&m)) - 4.;
        let discriminant = b * b - a * c;
        if discriminant < 0. {
            continue;
        }
        let root = discriminant.sqrt();
        let entry = (-b - root) / a;
        let t = if entry >= 0. { entry } else { (-b + root) / a };
        if t >= 0. {
            nearest = nearest.min(t);
        }
    }
    nearest.is_finite().then(|| ray.at(nearest))
}
