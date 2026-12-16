//! Port of `bayerDither` from `three.js/examples/jsm/tsl/math/Bayer.js`.
//!
//! Used by the retro postprocessing pass and volumetric ray jitter.

use crate::nodes::tsl::{float, mod_float, screen_size, screen_uv, vec3_join};
use crate::nodes::NodeRef;

/// Generate the sampled 16×16 tile from the Bayer rank recurrence. Three's
/// embedded image is flipped vertically when uploaded.
fn bayer_tile() -> Vec<u8> {
    let mut data = Vec::with_capacity(16 * 16 * 4);
    for y in (0..16u8).rev() {
        for x in 0..16u8 {
            let mut rank = 0u8;
            for bit in 0..4 {
                let a = (x >> bit) & 1;
                let b = (y >> bit) & 1;
                rank = (rank << 2) | ((a ^ b) << 1) | b;
            }
            data.extend_from_slice(&[rank, rank, rank, 255]);
        }
    }
    data
}

/// Lookup at integer screen coordinates, wrapping every 16 pixels.
pub fn bayer16(uv: NodeRef) -> NodeRef {
    use crate::nodes::tsl::{int, texture_load};
    use crate::nodes::Type;
    use crate::textures::Texture;
    let map = Texture::new(16, 16, Some(bayer_tile()));
    map.set_flip_y(false);
    map.set_generate_mipmaps(false);
    texture_load(&map, uv.to(Type::IVec2).modulo(int(16)))
}

/// `bayerDither( color, steps = 32 )` — `color.rgb` plus a structured offset
/// in `[ -0.5, 0.5 ) / steps` from a 4×4 pattern over the screen's pixels,
/// to be quantised by [`posterize`](crate::nodes::tsl::posterize) with the
/// same `steps`:
///
/// `( mod( floor( x + 1 ) · floor( y + 1 ) · 17, 16 ) / 16 - 0.5 ) / steps`,
/// with `x` and `y` the pixel's coordinates `mod 4`.
///
/// Three's comment calls the pattern a "simplified Bayer matrix
/// approximation"; it is ported as written. A `vec3`.
pub fn bayer_dither(color: impl Into<NodeRef>, steps: impl Into<NodeRef>) -> NodeRef {
    let (color, steps) = (color.into(), steps.into());

    let screen_pos = screen_uv().mul(screen_size());
    let x = mod_float(screen_pos.x().floor(), float(4.0));
    let y = mod_float(screen_pos.y().floor(), float(4.0));

    // Simplified Bayer matrix approximation
    let bayer = mod_float(
        x.add(1.0).floor().mul(y.add(1.0).floor()).mul(17.0),
        float(16.0),
    )
    .div(16.0)
    .sub(0.5);

    // Apply dither offset before quantization
    let dither_offset = bayer.div(steps);

    vec3_join(vec![
        color.x().add(dither_offset.clone()),
        color.y().add(dither_offset.clone()),
        color.z().add(dither_offset),
    ])
}

#[cfg(test)]
mod tests {
    #[test]
    fn tile_matches_flipped_three_bayer_bitmap() {
        // FNV-1a of the 16x16 RGBA texels at (x, 255-y) in the embedded
        // Bayer.js PNG. Covers both tile orientation and every channel.
        let hash = super::bayer_tile()
            .into_iter()
            .fold(0x811c9dc5_u32, |h, v| {
                (h ^ u32::from(v)).wrapping_mul(0x01000193)
            });
        assert_eq!(hash, 0x2022c245);
    }
}
