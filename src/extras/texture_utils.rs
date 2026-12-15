//! Port of `three.js/src/extras/TextureUtils.js`.
//!
//! The fitting functions update the existing texture handle. As with
//! [`Texture::set_repeat`], its UV matrix is ready for the renderer immediately.

use crate::textures::Texture;
use crate::Error;

/// `TextureUtils.contain( texture, aspect )`. Fit the whole image inside a
/// surface with the given width-to-height ratio, preserving the image ratio.
pub fn contain(texture: &Texture, aspect: f64) -> &Texture {
    fit(texture, aspect, true)
}

/// `TextureUtils.cover( texture, aspect )`. Fill the surface with a centered
/// crop, preserving the image ratio.
pub fn cover(texture: &Texture, aspect: f64) -> &Texture {
    fit(texture, aspect, false)
}

fn fit(texture: &Texture, aspect: f64, contain: bool) -> &Texture {
    let (width, height) = texture.size();
    let image_aspect = if width == 0 {
        1.0
    } else {
        f64::from(width) / f64::from(height)
    };
    if (image_aspect > aspect) == contain {
        set_transform(texture, 1.0, image_aspect / aspect)
    } else {
        set_transform(texture, aspect / image_aspect, 1.0)
    }
}

/// `TextureUtils.fill( texture )`. Reset the offset and repeat while keeping
/// rotation, center and sampler settings.
pub fn fill(texture: &Texture) -> &Texture {
    set_transform(texture, 1.0, 1.0)
}

fn set_transform(texture: &Texture, x: f64, y: f64) -> &Texture {
    {
        let mut inner = texture.borrow_mut_inner();
        inner.repeat.set(x, y);
        inner.offset.set((1.0 - x) / 2.0, (1.0 - y) / 2.0);
    }
    texture.update_matrix();
    texture
}

/// `TextureUtils.getByteLength( width, height, format, type )` for one mip
/// level. The last two arguments are three.js `constants.js` values, as
/// stored by [`EngineFormat`](crate::loaders::EngineFormat) and
/// [`EngineType`](crate::loaders::EngineType). The utility accepts additional
/// layouts beyond those produced by the KTX2 loader.
///
/// Returns a JS number (`f64`) because the upstream formula can give
/// fractional results, e.g. a 17 × 9 PVRTC 2bpp level. Unknown types or
/// formats fail, even for a compressed format whose size ignores the type.
///
/// ```
/// use three_rs::extras::texture_utils::get_byte_length;
/// use three_rs::loaders::{EngineFormat, EngineType};
/// let bytes = get_byte_length(7, 5, EngineFormat::RgbS3tcDxt1 as u32,
///                            EngineType::UnsignedByte as u32)?;
/// assert_eq!(bytes, 32.0);
/// # Ok::<(), three_rs::Error>(())
/// ```
pub fn get_byte_length(
    width: u32,
    height: u32,
    format: u32,
    texture_type: u32,
) -> Result<f64, Error> {
    // getTextureTypeByteLength runs before the format switch in Three.
    let (bytes, components) = match texture_type {
        1009 | 1010 => (1.0, 1.0),        // UnsignedByte, Byte
        1011 | 1012 | 1016 => (2.0, 1.0), // Short, UnsignedShort, HalfFloat
        1017 | 1018 => (2.0, 4.0),        // UnsignedShort4444, UnsignedShort5551
        1013..=1015 => (4.0, 1.0),        // Int, UnsignedInt, Float
        35899 | 35902 => (4.0, 3.0),      // UnsignedInt101111, UnsignedInt5999
        _ => {
            return Err(Error::UnsupportedFormat {
                what: "TextureUtils.getByteLength type",
                value: texture_type.to_string(),
            })
        }
    };
    let pixels = f64::from(width) * f64::from(height);
    // Round each axis independently. div_ceil avoids overflowing width +
    // block_width - 1 at the upper end of the u32 range.
    let blocks = |bw, bh| f64::from(width.div_ceil(bw)) * f64::from(height.div_ceil(bh));
    Ok(match format {
        1021 => pixels,                                   // Alpha ignores the texel type.
        1028 | 1029 => pixels / components * bytes,       // Red, RedInteger
        1030 | 1031 => pixels * 2.0 / components * bytes, // RG, RGInteger
        1022 => pixels * 3.0 / components * bytes,        // RGB
        1023 | 1033 => pixels * 4.0 / components * bytes, // RGBA, RGBAInteger

        // DXT1, RGTC1, ETC1, R11 EAC, ETC2 RGB.
        33776 | 33777 | 36283 | 36284 | 36196 | 37488 | 37489 | 37492 => blocks(4, 4) * 8.0,
        // DXT3/5, RGTC2, BPTC, RG11 EAC, ETC2 RGBA.
        33778 | 33779 | 36285 | 36286 | 36492 | 36494 | 36495 | 37490 | 37491 | 37496 => {
            blocks(4, 4) * 16.0
        }
        // PVRTC has a minimum footprint, even for the smallest mip.
        35841 | 35843 => f64::from(width.max(16)) * f64::from(height.max(8)) / 4.0,
        35840 | 35842 => f64::from(width.max(8)) * f64::from(height.max(8)) / 2.0,
        // RGBA_ASTC_4x4_Format through RGBA_ASTC_12x12_Format are consecutive.
        37808..=37821 => {
            const ASTC: [(u32, u32); 14] = [
                (4, 4),
                (5, 4),
                (5, 5),
                (6, 5),
                (6, 6),
                (8, 5),
                (8, 6),
                (8, 8),
                (10, 5),
                (10, 6),
                (10, 8),
                (10, 10),
                (12, 10),
                (12, 12),
            ];
            let (bw, bh) = ASTC[(format - 37808) as usize];
            blocks(bw, bh) * 16.0
        }
        _ => {
            return Err(Error::UnsupportedFormat {
                what: "TextureUtils.getByteLength format",
                value: format.to_string(),
            })
        }
    })
}
