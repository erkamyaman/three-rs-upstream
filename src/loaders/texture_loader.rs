//! Port of `three.js/src/loaders/TextureLoader.js` (+ the PNG, JPEG, GIF and
//! WebP decodes that `ImageLoader` / `createImageBitmap` get from the
//! browser).
//!
//! AVIF is the one format a page's `createImageBitmap` decodes that the port
//! does not: there is no pure-Rust AV1 decoder yet that both builds for wasm32
//! and decodes every AVIF image in the three.js examples (issue #179 has the
//! evaluation). An AVIF image is refused with an error that says so, rather
//! than handed to the JPEG decoder to fail on.
//!
//! The page's load is asynchronous, but the harness fires its single RAF only
//! once the network is idle, so the image is always present for the graded
//! frame; here it is decoded synchronously.

use std::path::Path;

use crate::error::Error;
use crate::textures::Texture;

/// three.js' `TextureLoader`.
pub struct TextureLoader;

impl Default for TextureLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl TextureLoader {
    /// A loader with no state — `new TextureLoader()`.
    pub fn new() -> Self {
        Self
    }

    /// `new TextureLoader().load( url )`. The loader leaves every `Texture`
    /// default in place — `flipY` true, `generateMipmaps` true,
    /// `LinearFilter` / `LinearMipmapLinearFilter`, `ClampToEdgeWrapping`,
    /// anisotropy 1, `NoColorSpace` (the example never sets `colorSpace`, so
    /// `uv_grid_opengl.jpg` is sampled as raw bytes and no sRGB decode
    /// happens in the shader).
    pub fn load<P: AsRef<Path>>(&self, url: P) -> Result<Texture, Error> {
        let path = url.as_ref();
        let bytes = crate::io::read(path)?;
        // `ImageLoader` gives the bytes to the browser, which picks the decoder
        // from the sniffed type and not from the extension.
        let image = decode_image(path, &bytes)?;
        Ok(Texture::new(image.width, image.height, Some(image.data)))
    }

    /// Load a JPEG with the standard Adobe RGB (1998) matrix and gamma
    /// profile, converting its pixels to sRGB bytes before upload. Chromium
    /// does this during image decoding even for a map read as `NoColorSpace`.
    /// The ordinary loader preserves raw channel values for data textures.
    ///
    /// Returns an error for missing or unrecognized profiles. This is not a
    /// general ICC transform.
    pub fn load_adobe_rgb_jpeg(&self, url: impl AsRef<Path>) -> Result<Texture, Error> {
        let path = url.as_ref();
        let image = jpeg(path, &crate::io::read(path)?, true)?;
        Ok(Texture::new(image.width, image.height, Some(image.data)))
    }

    /// The bytes of an image the loader never sees as a file: a glTF image
    /// stored in the BIN chunk or a data URI. `ImageBitmapLoader` /
    /// `createImageBitmap` in the browser; here the decode is picked by the
    /// glTF `mimeType` when there is one and by the file's magic otherwise,
    /// because `images[ i ].mimeType` is only required for a `bufferView`
    /// source.
    ///
    /// The `Texture` comes back with the same defaults `load()` gives one;
    /// `GLTFLoader` is what sets `flipY`, the wrapping and the colour space.
    pub fn from_bytes(&self, bytes: &[u8], mime_type: Option<&str>) -> Result<Texture, Error> {
        let path = Path::new("<glTF image>");
        let image = match mime_type {
            Some("image/png") => decode_png(path, bytes)?,
            Some("image/jpeg") => decode_jpeg_bytes(path, bytes)?,
            Some("image/webp") => decode_webp(path, bytes)?,
            _ => decode_image(path, bytes)?,
        };

        Ok(Texture::new(image.width, image.height, Some(image.data)))
    }
}

/// `ImageLoader` gives the bytes to the browser, which picks the decoder from
/// the sniffed type and not from the extension. Four magic numbers cover
/// everything the ladder loads, and anything else is taken for a JPEG. Shared
/// with [`CubeTextureLoader`], whose six
/// faces are PNG in `webgpu_materials_basic` and JPEG in
/// `webgpu_pmrem_scene`.
///
/// [`CubeTextureLoader`]: super::CubeTextureLoader
pub(crate) fn decode_image(path: &Path, bytes: &[u8]) -> Result<crate::textures::Image, Error> {
    if bytes.starts_with(b"GIF") {
        super::gif::decode(path, bytes)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        decode_png(path, bytes)
    } else if is_webp(bytes) {
        decode_webp(path, bytes)
    } else if is_avif(bytes) {
        Err(Error::image(
            path,
            "AVIF is not decoded: no pure-Rust AV1 decoder is fit yet (issue #179)",
        ))
    } else {
        decode_jpeg_bytes(path, bytes)
    }
}

/// `createImageBitmap` on a PNG: 8-bit RGBA, top-down, with every source
/// format expanded to it (palette and grey both reach the GPU as RGBA8 in the
/// browser too). Unlike the JPEG path this is exact — PNG is lossless and the
/// decoders agree byte for byte.
pub(crate) fn decode_png(path: &Path, bytes: &[u8]) -> Result<crate::textures::Image, Error> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // `EXPAND` takes palette, grey and `tRNS` up to 8-bit RGB/RGBA, so the only
    // cases left below are the four 8-bit ones (and 16-bit, which is stripped).
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);

    let mut reader = decoder
        .read_info()
        .map_err(|e| Error::image(path, e.to_string()))?;
    // `output_buffer_size()` is `None` when the dimensions overflow `usize`.
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| Error::image(path, "PNG dimensions overflow".to_string()))?;
    let mut buffer = vec![0; size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|e| Error::image(path, e.to_string()))?;
    buffer.truncate(info.buffer_size());

    let pixels = (info.width as usize) * (info.height as usize);
    let data = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixels * 4);
            for pixel in buffer.as_chunks::<3>().0 {
                out.extend_from_slice(pixel);
                out.push(255);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixels * 4);
            for &value in &buffer {
                out.extend_from_slice(&[value, value, value, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixels * 4);
            for pixel in buffer.as_chunks::<2>().0 {
                out.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
            out
        }
        png::ColorType::Indexed => {
            return Err(Error::image(path, "the PNG palette was not expanded"));
        }
    };

    Ok(crate::textures::Image {
        width: info.width,
        height: info.height,
        data,
    })
}

/// What the browser hands `copyExternalImageToTexture`: 8-bit RGBA, top-down,
/// opaque.
///
/// Chromium decodes through libjpeg-turbo and this goes through `zune-jpeg`,
/// so individual samples can differ by the rounding of the inverse DCT; the
/// PNG and GIF paths beside it are exact.
pub(crate) fn decode_jpeg_bytes(
    path: &Path,
    bytes: &[u8],
) -> Result<crate::textures::Image, Error> {
    jpeg(path, bytes, false)
}

fn jpeg(path: &Path, bytes: &[u8], adobe_rgb: bool) -> Result<crate::textures::Image, Error> {
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGBA);

    let mut decoder =
        zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), options);

    let mut data = decoder
        .decode()
        .map_err(|e| Error::image(path, e.to_string()))?;
    if adobe_rgb {
        let profile = decoder.icc_profile();
        if !profile.as_deref().is_some_and(is_adobe_rgb) {
            return Err(Error::image(
                path,
                "expected an Adobe RGB (1998) JPEG profile",
            ));
        }
        adobe_rgb_to_srgb(&mut data);
    }
    let (width, height) = decoder
        .dimensions()
        .ok_or_else(|| Error::image(path, "the JPEG has no dimensions"))?;

    Ok(crate::textures::Image {
        width: width as u32,
        height: height as u32,
        data,
    })
}

// Match the profile's actual colorants (D50 XYZ in s15Fixed16) and gamma,
// never an arbitrary description string. Ignore unrecognized tag layouts.
fn is_adobe_rgb(profile: &[u8]) -> bool {
    let word = |bytes: &[u8]| u32::from_be_bytes(bytes.try_into().unwrap()) as usize;
    if profile.len() < 132
        || word(&profile[..4]) != profile.len()
        || &profile[16..24] != b"RGB XYZ "
        || &profile[36..40] != b"acsp"
    {
        return false;
    }
    let count = word(&profile[128..132]);
    let entries = profile[132..].as_chunks::<12>().0;
    let Some(directory) = entries.get(..count) else {
        return false;
    };
    let tag = |key: &[u8; 4]| {
        let entry = directory.iter().find(|item| &item[..4] == key)?;
        let offset = word(&entry[4..8]);
        let len = word(&entry[8..]);
        profile.get(offset..)?.get(..len)
    };
    [b"rTRC", b"gTRC", b"bTRC"]
        .iter()
        .all(|key| tag(key) == Some(b"curv\0\0\0\0\0\0\0\x01\x02\x33".as_slice()))
        && [
            (b"rXYZ", [0x9c18, 0x4fa5, 0x04fc]),
            (b"gXYZ", [0x348d, 0xa02c, 0x0f95]),
            (b"bXYZ", [0x2631, 0x102f, 0xbe9c]),
        ]
        .iter()
        .all(|(key, xyz)| {
            tag(key).is_some_and(|data| {
                data.len() == 20
                    && &data[..8] == b"XYZ \0\0\0\0"
                    && data[8..]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|n| word(n))
                        .eq(xyz.iter().copied())
            })
        })
}

fn adobe_rgb_to_srgb(data: &mut [u8]) {
    // Adobe RGB's encoded exponent is 563/256. Both gamuts use D65,
    // so the linear primary transform leaves the green channel unchanged.
    let linear: [f64; 256] = std::array::from_fn(|i| (i as f64 / 255.).powf(563. / 256.));
    let encode = |v: f64| {
        let srgb = if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        };
        (srgb * 255.).round() as u8
    };
    for pixel in data.as_chunks_mut::<4>().0 {
        let [r, g, b, _] = pixel.map(|value| linear[usize::from(value)]);
        pixel[0] = encode(1.398283 * r - 0.398283 * g);
        pixel[1] = encode(g);
        pixel[2] = encode(1.04294 * b - 0.04294 * g);
    }
}

/// A RIFF container whose form type is `WEBP` — the WHATWG mime-sniffing
/// signature `createImageBitmap` goes by.
fn is_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP"
}

/// An ISO-BMFF `ftyp` box whose major brand is `avif` or `avis`.
fn is_avif(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis")
}

/// `createImageBitmap` on a WebP: 8-bit RGBA, top-down, lossy (VP8, with or
/// without an `ALPH` plane) or lossless (VP8L).
///
/// Exact, not merely close: `image-webp` upsamples the lossy chroma with the
/// same "fancy" filter and fixed-point YUV→RGB as libwebp, which is what
/// Chromium decodes with, and `tests/loaders_webp.rs` checks every WebP image
/// in the three.js examples against Chromium's own decode byte for byte. An
/// animated WebP gives its first frame, as `createImageBitmap` does; no
/// three.js asset is animated, so that case is untested.
pub(crate) fn decode_webp(path: &Path, bytes: &[u8]) -> Result<crate::textures::Image, Error> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))
        .map_err(|e| Error::image(path, e.to_string()))?;
    let (width, height) = decoder.dimensions();
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| Error::image(path, "the WebP is too large to decode"))?;
    let mut buffer = vec![0; size];
    decoder
        .read_image(&mut buffer)
        .map_err(|e| Error::image(path, e.to_string()))?;

    // `read_image` writes RGB when the image has no alpha, RGBA when it has.
    let data = if decoder.has_alpha() {
        buffer
    } else {
        let mut out = Vec::with_capacity(buffer.len() / 3 * 4);
        for pixel in buffer.as_chunks::<3>().0 {
            out.extend_from_slice(pixel);
            out.push(255);
        }
        out
    };

    Ok(crate::textures::Image {
        width,
        height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adobe_rgb_conversion_preserves_alpha_and_clips_out_of_gamut_values() {
        let mut pixels = [128, 64, 32, 17, 0, 255, 0, 127, 255, 255, 255, 255];
        adobe_rgb_to_srgb(&mut pixels);
        assert_eq!(
            pixels,
            [146, 62, 23, 17, 0, 255, 0, 127, 255, 255, 255, 255]
        );
    }

    #[test]
    fn adobe_rgb_rejects_broken_tag_directories() {
        let mut profile = [0u8; 144];
        profile[..4].copy_from_slice(&144u32.to_be_bytes());
        profile[16..24].copy_from_slice(b"RGB XYZ ");
        profile[36..40].copy_from_slice(b"acsp");
        profile[128..132].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(!is_adobe_rgb(&profile));
        profile[128..132].copy_from_slice(&1u32.to_be_bytes());
        profile[132..136].copy_from_slice(b"rTRC");
        profile[136..144].fill(255);
        assert!(!is_adobe_rgb(&profile));
        assert!(!is_adobe_rgb(b"Adobe RGB (1998)"));
    }

    /// A 1×1 lossless WebP of opaque (255, 0, 0), as libwebp writes it.
    const RED_LOSSLESS: [u8; 36] = [
        0x52, 0x49, 0x46, 0x46, 0x1c, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x4c, 0x0f, 0x00, 0x00, 0x00, 0x2f, 0x00, 0x00, 0x00, 0x00, 0x07, 0x10, 0xfd, 0x8f, 0xfe,
        0x07, 0x22, 0xa2, 0xff, 0x01, 0x00,
    ];

    #[test]
    fn webp_is_sniffed_and_decoded() {
        assert!(is_webp(&RED_LOSSLESS));
        for texture in [
            TextureLoader::new().from_bytes(&RED_LOSSLESS, Some("image/webp")),
            TextureLoader::new().from_bytes(&RED_LOSSLESS, None),
        ] {
            let texture = texture.unwrap();
            assert_eq!(texture.size(), (1, 1));
            assert_eq!(
                texture.borrow().data.as_deref(),
                Some(&[255, 0, 0, 255][..])
            );
        }
    }

    #[test]
    fn avif_is_refused_by_name() {
        let header = b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf";
        assert!(is_avif(header));
        let error = TextureLoader::new()
            .from_bytes(header, Some("image/avif"))
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains("AVIF"), "{error}");
    }
}
