//! Three.js MathUtils. Random draws are injectable so an example can share
//! its sequence with the renderer and the deterministic image grader.
mod scalar;
pub use scalar::*;

use super::Quaternion;
use crate::core::ArrayKind;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

/// Mulberry32, the stream behind Three's `seededRandom`.
#[derive(Clone, Copy, Debug)]
pub struct SeededRandom(u32);

impl Default for SeededRandom {
    fn default() -> Self {
        Self::new(1234567)
    }
}

impl SeededRandom {
    /// Start an independent sequence from a 32-bit seed.
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// Draw from this stream without affecting other examples.
    pub fn draw(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

thread_local! {
    static SEEDED: Cell<SeededRandom> = Cell::new(SeededRandom::default());
}

/// Like the JavaScript module's shared stream, scoped to the current thread.
/// Passing a seed resets the sequence before drawing.
pub fn seeded_random(seed: Option<u32>) -> f64 {
    SEEDED.with(|state| {
        let mut stream = seed.map(SeededRandom::new).unwrap_or_else(|| state.get());
        let result = stream.draw();
        state.set(stream);
        result
    })
}

/// Inclusive upper bound, as in `randInt`.
pub fn rand_int(low: f64, high: f64, random: impl FnOnce() -> f64) -> f64 {
    low + (random() * (high - low + 1.0)).floor()
}

/// Scale a unit sample to the interval from low to high.
pub fn rand_float(low: f64, high: f64, random: impl FnOnce() -> f64) -> f64 {
    low + random() * (high - low)
}

/// Center a sample on zero, with the given total width.
pub fn rand_float_spread(range: f64, random: impl FnOnce() -> f64) -> f64 {
    range * (0.5 - random())
}

/// `generateUUID` consumes four draws, in little-endian word order.
pub fn generate_uuid_with(mut random: impl FnMut() -> f64) -> String {
    let mut bytes = [0_u8; 16];
    for chunk in bytes.chunks_exact_mut(4) {
        let word = (random() * f64::from(u32::MAX)) as u32;
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let n = u128::from_be_bytes(bytes);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        n >> 96,
        (n >> 80) as u16,
        (n >> 64) as u16,
        (n >> 48) as u16,
        n & 0xffff_ffff_ffff
    )
}

/// Opaque scene and animation identifiers. For deterministic grading, pass
/// the grader's own random sequence to [`generate_uuid_with`].
pub fn generate_uuid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = (crate::utils::time::real_date_now_ms() * 1e6) as u64;
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut state = nanos ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    if state == 0 {
        state = 1;
    }
    generate_uuid_with(|| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let bits = state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / 9007199254740992.0
    })
}

/// Component conversion as used by normalized buffer attributes.
pub fn normalize(value: f64, kind: ArrayKind) -> f64 {
    kind.normalize(value)
}

/// Convert a stored component to its normalized floating-point value.
pub fn denormalize(value: f64, kind: ArrayKind) -> f64 {
    kind.denormalize(value)
}

/// Intrinsic rotations with the first and third axes equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProperEulerOrder {
    /// Rotate about X, then Y, then X.
    XYX,
    /// Rotate about Y, then Z, then Y.
    YZY,
    /// Rotate about Z, then X, then Z.
    ZXZ,
    /// Rotate about X, then Z, then X.
    XZX,
    /// Rotate about Y, then X, then Y.
    YXY,
    /// Rotate about Z, then Y, then Z.
    ZYZ,
}

/// Set all four components together, preserving Three's axis and sign conventions.
pub fn set_quaternion_from_proper_euler(
    q: &mut Quaternion,
    a: f64,
    b: f64,
    c: f64,
    order: ProperEulerOrder,
) -> &mut Quaternion {
    use ProperEulerOrder::*;
    let (s2, c2) = (b / 2.0).sin_cos();
    let (s13, c13) = ((a + c) / 2.0).sin_cos();
    let (sd, cd) = ((a - c) / 2.0).sin_cos();
    let (sr, cr) = ((c - a) / 2.0).sin_cos();
    let (x, y, z) = match order {
        XYX => (c2 * s13, s2 * cd, s2 * sd),
        YZY => (s2 * sd, c2 * s13, s2 * cd),
        ZXZ => (s2 * cd, s2 * sd, c2 * s13),
        XZX => (c2 * s13, s2 * sr, s2 * cr),
        YXY => (s2 * cr, c2 * s13, s2 * sr),
        ZYZ => (s2 * sr, s2 * cr, c2 * s13),
    };
    q.set(x, y, z, c2 * c13)
}
