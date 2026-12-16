//! Port of `three.js/src/textures/CubeTexture.js` + the `Texture.js` fields the
//! WebGPU backend reads (rung 3 subset).
//!
//! Handle semantics match JS object identity: the example hands the same
//! `CubeTexture` to `scene.background` and to `material.envMap`, and the
//! renderer must upload it once.

use std::cell::Ref;

use super::texture::MinFilter;
use super::{TextureFilter, TextureId, TextureType};
use crate::math::ColorSpace;
use std::cell::RefCell;
use std::rc::Rc;

/// `three.js/src/constants.js` texture mappings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Mapping {
    /// `CubeReflectionMapping`.
    CubeReflection,
    /// `CubeRefractionMapping`.
    CubeRefraction,
}

/// One image of `CubeTexture.images`, top-down — what `ImageLoader` hands the
/// backend after the browser has decoded the PNG, or the `DataTexture`
/// `HDRCubeTextureLoader` builds per face.
///
/// `data` is in the texture's own format, not always RGBA8: an
/// `HDRCubeTextureLoader` face is four binary16 channels per texel, eight
/// bytes. The owning [`CubeTexture`]'s `texture_type` says which, and the
/// upload takes its stride from the format rather than assuming four bytes.
#[derive(Clone)]
pub struct Image {
    /// The face width, in texels.
    pub width: u32,
    /// The face height, in texels.
    pub height: u32,
    /// The decoded texel bytes, in the owning texture's format.
    pub data: Vec<u8>,
}

impl Image {
    /// An RGBA8 face, the `UnsignedByteType` default.
    pub fn rgba8(width: u32, height: u32, data: Vec<u8>) -> Self {
        assert_eq!(
            data.len() as u32,
            width * height * 4,
            "three-rs: an RGBA8 cube face holds four bytes per texel"
        );
        Self {
            width,
            height,
            data,
        }
    }

    /// An `rgba16float` face from one binary16 bit pattern per channel — what
    /// [`HdrData::HalfFloat`](crate::loaders::HdrData::HalfFloat) holds.
    pub fn rgba16float(width: u32, height: u32, data: &[u16]) -> Self {
        assert_eq!(
            data.len() as u32,
            width * height * 4,
            "three-rs: an rgba16float cube face holds four halves per texel"
        );
        Self {
            width,
            height,
            data: bytemuck::cast_slice(data).to_vec(),
        }
    }
}

/// The state behind a [`CubeTexture`] handle.
#[derive(Debug)]
pub struct CubeTextureInner {
    /// `CubeTexture.images`, in the order px, nx, py, ny, pz, nz.
    pub images: Vec<Image>,
    /// `texture.mapping`.
    pub mapping: Mapping,
    /// `texture.colorSpace`.
    pub color_space: ColorSpace,
    /// `Texture.type` — `UnsignedByteType` for a PNG cube, `HalfFloatType` for
    /// the one `HDRCubeTextureLoader` builds.
    pub texture_type: TextureType,
    /// `CubeTexture` overwrites `Texture.flipY` with `false`.
    pub flip_y: bool,
    /// `Texture.mipmaps`. For an *uncompressed* cube texture three.js uses
    /// this array for the mips **only** — level 0 stays in `images` — so entry
    /// `j` here is mip level `j + 1`, and each entry is six faces in the same
    /// px, nx, py, ny, pz, nz order as `images`
    /// (`WebGPUTextureUtils._copyCubeMapToTexture()`, which copies
    /// `mipmaps[ j ].images[ i ]` to `mipLevel = j + 1`).
    pub mipmaps: Vec<Vec<Image>>,
    /// `Texture.generateMipmaps`, `true` by default.
    pub generate_mipmaps: bool,
    /// Increments once after a complete CubeCamera capture.
    pub pmrem_version: u64,
    /// `Texture.anisotropy`.
    pub anisotropy: u16,
    /// `texture.magFilter`.
    pub mag_filter: TextureFilter,
    /// `texture.minFilter`.
    pub min_filter: MinFilter,
    pub(crate) gpu: Option<wgpu::Texture>,
}

/// Cloning is a handle copy.
#[derive(Clone)]
pub struct CubeTexture(Rc<RefCell<CubeTextureInner>>, TextureId);

/// The id is identity, not content: leaving it out keeps the `Debug` of a
/// binding description — what `examples/dump_wgsl.rs` prints beside the WGSL —
/// a function of the texture itself.
impl std::fmt::Debug for CubeTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("CubeTexture").field(&self.0).finish()
    }
}

impl CubeTexture {
    /// `cubeTexture.dispose()` — drops this handle, and nothing more: a texture
    /// handle is an `Rc`, so the renderer frees the GPU side once every handle
    /// is gone, at the top of the next render (`docs/scene-graph.md`,
    /// "Identity and eviction"). Dropping the handle does the same; this
    /// exists so three.js code ports line for line.
    pub fn dispose(self) {}

    /// `new CubeTexture()`: `CubeReflectionMapping`, `ClampToEdgeWrapping`,
    /// `LinearFilter` / `LinearMipmapLinearFilter`, `RGBAFormat`,
    /// `UnsignedByteType`, `NoColorSpace`, `flipY = false`.
    pub fn new(images: Vec<Image>) -> Self {
        Self(
            Rc::new(RefCell::new(CubeTextureInner {
                images,
                mapping: Mapping::CubeReflection,
                color_space: ColorSpace::NoColorSpace,
                texture_type: TextureType::UnsignedByte,
                flip_y: false,
                mipmaps: Vec::new(),
                generate_mipmaps: true,
                pmrem_version: 0,
                anisotropy: 1,
                mag_filter: TextureFilter::Linear,
                min_filter: MinFilter::LinearMipmapLinear,
                gpu: None,
            })),
            TextureId::next(),
        )
    }

    /// `new CubeRenderTarget( size ).texture` — six faces of the right shape
    /// and no pixels, to be rendered into rather than uploaded.
    ///
    /// `generateMipmaps` is false and both filters are `LinearFilter`, which is
    /// what `fromEquirectangularTexture` copies off an `HDRLoader` texture, and
    /// what three's own dump of `webgpu_postprocessing_bloom_emissive` shows:
    /// the 512² cube it converts the 1024×512 HDR into has `mipLevelCount: 1`.
    pub fn render_target(size: u32, texture_type: TextureType) -> Self {
        let face = Image {
            width: size,
            height: size,
            data: Vec::new(),
        };
        let texture = Self::new(vec![face; 6]);
        {
            let mut inner = texture.0.borrow_mut();
            inner.texture_type = texture_type;
            inner.generate_mipmaps = false;
            inner.min_filter = MinFilter::Linear;
            inner.mag_filter = TextureFilter::Linear;
        }
        texture
    }

    /// `PMREMGenerator._createRenderTarget( size, generateMipmaps, … )` — a
    /// `HalfFloatType` cube render target with `LinearMipmapLinearFilter`.
    ///
    /// `levels` is the number of mip levels the GPU texture gets:
    ///
    /// * `Some( n )` is `_allocateTarget()`'s PMREM, whose `texture.mipmaps`
    ///   lists one `{ width: size >> lod }` per prefiltered level. Three's
    ///   render-target cube counts level 0 in that list; this port's
    ///   [`CubeTextureInner::mipmaps`] never does, so it holds `n - 1` entries.
    ///   Each level is rendered, none is generated.
    /// * `None` is `_getSourceTarget()`'s `generateMipmaps: true`: the full
    ///   chain, box-filtered from level 0 once its six faces are drawn.
    pub(crate) fn pmrem_render_target(size: u32, levels: Option<u32>) -> Self {
        let texture = Self::render_target(size, TextureType::HalfFloat);
        {
            let mut inner = texture.0.borrow_mut();
            inner.min_filter = MinFilter::LinearMipmapLinear;
            match levels {
                Some(levels) => {
                    inner.mipmaps = (1..levels)
                        .map(|lod| {
                            let face = Image {
                                width: size >> lod,
                                height: size >> lod,
                                data: Vec::new(),
                            };
                            vec![face; 6]
                        })
                        .collect();
                }
                None => inner.generate_mipmaps = true,
            }
        }
        texture
    }

    /// `texture.colorSpace = value`.
    pub fn set_color_space(&self, color_space: ColorSpace) {
        self.0.borrow_mut().color_space = color_space;
    }

    /// `texture.colorSpace`.
    pub fn color_space(&self) -> ColorSpace {
        self.0.borrow().color_space
    }

    /// `texture.mapping`.
    pub fn mapping(&self) -> Mapping {
        self.0.borrow().mapping
    }

    /// `texture.type = HalfFloatType`, with the filters and mip policy
    /// `HDRCubeTextureLoader` sets alongside it left to the caller.
    pub fn set_texture_type(&self, texture_type: TextureType) -> Result<(), crate::error::Error> {
        if !texture_type.is_color() {
            return Err(crate::error::Error::UnsupportedTextureType {
                what: "colour",
                texture_type,
            });
        }
        self.0.borrow_mut().texture_type = texture_type;
        Ok(())
    }

    /// `texture.type`.
    pub fn texture_type(&self) -> TextureType {
        self.0.borrow().texture_type
    }

    /// Current source revision shared by all handles to this cube.
    pub fn pmrem_version(&self) -> u64 {
        self.0.borrow().pmrem_version
    }

    /// Mark all prefiltered environments derived from this cube as stale.
    pub fn set_needs_pmrem_update(&self) {
        let mut inner = self.0.borrow_mut();
        inner.pmrem_version = inner.pmrem_version.wrapping_add(1);
    }

    /// `texture.generateMipmaps = value`.
    pub fn set_generate_mipmaps(&self, generate_mipmaps: bool) {
        self.0.borrow_mut().generate_mipmaps = generate_mipmaps;
    }

    /// `texture.mipmaps = [ … ]` — hand-authored mip levels, level 1 first.
    ///
    /// Each entry is the six faces of one level, in the `images` order; the
    /// page that uses this (`webgpu_materials_cubemap_mipmaps`) loads each
    /// level as its own `CubeTexture` and assigns `texture.mipmaps` the list
    /// of them after `shift()`-ing level 0 into `images`.
    pub fn set_mipmaps(&self, mipmaps: Vec<Vec<Image>>) {
        assert!(
            mipmaps.iter().all(|level| level.len() == 6),
            "three-rs: a cube mip level has six faces"
        );
        self.0.borrow_mut().mipmaps = mipmaps;
    }

    /// `texture.clone()` — a **new** texture (new id, so its own GPU
    /// resource) over the same decoded faces, carrying every flag across, as
    /// `Texture.copy()` does. Distinct from `Clone`, which is three.js'
    /// object identity: the same texture under another name.
    pub fn clone_texture(&self) -> Self {
        let inner = self.0.borrow();
        Self(
            Rc::new(RefCell::new(CubeTextureInner {
                images: inner.images.clone(),
                mapping: inner.mapping,
                color_space: inner.color_space,
                texture_type: inner.texture_type,
                flip_y: inner.flip_y,
                mipmaps: inner.mipmaps.clone(),
                generate_mipmaps: inner.generate_mipmaps,
                pmrem_version: inner.pmrem_version,
                anisotropy: inner.anisotropy,
                mag_filter: inner.mag_filter,
                min_filter: inner.min_filter,
                gpu: None,
            })),
            TextureId::next(),
        )
    }

    /// `texture.minFilter` / `texture.magFilter`.
    pub fn set_filters(&self, min_filter: MinFilter, mag_filter: TextureFilter) {
        let mut inner = self.0.borrow_mut();
        inner.min_filter = min_filter;
        inner.mag_filter = mag_filter;
    }

    /// `WebGPUTextureUtils.getFormat()` for `RGBAFormat` plus the texture's
    /// type: the sRGB transfer function is applied by the GPU on sample, which
    /// is why `WGSLNodeBuilder.needsToWorkingColorSpace()` stays `false` and no
    /// colour-space node appears in the generated WGSL.
    ///
    /// `HalfFloatType` has no sRGB variant and never wants one — the HDR faces
    /// are `LinearSRGBColorSpace`, i.e. the working space itself.
    pub fn gpu_format(&self) -> wgpu::TextureFormat {
        match self.texture_type() {
            TextureType::HalfFloat => wgpu::TextureFormat::Rgba16Float,
            _ => match self.color_space() {
                ColorSpace::Srgb => wgpu::TextureFormat::Rgba8UnormSrgb,
                ColorSpace::NoColorSpace | ColorSpace::LinearSrgb => {
                    wgpu::TextureFormat::Rgba8Unorm
                }
            },
        }
    }

    /// `Textures.getMipLevels()`, plus the `isCubeTexture` correction beside
    /// its call site in `Textures.updateTexture()`.
    ///
    /// `needsMipmaps()` is `generateMipmaps === true || mipmaps.length > 0`, so
    /// a texture with hand-supplied levels is mipmapped even with
    /// `generateMipmaps = false`. `getMipLevels()` then returns
    /// `mipmaps.length`, which for an uncompressed cube counts the mips only —
    /// hence `if ( texture.isCubeTexture && texture.mipmaps.length > 0 )
    /// options.levels ++`, the `+ 1` for level 0. Nine levels for the
    /// `angus` 256² cube with its eight hand-authored mips, which is what
    /// three.js' own descriptor says.
    pub fn mip_level_count(&self) -> u32 {
        let inner = self.0.borrow();
        if !inner.mipmaps.is_empty() {
            return inner.mipmaps.len() as u32 + 1;
        }
        if !inner.generate_mipmaps {
            return 1;
        }
        let size = inner.images[0].width.max(inner.images[0].height) as f64;
        size.log2().floor() as u32 + 1
    }

    /// `( image.width, image.height )` of face 0.
    pub fn size(&self) -> (u32, u32) {
        let inner = self.0.borrow();
        (inner.images[0].width, inner.images[0].height)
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

    /// The faces and the flags, as `Texture::borrow()` gives them — enough to
    /// assert the upload's stride, face order and row order without a GPU.
    pub fn borrow(&self) -> Ref<'_, CubeTextureInner> {
        self.0.borrow()
    }

    pub(crate) fn inner(&self) -> &RefCell<CubeTextureInner> {
        &self.0
    }
}

/// As `TextureInner`: six decoded faces are six megabyte buffers.
impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("data", &super::texture::DataLen(self.data.len()))
            .finish()
    }
}
