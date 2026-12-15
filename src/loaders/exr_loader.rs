//! The linear RGB(A) half-float path of three.js EXRLoader.
//! Decode in memory so browser examples use the same asset store as native ones.
use crate::{
    error::Error as LoadError,
    math::ColorSpace,
    textures::{MinFilter, Texture, TextureFilter},
};
use exr::prelude::*;
use std::io::Cursor;
use std::path::Path;

/// Decode the largest resolution of the first flat RGB(A) layer.
#[derive(Default, Clone, Copy, Debug)]
pub struct ExrLoader;

impl ExrLoader {
    /// Read from the asset store and retain the filename on decode errors.
    pub fn load(&self, path: impl AsRef<Path>) -> std::result::Result<Texture, LoadError> {
        let path = path.as_ref();
        let bytes = crate::io::read(path)?;
        self.parse(&bytes)
            .map_err(|e| LoadError::image(path, e.to_string()))
    }

    /// Decode linear RGB, supplying opaque alpha if the file omits it.
    pub fn parse(&self, bytes: &[u8]) -> exr::error::Result<Texture> {
        // The decoder's create closure cannot return a Result. Bound allocation
        // before entering it, including dimensions in every candidate layer.
        let meta = MetaData::read_from_buffered(bytes, false)?;
        for h in &meta.headers {
            if h.layer_size.width().saturating_mul(h.layer_size.height()) > 4096 * 4096 {
                return Err(exr::error::Error::NotSupported(
                    "EXR layer exceeds 16M pixels".into(),
                ));
            }
        }
        let image = read()
            .no_deep_data()
            .largest_resolution_level()
            .rgba_channels(
                |size, _| (size, vec![0u16; size.area() * 4]),
                |(size, pixels), pos, (r, g, b, a): (f16, f16, f16, f16)| {
                    // EXR stores the top row first. EXRLoader reverses rows
                    // in the output buffer, then leaves texture.flipY false.
                    let offset = ((size.height() - 1 - pos.y()) * size.width() + pos.x()) * 4;
                    pixels[offset..offset + 4].copy_from_slice(&[
                        r.to_bits(),
                        g.to_bits(),
                        b.to_bits(),
                        a.to_bits(),
                    ]);
                },
            )
            .first_valid_layer()
            .all_attributes()
            .non_parallel()
            .from_buffered(Cursor::new(bytes))?;
        let (size, pixels) = image.layer_data.channel_data.pixels;
        let texture = Texture::data_rgba16float(size.width() as u32, size.height() as u32, &pixels);
        texture.set_color_space(ColorSpace::LinearSrgb);
        texture.set_flip_y(false);
        texture.set_generate_mipmaps(false);
        texture.set_min_filter(MinFilter::Linear);
        texture.set_mag_filter(TextureFilter::Linear);
        Ok(texture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverses_the_rows_once_and_supplies_missing_alpha() {
        let rows = SpecificChannels::rgb(|p: Vec2<usize>| {
            (if p.y() == 0 { 0.25f32 } else { 3.5f32 }, -0.5f32, 0.0f32)
        });
        let source = Image::from_channels((1, 2), rows);
        let mut bytes = Cursor::new(Vec::new());
        source
            .write()
            .non_parallel()
            .to_buffered(&mut bytes)
            .unwrap();
        let map = ExrLoader.parse(bytes.get_ref()).unwrap();
        assert_eq!(map.size(), (1, 2));
        assert_eq!(map.format(), wgpu::TextureFormat::Rgba16Float);
        let expected =
            [3.5f32, -0.5, 0., 1., 0.25, -0.5, 0., 1.].map(|n| f16::from_f32(n).to_bits());
        let image = map.borrow_mut_inner();
        assert!(!image.flip_y);
        assert_eq!(
            image.data.as_deref().unwrap(),
            bytemuck::cast_slice::<u16, u8>(&expected)
        );
        assert!(ExrLoader.parse(&bytes.get_ref()[..32]).is_err());
    }
}
