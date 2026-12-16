//! IES photometric profiles as sampled by three.js' IESLoader. The default
//! output is a half-float red texture with tilt along X and twist along Y.

use std::path::Path;

use crate::error::Error;
use crate::extras::to_half_float;
use crate::textures::{MinFilter, Texture, TextureFilter, Wrapping};

/// Reads LM-63 photometric files with embedded or absent tilt data.
#[derive(Debug, Default, Clone, Copy)]
pub struct IesLoader;

impl IesLoader {
    /// Create an IES profile loader.
    pub fn new() -> Self {
        Self
    }

    /// Read a native file or preloaded web asset.
    pub fn load(&self, path: impl AsRef<Path>) -> Result<Texture, Error> {
        let data = crate::io::read(path.as_ref())?;
        self.parse(&String::from_utf8_lossy(&data))
    }

    /// Three's default HalfFloatType path, normalized by peak intensity.
    pub fn parse(&self, text: &str) -> Result<Texture, Error> {
        let pixels = sample_profile(text)?;
        let texture = Texture::data_r16float(180, pixels.len() as u32 / 180, &pixels);
        texture.set_min_filter(MinFilter::Linear);
        texture.set_mag_filter(TextureFilter::Linear);
        texture.set_wrapping(Wrapping::ClampToEdge, Wrapping::Repeat);
        Ok(texture)
    }
}

fn invalid(reason: &str) -> Error {
    Error::UnsupportedFormat {
        what: "IES data",
        value: reason.into(),
    }
}

fn count(n: f64) -> Result<usize, Error> {
    if n.fract() != 0. || !(1.0..=65536.).contains(&n) {
        return Err(invalid("invalid angle count"));
    }
    Ok(n as usize)
}

// Pick the final interval beyond the measured range, matching IESLoader.
fn interval(axis: &[f64], degrees: f64) -> (usize, f64) {
    let i = axis
        .partition_point(|v| *v <= degrees)
        .saturating_sub(1)
        .min(axis.len() - 2);
    (i, (degrees - axis[i]) / (axis[i + 1] - axis[i]))
}

fn sample_profile(text: &str) -> Result<Vec<u16>, Error> {
    let mut lines = text.lines();
    let tilt = lines
        .find_map(|line| line.trim().strip_prefix("TILT="))
        .ok_or_else(|| invalid("missing TILT declaration"))?;
    let mut tokens = lines
        .flat_map(|line| line.split(|c: char| c.is_ascii_whitespace() || c == ','))
        .filter(|s| !s.is_empty());
    let mut number = || {
        tokens
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|n| n.is_finite())
            .ok_or_else(|| invalid("missing or invalid number"))
    };
    match tilt.trim() {
        "NONE" => {}
        "INCLUDE" => {
            // Three consumes the lamp geometry, tilt angles and multipliers
            // without applying a mechanical tilt to the profile.
            number()?;
            let n = count(number()?)?;
            for _ in 0..(2 * n) {
                number()?;
            }
        }
        _ => return Err(invalid("external tilt files are unsupported")),
    }
    let mut header = [0.; 13];
    for field in &mut header {
        *field = number()?;
    }
    let (nv, nh) = (count(header[3])?, count(header[4])?);
    // Reject pathological grids before allocating from declared counts.
    if nv < 2 || nh > 4_194_304 / nv {
        return Err(invalid(
            "expected at least two vertical angles and at most 4194304 samples",
        ));
    }
    let scale = header[2] * header[10] * header[11];
    let mut angles = |n| -> Result<Vec<f64>, Error> {
        let axis = (0..n).map(|_| number()).collect::<Result<Vec<_>, _>>()?;
        if axis.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(invalid("angles must be strictly increasing"));
        }
        Ok(axis)
    };
    let vertical = angles(nv)?;
    let mut horizontal = angles(nh)?;
    let offset = horizontal[0];
    for angle in &mut horizontal {
        *angle -= offset;
    }
    let mut values = Vec::with_capacity(nh * nv);
    let mut peak = 0_f64;
    for _ in 0..(nv * nh) {
        let value = number()? * scale;
        if !value.is_finite() || value < 0. {
            return Err(invalid("invalid candela intensity"));
        }
        peak = peak.max(value);
        values.push(value);
    }
    if peak > 0. {
        for value in &mut values {
            *value /= peak;
        }
    }
    // An asymmetric lamp can omit the last row at 360 degrees.
    let mut end = horizontal[nh - 1];
    if end > 180. && end < 360. {
        horizontal.push(360.);
        values.extend_from_within(..nv);
        end = 360.;
    }
    if !end.is_finite() || end > 360. {
        return Err(invalid("invalid horizontal span"));
    }

    let lerp = |a, b, t: f64| (1. - t) * a + t * b;
    let rows = if nh == 1 { 1 } else { 360 };
    let mut pixels = Vec::with_capacity(180 * rows);
    for y in 0..rows {
        // Mirror half- and quarter-cycle profiles across symmetry axes.
        let mut theta = y as f64;
        if theta > end {
            theta %= 2. * end;
            if theta > end {
                theta = 2. * end - theta;
            }
        }
        let (row, t) = if nh == 1 {
            (0, 0.)
        } else {
            interval(&horizontal, theta)
        };
        let next = if nh == 1 { row } else { row + 1 };
        let column = |x: usize| lerp(values[row * nv + x], values[next * nv + x], t);
        for x in 0..180 {
            let (i, u) = interval(&vertical, x as f64 * 180. / 179.);
            let v = lerp(column(i), column(i + 1), u);
            if !v.is_finite() {
                return Err(invalid("non-finite interpolated intensity"));
            }
            pixels.push(to_half_float(v));
        }
    }
    Ok(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ies_symmetric_and_mirrored_profiles() {
        let data = "TILT=INCLUDE\n1\n2\n0 90\n1 1\n1 -1 1 2 1 1 2 0 0 0\n1 1 9\n0,180\n0\n10,0";
        let p = sample_profile(data).unwrap();
        assert_eq!(p.len(), 180);
        assert_eq!((p[0], p[179]), (to_half_float(1.), 0));
        let mirrored = "TILT=NONE\n1 -1 1 2 2 1 2 0 0 0\n1 1 9\n0 180\n-45 45\n2 2\n1 1";
        let p = sample_profile(mirrored).unwrap();
        assert_eq!(p.len(), 180 * 360);
        assert_eq!(p[90 * 180], to_half_float(0.5));
        assert_eq!(p[135 * 180], to_half_float(0.75));
        assert_eq!(p[315 * 180], p[45 * 180]);
        let p = sample_profile(&mirrored.replace("-45 45", "0 270")).unwrap();
        assert_eq!(p[315 * 180], to_half_float(0.75));
    }

    #[test]
    fn ies_rejects_incomplete_and_unbounded_profiles() {
        let valid = "TILT=NONE\n1 -1 1 2 1 1 2 0 0 0\n1 1 9\n0 180\n0\n10 0";
        for data in [
            "".into(),
            valid.replace("NONE", "file.dat"),
            valid.replace("2 1 1", "65536 65536 1"),
            valid.replace("2 1 1", "2.5 1 1"),
            valid.replace("180", "0"),
            valid.replace("10 0", "10"),
            valid.replace("10 0", "NaN 0"),
        ] {
            assert!(IesLoader::new().parse(&data).is_err(), "{data}");
        }
    }

    #[test]
    fn ies_pinned_profiles_match_three_half_float_samples() {
        let dir = crate::testing::three_js_dir().join("examples/ies");
        if !dir.exists() {
            return;
        }
        // FNV-1a over each Uint16Array element returned by the pinned JS
        // IESLoader.parse(...).image.data, in texture order.
        for (name, expected) in [
            ("007cfb11e343e2f42e3b476be4ab684e", 397948220u32),
            ("02a7562c650498ebb301153dbbf59207", 2765536251),
            ("06b4cfdc8805709e767b5e2e904be8ad", 3820794901),
            ("1a936937a49c63374e6d4fbed9252b29", 2479915727),
        ] {
            let bytes = std::fs::read(dir.join(format!("{name}.ies"))).unwrap();
            let pixels = sample_profile(&String::from_utf8_lossy(&bytes)).unwrap();
            let checksum = pixels.iter().fold(2166136261_u32, |s, &p| {
                (s ^ u32::from(p)).wrapping_mul(16777619)
            });
            assert_eq!(checksum, expected, "{name}");
        }
    }
}
