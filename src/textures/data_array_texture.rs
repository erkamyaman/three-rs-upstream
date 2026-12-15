//! Port of `three.js/src/textures/DataArrayTexture.js` — the morph-target data
//! texture (`Morph.js`' `getEntry()`), and unsigned-byte red array layers.

use super::TextureId;
use std::cell::{Ref, RefCell};
use std::rc::Rc;

/// The state behind a [`DataArrayTexture`] handle.
pub struct DataArrayTextureInner {
    /// `new Float32Array( width * height * 4 * depth )` — one RGBA texel per
    /// vertex datum, layer-major.
    pub data: Vec<f32>,
    /// `image.width`.
    pub width: u32,
    /// `image.height`.
    pub height: u32,
    /// `image.depth` — the array layer count, i.e. the morph-target count.
    pub depth: u32,
    pub(crate) gpu: Option<wgpu::Texture>,
}

/// Cloning is a handle copy, as in JS.
#[derive(Clone)]
pub struct DataArrayTexture(Rc<RefCell<DataArrayTextureInner>>, TextureId);

/// The id is identity, not content: leaving it out keeps the `Debug` of a
/// binding description — what `examples/dump_wgsl.rs` prints beside the WGSL —
/// a function of the texture itself.
impl std::fmt::Debug for DataArrayTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("DataArrayTexture").field(&self.0).finish()
    }
}

impl DataArrayTexture {
    /// `dataArrayTexture.dispose()` — drops this handle, and nothing more: a texture
    /// handle is an `Rc`, so the renderer frees the GPU side once every handle
    /// is gone, at the top of the next render (`docs/scene-graph.md`,
    /// "Identity and eviction"). Dropping the handle does the same; this
    /// exists so three.js code ports line for line.
    pub fn dispose(self) {}

    /// `new DataArrayTexture( data, width, height, depth )` with
    /// `texture.type = FloatType` — `rgba32float` on the GPU. `NearestFilter`
    /// and no mipmaps, and the shader only ever `textureLoad`s it, so there is
    /// no sampler binding at all.
    pub fn new(data: Vec<f32>, width: u32, height: u32, depth: u32) -> Self {
        Self(
            Rc::new(RefCell::new(DataArrayTextureInner {
                data,
                width,
                height,
                depth,
                gpu: None,
            })),
            TextureId::next(),
        )
    }

    /// `texture.id` — unique per texture, stable for its lifetime.
    pub fn id(&self) -> usize {
        self.1.get()
    }

    /// The handle's liveness, without the handle; see [`TextureOwner`].
    ///
    /// [`TextureOwner`]: super::TextureOwner
    pub(crate) fn owner(&self) -> super::TextureOwner {
        Rc::downgrade(&self.0) as super::TextureOwner
    }

    /// Borrows the texture's data, width, height and depth.
    pub fn borrow(&self) -> Ref<'_, DataArrayTextureInner> {
        self.0.borrow()
    }

    /// `( image.width, image.height, image.depth )`.
    pub fn size(&self) -> (u32, u32, u32) {
        let inner = self.0.borrow();
        (inner.width, inner.height, inner.depth)
    }

    pub(crate) fn set_gpu(&self, gpu: wgpu::Texture) {
        self.0.borrow_mut().gpu = Some(gpu);
    }

    pub(crate) fn has_gpu(&self) -> bool {
        self.0.borrow().gpu.is_some()
    }

    /// Runs `f` with the uploaded GPU texture. Panics if the texture has not
    /// been uploaded yet.
    pub fn with_gpu<R>(&self, f: impl FnOnce(&wgpu::Texture) -> R) -> R {
        let inner = self.0.borrow();
        f(inner
            .gpu
            .as_ref()
            .expect("three-rs: data array texture not uploaded"))
    }
}

/// As `TextureInner`: the morph data is one `f32` per vertex datum and has no
/// place in a debug dump.
impl std::fmt::Debug for DataArrayTextureInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataArrayTextureInner")
            .field("data", &super::texture::DataLen(self.data.len()))
            .field("width", &self.width)
            .field("height", &self.height)
            .field("depth", &self.depth)
            .field("gpu", &self.gpu)
            .finish()
    }
}

impl super::Texture {
    /// An unsigned-byte RedFormat DataArrayTexture. Each layer is one
    /// contiguous width-by-height plane. Nearest filtering uses textureLoad.
    pub fn data_array_r8(width: u32, height: u32, depth: u32, data: Vec<u8>) -> Self {
        assert!(width > 0 && height > 0 && depth > 0, "empty texture array");
        let length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(depth as usize));
        assert_eq!(
            length,
            Some(data.len()),
            "expected one byte per array texel"
        );
        let texture = Self::new(width, height, None);
        {
            let mut inner = texture.borrow_mut_inner();
            inner.depth = depth;
            inner.format = wgpu::TextureFormat::R8Unorm;
            inner.flip_y = false;
            inner.generate_mipmaps = false;
            inner.min_filter = super::MinFilter::Nearest;
            inner.mag_filter = super::TextureFilter::Nearest;
            inner.mipmaps.push(super::Mipmap {
                width,
                height,
                data,
            });
        }
        texture
    }
}

#[cfg(test)]
mod tests {
    use super::super::Texture;
    #[test]
    fn array_upload_uses_all_layers_and_updates_the_actual_mip() {
        let texture = Texture::data_array_r8(2, 1, 3, vec![0; 6]);
        assert!(texture.is_unfilterable());
        assert!(texture.is_array());
        assert_eq!(texture.data_len(), 6);
        texture.set_data(vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(texture.borrow().mipmaps[0].data, [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    #[should_panic(expected = "use texture_array")]
    fn array_sampling_without_a_layer_fails_before_shader_generation() {
        let map = Texture::data_array_r8(1, 1, 2, vec![100, 200]);
        let _ = crate::nodes::tsl::texture(&map);
    }

    #[test]
    #[should_panic(expected = "one byte per array texel")]
    fn truncated_array_is_rejected_before_gpu_upload() {
        Texture::data_array_r8(2, 1, 3, vec![0; 5]);
    }
}
