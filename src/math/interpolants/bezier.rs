//! Port of `three.js/src/math/interpolants/BezierInterpolant.js`.

use super::LinearInterpolation;
use crate::math::interpolant::{Interpolant, InterpolantData, Interpolation};

/// Absolute `[time, value]` control points for one component of a keyframe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BezierHandles {
    /// End control point for the segment leading into the keyframe.
    pub incoming: [f64; 2],
    /// Start control point for the segment leaving the keyframe.
    pub outgoing: [f64; 2],
}

/// A cubic Bézier curve with independent time handles per component.
#[derive(Clone, Debug, Default)]
pub struct BezierInterpolation {
    handles: Vec<BezierHandles>,
}

/// `BezierInterpolant`.
pub type BezierInterpolant = Interpolant<BezierInterpolation>;

/// `new BezierInterpolant( parameterPositions, sampleValues, sampleSize, resultBuffer )`
/// with handles in sample order, one pair per scalar. An empty vector gives
/// Three's linear fallback when a clip carries no tangent settings.
pub fn bezier_interpolant(
    parameter_positions: Vec<f64>,
    sample_values: Vec<f64>,
    sample_size: usize,
    result_buffer: Option<Vec<f64>>,
    handles: Vec<BezierHandles>,
) -> BezierInterpolant {
    Interpolant::new(
        parameter_positions,
        sample_values,
        sample_size,
        result_buffer,
        BezierInterpolation { handles },
    )
}

impl Interpolation for BezierInterpolation {
    fn interpolate(&mut self, data: &mut InterpolantData, i1: usize, t0: f64, t: f64, t1: f64) {
        if self.handles.is_empty() {
            return LinearInterpolation.interpolate(data, i1, t0, t, t1);
        }

        for i in 0..data.value_size {
            let right = i1 * data.value_size + i;
            let left = right - data.value_size;
            let Some(end) = self.handles.get(right) else {
                // A missing coordinate in a manually constructed array is
                // undefined in JS. Parsed tracks reject incomplete arrays.
                data.result_buffer[i] = f64::NAN;
                continue;
            };
            let [x1, y1] = self.handles[left].outgoing;
            let [x2, y2] = end.incoming;
            let s = solve(t, t0, x1, x2, t1);
            data.result_buffer[i] = cubic(
                s,
                data.sample_values[left],
                y1,
                y2,
                data.sample_values[right],
            );
        }
    }
}

fn cubic(s: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    let k = 1.0 - s;
    k * k * k * a + 3.0 * k * k * s * b + 3.0 * k * s * s * c + s * s * s * d
}

// Time itself follows a cubic. Match Three's Newton iteration order,
// stopping criteria and clamping, including for non-monotone handles.
fn solve(t: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    let mut s = (t - a) / (d - a);
    for _ in 0..8 {
        let error = cubic(s, a, b, c, d) - t;
        if error.abs() < 1e-10 {
            break;
        }
        let k = 1.0 - s;
        let slope = 3.0 * k * k * (b - a) + 6.0 * k * s * (c - b) + 3.0 * s * s * (d - c);
        if slope.abs() < 1e-10 {
            break;
        }
        s = crate::math::math_utils::clamp(s - error / slope, 0.0, 1.0);
    }
    s
}
