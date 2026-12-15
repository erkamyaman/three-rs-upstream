// The N-API adapter calls the fork's actual public functions. No JS fallback.
use three_rs::math::{bezier_interpolant, math_utils as actual, BezierHandles};

pub fn clamp(value: f64, min: f64, max: f64) -> Result<f64, String> {
    Ok(actual::clamp(value, min, max))
}
pub fn euclidean_modulo(n: f64, m: f64) -> Result<f64, String> {
    Ok(actual::euclidean_modulo(n, m))
}
pub fn map_linear(x: f64, a1: f64, a2: f64, b1: f64, b2: f64) -> Result<f64, String> {
    Ok(actual::map_linear(x, a1, a2, b1, b2))
}
pub fn inverse_lerp(x: f64, y: f64, value: f64) -> Result<f64, String> {
    Ok(actual::inverse_lerp(x, y, value))
}
pub fn lerp(x: f64, y: f64, t: f64) -> Result<f64, String> {
    Ok(actual::lerp(x, y, t))
}
pub fn damp(x: f64, y: f64, lambda: f64, dt: f64) -> Result<f64, String> {
    Ok(actual::damp(x, y, lambda, dt))
}
pub fn pingpong(x: f64, length: Option<f64>) -> Result<f64, String> {
    Ok(actual::pingpong(x, length.unwrap_or(1.0)))
}
pub fn smoothstep(x: f64, min: f64, max: f64) -> Result<f64, String> {
    Ok(actual::smoothstep(x, min, max))
}
pub fn smootherstep(x: f64, min: f64, max: f64) -> Result<f64, String> {
    Ok(actual::smootherstep(x, min, max))
}
pub fn deg_to_rad(degrees: f64) -> Result<f64, String> {
    Ok(actual::deg_to_rad(degrees))
}
pub fn rad_to_deg(radians: f64) -> Result<f64, String> {
    Ok(actual::rad_to_deg(radians))
}
pub fn is_power_of_two(value: f64) -> Result<bool, String> {
    Ok(actual::is_power_of_two_number(value))
}
pub fn ceil_power_of_two(value: f64) -> Result<f64, String> {
    Ok(actual::ceil_power_of_two(value))
}
pub fn floor_power_of_two(value: f64) -> Result<f64, String> {
    Ok(actual::floor_power_of_two(value))
}

pub fn sample_curve(t: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> Result<f64, String> {
    let handles = vec![
        BezierHandles {
            incoming: [0., 0.],
            outgoing: [x1, y1],
        },
        BezierHandles {
            incoming: [x2, y2],
            outgoing: [1., 1.],
        },
    ];
    Ok(bezier_interpolant(vec![0., 1.], vec![0., 1.], 1, None, handles).evaluate(t)[0])
}
