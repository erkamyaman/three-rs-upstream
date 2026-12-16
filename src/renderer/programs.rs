//! The renderer's half of the node system: turning a built `NodeProgram` into
//! wgpu shader modules, bind-group layouts, a pipeline and, per draw, the bind
//! groups and uniform bytes. This is `WebGPUPipelineUtils` +
//! `WebGPUBindingUtils` + `Bindings.updateBinding()`, generically driven by the
//! descriptors the node builder produced — there is nothing per-material here.

use crate::materials::{DepthFunc, Side};
use crate::math::{Color, Matrix3, Matrix4, Vector2, Vector3, Vector4};
use crate::nodes::wgsl::TextureKind;
use crate::nodes::{BindingDesc, BufferSource, NodeProgram, Type, UniformMember, UniformSource};

/// Everything about a pass that the pipeline has to bake in, beyond the shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RenderState {
    pub color_format: wgpu::TextureFormat,
    /// How many colour attachments the pass has — `renderTarget.textures.length`,
    /// 1 for everything but an MRT pass. The fragment stage declares one
    /// `@location` per attachment, so a pipeline with the wrong count is a
    /// validation error rather than wrong pixels; it is part of the key for the
    /// same reason the format is.
    pub color_attachments: u32,
    /// One entry per colour attachment **past the first**: its format and the
    /// blend state `MRTNode.getBlendMode( texture.name )` gives it.
    ///
    /// Three sizes the `targets` array from `renderObject.context.textures` and
    /// takes each entry's format from that texture, so an MRT whose attachments
    /// have different types — `webgpu_postprocessing_bloom_emissive`'s
    /// `rgba16float` colour beside an `rgba8unorm` emissive — is one pipeline
    /// with two different target formats. A fixed array keeps `RenderState`
    /// `Copy` and part of the pipeline key; `MAX_EXTRA_COLOR_ATTACHMENTS` is
    /// the port's ceiling, not WebGPU's (which is 8).
    pub extra_color_targets: [Option<ExtraColorTarget>; MAX_EXTRA_COLOR_ATTACHMENTS],
    pub depth_format: Option<wgpu::TextureFormat>,
    pub sample_count: u32,
    pub side: Side,
    pub depth_test: bool,
    pub depth_write: bool,
    /// `Material.depthFunc`, read only while `depth_test` is on.
    pub depth_func: DepthFunc,
    /// `Material.colorWrite` — every attachment's write mask, all channels or
    /// none.
    pub color_write: bool,
    /// The stencil half of `depthStencil`, set only on a pass whose depth
    /// format has a stencil aspect (`renderObject.context.stencil`): the
    /// material's face while `stencilWrite` is on (`None` is WebGPU's default
    /// face), used for front and back alike.
    pub stencil_face: Option<wgpu::StencilFaceState>,
    /// `Material.stencilFuncMask` on a stencil pass, 0 otherwise.
    pub stencil_read_mask: u32,
    /// `Material.stencilWriteMask` on a stencil pass, 0 otherwise.
    pub stencil_write_mask: u32,
    /// `Material.alphaToCoverage`; the pipeline enables it only on a
    /// multisampled target, as `createRenderPipeline()` does.
    pub alpha_to_coverage: bool,
    /// `WebGPUPipelineUtils.createRenderPipeline()`'s `materialBlending`, i.e.
    /// `MeshBasicNodeMaterial::blend_state()`. Part of the key because an
    /// additive and an opaque pipeline share one program.
    pub blend: Option<wgpu::BlendState>,
    /// `WebGPUUtils.getPrimitiveTopology( object, material )`. It comes from
    /// the *object*, not the material, so one `LineBasicNodeMaterial` shared by
    /// a `Line` and a `LineSegments` needs two pipelines off one program —
    /// which is exactly why this is part of the key.
    pub topology: wgpu::PrimitiveTopology,
    /// `_getPrimitiveState()`: set only for an indexed `Line` that is not a
    /// `LineSegments`, from the index array's type.
    pub strip_index_format: Option<wgpu::IndexFormat>,
}

/// How many colour attachments past the first a pass may have here.
pub const MAX_EXTRA_COLOR_ATTACHMENTS: usize = 3;

/// One MRT colour attachment past the first, as the pipeline descriptor wants
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtraColorTarget {
    pub format: wgpu::TextureFormat,
    pub blend: Option<wgpu::BlendState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub program: u64,
    pub state: RenderState,
}

/// A compiled material: the two shader modules plus the layouts its bind groups
/// are built against — `NodeBuilderState`'s compiled half, shared by every
/// render object whose `cache_key` matches.
///
/// Deliberately *not* the `NodeProgram` it was compiled from. A binding
/// description names a texture and an instanced attribute's array; holding the
/// first-seen draw's copy here would keep those alive for the life of the
/// renderer (#56) and, worse, would be the wrong copy for the second material
/// that hashes to this program. The descriptions the per-draw resolution needs
/// live with the material that owns them, in `Renderer::node_builder_states`.
pub struct Program {
    vertex_module: wgpu::ShaderModule,
    fragment_module: wgpu::ShaderModule,
    pub layouts: Vec<wgpu::BindGroupLayout>,
    pipeline_layout: wgpu::PipelineLayout,
    /// `WebGPUAttributeUtils.createShaderVertexBuffers()`'s result, shape only:
    /// stride, step mode and attributes per buffer, with the buffer itself —
    /// the `Rc<InstanceBuffer>` a `VertexBufferDesc` carries — left behind.
    vertex_layouts: Vec<VertexLayout>,
}

/// One `GPUVertexBufferLayout` as the pipeline bakes it in.
struct VertexLayout {
    array_stride: u64,
    step_mode: wgpu::VertexStepMode,
    attributes: Vec<wgpu::VertexAttribute>,
}

/// A generated module as the device is given it.
///
/// The builder writes three's `enable subgroups;` when a stage uses the
/// subgroup functions, and a browser requires it. naga 30 parses the
/// directive but refuses it as not yet implemented
/// (`front/wgsl/parse/directive/enable_extension.rs`), and gates the
/// subgroup builtins on the device's `SUBGROUP` capability instead — so a
/// native build drops the line, and only that line, before naga sees it.
fn wgsl_source(wgsl: &str) -> wgpu::ShaderSource<'static> {
    #[cfg(not(target_arch = "wasm32"))]
    let wgsl = wgsl.replacen("enable subgroups;\n", "", 1);
    #[cfg(target_arch = "wasm32")]
    let wgsl = wgsl.to_string();
    wgpu::ShaderSource::Wgsl(wgsl.into())
}

impl Program {
    pub fn new(device: &wgpu::Device, node: &NodeProgram) -> Self {
        let vertex_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("three-rs vertex"),
            source: wgsl_source(&node.vertex_wgsl),
        });
        let fragment_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("three-rs fragment"),
            source: wgsl_source(&node.fragment_wgsl),
        });

        let layouts: Vec<wgpu::BindGroupLayout> = node
            .groups
            .iter()
            .map(|bindings| {
                let entries: Vec<wgpu::BindGroupLayoutEntry> = bindings
                    .iter()
                    .enumerate()
                    .map(|(binding, desc)| layout_entry(binding as u32, desc))
                    .collect();
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("three-rs bindings"),
                    entries: &entries,
                })
            })
            .collect();

        let refs: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(Some).collect();
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("three-rs pipeline layout"),
            bind_group_layouts: &refs,
            immediate_size: 0,
        });

        // `WebGPUAttributeUtils.createShaderVertexBuffers()`: the attributes
        // grouped into buffers — one per geometry attribute or interleaved
        // buffer, one per instanced buffer, in first-use order. The layouts are computed from the same
        // `AttributeSlot`s the renderer binds from, so a slot and its buffer
        // cannot disagree.
        let vertex_layouts = node
            .vertex_buffers()
            .iter()
            .map(|desc| VertexLayout {
                array_stride: desc.array_stride,
                step_mode: if desc.instanced {
                    wgpu::VertexStepMode::Instance
                } else {
                    wgpu::VertexStepMode::Vertex
                },
                attributes: desc
                    .attributes
                    .iter()
                    .map(|(location, _, offset, format)| wgpu::VertexAttribute {
                        format: *format,
                        offset: *offset,
                        shader_location: *location,
                    })
                    .collect(),
            })
            .collect();

        Self {
            vertex_module,
            fragment_module,
            layouts,
            pipeline_layout,
            vertex_layouts,
        }
    }

    /// `WebGPUPipelineUtils.createRenderPipeline()`.
    pub fn create_pipeline(
        &self,
        device: &wgpu::Device,
        state: RenderState,
    ) -> wgpu::RenderPipeline {
        let buffers: Vec<Option<wgpu::VertexBufferLayout>> = self
            .vertex_layouts
            .iter()
            .map(|layout| {
                Some(wgpu::VertexBufferLayout {
                    array_stride: layout.array_stride,
                    step_mode: layout.step_mode,
                    attributes: layout.attributes.as_slice(),
                })
            })
            .collect();

        let targets: Vec<Option<wgpu::ColorTargetState>> = (0..state.color_attachments)
            .map(|i| {
                // Attachment 0 is the material's own format and blending;
                // `MRTNode.blendModes.output` is `MaterialBlending`, which
                // resolves to exactly that. Every attachment past it carries
                // its own format and whatever `setBlendMode` gave it.
                let extra = (i > 0)
                    .then(|| state.extra_color_targets[i as usize - 1])
                    .flatten();
                Some(wgpu::ColorTargetState {
                    format: extra.map_or(state.color_format, |extra| extra.format),
                    // `undefined` for an opaque `NormalBlending` material, which
                    // is every rung up to 9; see `materials::blending`.
                    blend: extra.map_or(state.blend, |extra| extra.blend),
                    // `_getColorWriteMask()`, the same on every attachment.
                    write_mask: if state.color_write {
                        wgpu::ColorWrites::ALL
                    } else {
                        wgpu::ColorWrites::empty()
                    },
                })
            })
            .collect();

        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("three-rs pipeline"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.vertex_module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.fragment_module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                // One target per colour attachment. `MRTNode.blendModes` gives
                // three a per-output blend — `MaterialBlending` for `output`
                // and `NoBlending` for the rest — but every MRT material on
                // this ladder is opaque, where both resolve to no blend state
                // at all, so the material's own is used for each.
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState {
                topology: state.topology,
                strip_index_format: state.strip_index_format,
                // `_getPrimitiveState()`: `FrontSide` → CCW front faces,
                // `BackSide` → CW, both culling the back face.
                front_face: match state.side {
                    Side::Front | Side::Double => wgpu::FrontFace::Ccw,
                    Side::Back => wgpu::FrontFace::Cw,
                },
                // `DoubleSide` → `cullMode: 'none'`.
                cull_mode: match state.side {
                    Side::Double => None,
                    _ => Some(wgpu::Face::Back),
                },
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: state.depth_format.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(state.depth_write),
                // `_getDepthCompare()`: `Material.depthFunc` one-to-one,
                // and `'always'` with `depthTest` off.
                depth_compare: Some(if state.depth_test {
                    match state.depth_func {
                        DepthFunc::Never => wgpu::CompareFunction::Never,
                        DepthFunc::Always => wgpu::CompareFunction::Always,
                        DepthFunc::Less => wgpu::CompareFunction::Less,
                        DepthFunc::LessEqual => wgpu::CompareFunction::LessEqual,
                        DepthFunc::Equal => wgpu::CompareFunction::Equal,
                        DepthFunc::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
                        DepthFunc::Greater => wgpu::CompareFunction::Greater,
                        DepthFunc::NotEqual => wgpu::CompareFunction::NotEqual,
                    }
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil: {
                    let face = state.stencil_face.unwrap_or(wgpu::StencilFaceState::IGNORE);
                    wgpu::StencilState {
                        front: face,
                        back: face,
                        read_mask: state.stencil_read_mask,
                        write_mask: state.stencil_write_mask,
                    }
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: state.sample_count,
                mask: !0,
                // `alphaToCoverageEnabled: material.alphaToCoverage &&
                // sampleCount > 1`.
                alpha_to_coverage_enabled: state.alpha_to_coverage && state.sample_count > 1,
            },
            multiview_mask: None,
            cache: None,
        })
    }
}

fn layout_entry(binding: u32, desc: &BindingDesc) -> wgpu::BindGroupLayoutEntry {
    match desc {
        BindingDesc::Uniforms { visibility, .. } => wgpu::BindGroupLayoutEntry {
            binding,
            visibility: visibility.stages(),
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
        BindingDesc::Buffer {
            visibility, source, ..
        } => wgpu::BindGroupLayoutEntry {
            binding,
            visibility: visibility.stages(),
            ty: wgpu::BindingType::Buffer {
                // The same rule as the WGSL declaration: `read_write` in
                // compute, `read` in the vertex and fragment stages, which is
                // why the page asks for `maxStorageBuffersInVertexStage: 1`.
                ty: match source {
                    // `.toReadOnly()` is `read` in a kernel too.
                    BufferSource::StorageData {
                        read_only: true, ..
                    } => wgpu::BufferBindingType::Storage { read_only: true },
                    source if source.is_storage() => wgpu::BufferBindingType::Storage {
                        read_only: !visibility.compute,
                    },
                    _ => wgpu::BufferBindingType::Uniform,
                },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
        // `WebGPUBindingUtils.createBindingsLayout()`'s `storageTexture`
        // branch: the texture's own format, the node's access in a compute
        // stage and `read-only` in any other, and a 3D view for a
        // `Storage3DTexture`.
        BindingDesc::Texture {
            kind:
                TextureKind::Storage {
                    format,
                    access,
                    dim3,
                },
            visibility,
            ..
        } => wgpu::BindGroupLayoutEntry {
            binding,
            visibility: visibility.stages(),
            ty: wgpu::BindingType::StorageTexture {
                access: if visibility.compute {
                    access.wgpu()
                } else {
                    wgpu::StorageTextureAccess::ReadOnly
                },
                format: *format,
                view_dimension: if *dim3 {
                    wgpu::TextureViewDimension::D3
                } else {
                    wgpu::TextureViewDimension::D2
                },
            },
            count: None,
        },
        BindingDesc::Texture {
            kind, visibility, ..
        } => wgpu::BindGroupLayoutEntry {
            binding,
            visibility: visibility.stages(),
            ty: wgpu::BindingType::Texture {
                sample_type: match kind {
                    // The morph data texture is `rgba32float`, which wgpu only
                    // lets a pipeline filter with the `FLOAT32_FILTERABLE`
                    // feature. It is only ever `textureLoad`ed, so declaring it
                    // non-filterable costs nothing and keeps the feature set to
                    // the WebGPU baseline three.js targets.
                    TextureKind::Float2DArray | TextureKind::FloatData2D => {
                        wgpu::TextureSampleType::Float { filterable: false }
                    }
                    // `r32uint` — `BatchedMesh._indirectTexture`.
                    TextureKind::Uint2D => wgpu::TextureSampleType::Uint,
                    TextureKind::Depth2D
                    | TextureKind::DepthMultisampled2D
                    | TextureKind::DepthCompare2D
                    | TextureKind::DepthCompare2DArray
                    | TextureKind::DepthCube => wgpu::TextureSampleType::Depth,
                    _ => wgpu::TextureSampleType::Float { filterable: true },
                },
                view_dimension: match kind {
                    TextureKind::Cube | TextureKind::DepthCube => wgpu::TextureViewDimension::Cube,
                    TextureKind::Float2DArray
                    | TextureKind::Sampled2DArray
                    | TextureKind::DepthCompare2DArray => wgpu::TextureViewDimension::D2Array,
                    TextureKind::Float3D => wgpu::TextureViewDimension::D3,
                    _ => wgpu::TextureViewDimension::D2,
                },
                multisampled: matches!(kind, TextureKind::DepthMultisampled2D),
            },
            count: None,
        },
        BindingDesc::Sampler {
            kind, visibility, ..
        } => wgpu::BindGroupLayoutEntry {
            binding,
            visibility: visibility.stages(),
            ty: wgpu::BindingType::Sampler(match kind {
                TextureKind::Depth2D => wgpu::SamplerBindingType::NonFiltering,
                TextureKind::DepthCompare2D
                | TextureKind::DepthCompare2DArray
                | TextureKind::DepthCube => wgpu::SamplerBindingType::Comparison,
                _ => wgpu::SamplerBindingType::Filtering,
            }),
            count: None,
        },
    }
}

/// Everything a `UniformSource` can be resolved against: the camera of the pass,
/// the object being drawn, its material, and the renderer's frame state. The
/// defaults are three.js': an identity model matrix, a white opaque material,
/// `Scene`'s background rotation/blurriness/intensity and `Texture`'s identity
/// uv transform.
/// One light as the uniform writer sees it: three.js' `LightsNode` resolves a
/// `PointLight` to exactly these four values per render.
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct LightState {
    /// `light.color * light.intensity`, in the working colour space.
    pub color: Color,
    /// The light's world position through the camera's view matrix.
    pub view_position: Vector3,
    /// The half axes of a rectangular emitter, in view space.
    pub half_axes: [Vector3; 2],
    /// `light.distance` — the shader's `cutoffDistance`.
    pub distance: f64,
    /// `light.decay`.
    pub decay: f64,
    /// `light.matrixWorld`'s translation — `lightPosition()`.
    pub world_position: Vector3,
    /// `light.target.matrixWorld`'s translation — `lightTargetPosition()`.
    pub target_position: Vector3,
    /// `HemisphereLight.groundColor * intensity`, in the working colour space.
    pub ground_color: Color,
    /// `cos( light.angle )` — `SpotLightNode.update()`.
    pub cone_cos: f64,
    /// `cos( light.angle * ( 1 - light.penumbra ) )`.
    pub penumbra_cos: f64,
    /// `light.shadow.matrix` — bias ∘ projection ∘ the shadow camera's
    /// `matrixWorldInverse`, or `makeTranslation( -lightWorldPos )` for a
    /// point light.
    pub shadow_matrix: Matrix4,
    /// `light.shadow.camera.near` / `.far` — `PointShadowNode`'s depth test.
    pub shadow_camera_near: f64,
    pub shadow_camera_far: f64,
    /// `light.shadow.bias`.
    pub shadow_bias: f64,
    /// `light.shadow.normalBias`.
    pub shadow_normal_bias: f64,
    /// `light.shadow.radius`.
    pub shadow_radius: f64,
    /// `light.shadow.blurSamples` (VSM).
    pub shadow_blur_samples: f64,
    /// `light.shadow.mapSize`.
    pub shadow_map_size: Vector2,
    /// `light.shadow.intensity`.
    pub shadow_intensity: f64,
    /// `LightProbeNode.update()`'s array: `light.sh.coefficients[ i ] *
    /// light.intensity`, each padded to a `vec4` as `uniformArray()` pads it.
    /// Zero for every light that is not a probe.
    pub sh: [[f32; 4]; 9],
}

impl Default for LightState {
    fn default() -> Self {
        Self {
            color: Color::new(0.0, 0.0, 0.0),
            view_position: Vector3::new(0.0, 0.0, 0.0),
            half_axes: [Vector3::default(); 2],
            distance: 0.0,
            decay: 2.0,
            world_position: Vector3::new(0.0, 0.0, 0.0),
            target_position: Vector3::new(0.0, 0.0, 0.0),
            ground_color: Color::new(0.0, 0.0, 0.0),
            cone_cos: 0.0,
            penumbra_cos: 0.0,
            shadow_matrix: Matrix4::identity(),
            shadow_camera_near: 0.5,
            shadow_camera_far: 500.0,
            shadow_bias: 0.0,
            shadow_normal_bias: 0.0,
            shadow_radius: 1.0,
            shadow_blur_samples: 8.0,
            shadow_map_size: Vector2::new(512.0, 512.0),
            shadow_intensity: 1.0,
            sh: [[0.0; 4]; 9],
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct UniformContext<'a> {
    /// `frame.object` — the render object this draw is for, for the one
    /// uniform source that reads it, [`UniformSource::ObjectUpdate`]. `None`
    /// for the passes three.js draws with its own internal `QuadMesh` or
    /// background mesh, which no application node can be attached to.
    pub object: Option<&'a crate::core::Object3D>,
    /// `frame.renderer.isOccluded()`'s answers for the render context being
    /// drawn — see [`crate::nodes::NodeFrame`]. `None` outside a scene pass
    /// and before a query has resolved.
    pub occluded: Option<&'a std::collections::HashSet<u32>>,
    /// `renderObject.clippingContext` — the planes the clipping buffers
    /// ([`BufferSource::ClippingIntersection`] / [`BufferSource::ClippingUnion`])
    /// hold for this draw.
    pub clipping: Option<&'a crate::nodes::clipping::ClippingContext>,
    pub camera_projection: Matrix4,
    pub camera_view: Matrix4,
    pub camera_world: Matrix4,
    /// `camera.projectionMatrixInverse`, kept beside the projection rather than
    /// inverted here: a camera maintains it in `updateProjectionMatrix()` and
    /// the two must not drift.
    pub camera_projection_inverse: Matrix4,
    pub model_world: Matrix4,
    pub material_color: Color,
    pub material_opacity: f64,
    pub material_alpha_test: f64,
    pub material_rotation: f64,
    /// `material.linewidth`.
    pub material_line_width: f64,
    pub material_reflectivity: f64,
    /// `material.refractionRatio` — `materialRefractionRatio`.
    pub material_refraction_ratio: f64,
    pub material_shininess: f64,
    pub material_specular: Color,
    pub material_emissive: Color,
    pub material_emissive_intensity: f64,
    pub material_metalness: f64,
    pub material_roughness: f64,
    pub material_bump_scale: f64,
    pub material_displacement_scale: f64,
    pub material_displacement_bias: f64,
    /// `MeshPhysicalMaterial.ior` / `.specularIntensity` / `.specularColor`,
    /// and `MeshStandardMaterial.normalScale`.
    pub material_ior: f64,
    pub material_specular_intensity: f64,
    pub material_specular_color: Color,
    /// `MeshPhysicalMaterial.sheen` / `.sheenColor` / `.sheenRoughness`.
    pub material_sheen: f64,
    pub material_sheen_color: Color,
    pub material_sheen_roughness: f64,
    /// `MeshPhysicalMaterial.iridescence`.
    pub material_iridescence: f64,
    /// `MeshPhysicalMaterial.iridescenceIOR`.
    pub material_iridescence_ior: f64,
    /// `MeshPhysicalMaterial.iridescenceThicknessRange`, `[ min, max ]`.
    pub material_iridescence_thickness_range: [f64; 2],
    /// `MeshPhysicalMaterial.diffuseRoughness`.
    pub material_diffuse_roughness: f64,
    pub material_normal_scale: Vector2,
    /// `MeshPhysicalMaterial.anisotropy` / `.anisotropyRotation` /
    /// `.clearcoat` / `.clearcoatRoughness` / `.clearcoatNormalScale`.
    pub material_anisotropy: f64,
    pub material_anisotropy_rotation: f64,
    pub material_clearcoat: f64,
    pub material_clearcoat_roughness: f64,
    pub material_clearcoat_normal_scale: Vector2,
    /// `MeshPhysicalMaterial.transmission` / `.thickness` /
    /// `.attenuationDistance` / `.attenuationColor`.
    pub material_transmission: f64,
    pub material_dispersion: f64,
    pub material_thickness: f64,
    pub material_attenuation_distance: f64,
    pub material_attenuation_color: Color,
    pub env_rotation: Matrix4,
    /// `materialEnvIntensity`: `scene.environmentIntensity`, or 1 for a
    /// material with its own environment.
    pub material_env_intensity: f64,
    /// `MeshStandardMaterial.aoMapIntensity`.
    pub material_ao_map_intensity: f64,
    /// `material.lightMapIntensity` — see
    /// [`MeshBasicNodeMaterial::light_map_intensity`](crate::materials::MeshBasicNodeMaterial::light_map_intensity).
    pub material_light_map_intensity: f64,
    /// `PointsMaterial.size`.
    pub material_point_size: f64,
    pub background_rotation: Matrix4,
    pub background_blurriness: f64,
    pub background_intensity: f64,
    /// `scene.environmentIntensity` of the scene being drawn — what
    /// `materialEnvIntensity` takes on a draw whose environment is the
    /// scene's (`EnvironmentNode`'s `reference( 'environmentIntensity',
    /// 'float', scene )`) rather than the material's own `envMap`.
    pub scene_environment_intensity: f64,
    /// `scene.fog`'s colour (working space), `near`, `far` and `density` —
    /// whichever the fog kind has; the rest keep their defaults and are never
    /// read, because the other kind's node does not reference them.
    pub fog_color: Color,
    pub fog_near: f64,
    pub fog_far: f64,
    pub fog_density: f64,
    /// `viewportSize` — the bound target's dimensions.
    pub viewport_size: Vector2,
    /// `viewport` — `( x, y, width, height )` of the pass rectangle, in
    /// physical pixels. The whole target when nothing set a viewport.
    pub viewport: Vector4,
    /// `screenDPR` — `renderer.getPixelRatio()`.
    pub screen_dpr: f64,
    /// `cameraNear` / `cameraFar` — the rendering camera's clip planes.
    pub camera_near: f64,
    pub camera_far: f64,
    pub time: f64,
    /// `NodeFrame.deltaTime` / `NodeFrame.frameId`.
    pub delta_time: f64,
    pub frame_id: u32,
    /// `renderer.toneMappingExposure`.
    pub tone_mapping_exposure: f64,
    /// The lights of the pass, in `Scene.lights` order. Borrowed so the context
    /// stays `Copy` and can be spread with `..camera_uniforms` per draw.
    pub lights: &'a [LightState],
    /// `Morph.js`' `base` uniform: `1 - Σ morphTargetInfluences`.
    pub morph_base: f64,
    /// `mesh.morphTargetInfluences` — the `uniformArray` contents.
    pub morph_influences: &'a [f64],
    /// `SkinnedMesh.bindMatrix` / `.bindMatrixInverse`.
    pub bind_matrix: Matrix4,
    pub bind_matrix_inverse: Matrix4,
    /// `Sprite.center`, for `SpriteNodeMaterial`'s
    /// `reference( 'center', 'vec2', object )`.
    pub object_center: Vector2,
    /// `skeleton.boneMatrices` — the flat `mat4` array the bone buffer holds,
    /// already updated for this frame.
    pub bone_matrices: &'a [f32],
    /// `previousBoneMatrices` — the same skeleton's bones before this frame's
    /// update, for a draw whose `positionPrevious` is skinned. Empty
    /// otherwise.
    pub previous_bone_matrices: &'a [f32],
    /// `VelocityNode`'s four matrices for this draw, from
    /// [`VelocityState::update`](crate::nodes::velocity::VelocityState).
    /// Identity — and never read — for a program that binds none of them.
    pub velocity: crate::nodes::velocity::VelocityUniforms,
    /// The camera the pass draws through (`camera.id`), which keys its
    /// velocity history. 0 for the renderer's own quads.
    pub camera_id: u32,
    /// An `ArrayCamera`'s sub-cameras' `matrixWorldInverse` and
    /// `projectionMatrix`, sixteen floats each in `camera.cameras` order —
    /// what `cameraViewMatrices` / `cameraProjectionMatrices` hold. Empty
    /// for every other camera.
    pub camera_view_matrices: &'a [f32],
    pub camera_projection_matrices: &'a [f32],
    /// The same sub-cameras' `viewport`s, in CSS pixels.
    pub camera_viewports: &'a [Vector4],
}

impl Default for UniformContext<'_> {
    fn default() -> Self {
        Self {
            camera_projection: Matrix4::identity(),
            camera_view: Matrix4::identity(),
            camera_world: Matrix4::identity(),
            camera_projection_inverse: Matrix4::identity(),
            model_world: Matrix4::identity(),
            material_color: Color::new(1.0, 1.0, 1.0),
            material_opacity: 1.0,
            material_alpha_test: 0.0,
            material_rotation: 0.0,
            material_line_width: 1.0,
            material_reflectivity: 1.0,
            material_refraction_ratio: 0.98,
            material_shininess: 30.0,
            material_specular: Color::new(
                0x11 as f64 / 255.0,
                0x11 as f64 / 255.0,
                0x11 as f64 / 255.0,
            ),
            material_emissive: Color::new(0.0, 0.0, 0.0),
            material_emissive_intensity: 1.0,
            // `MeshStandardMaterial` defaults.
            material_metalness: 0.0,
            material_roughness: 1.0,
            material_bump_scale: 1.0,
            material_displacement_scale: 1.0,
            material_displacement_bias: 0.0,
            // `MeshPhysicalMaterial`'s defaults.
            material_ior: 1.5,
            material_specular_intensity: 1.0,
            material_specular_color: Color::new(1.0, 1.0, 1.0),
            material_sheen: 0.0,
            material_sheen_color: Color::new(0.0, 0.0, 0.0),
            material_sheen_roughness: 1.0,
            material_iridescence: 0.0,
            material_iridescence_ior: 1.3,
            material_iridescence_thickness_range: [100.0, 400.0],
            material_diffuse_roughness: 0.0,
            material_normal_scale: Vector2::new(1.0, 1.0),
            material_anisotropy: 0.0,
            material_anisotropy_rotation: 0.0,
            material_clearcoat: 0.0,
            material_clearcoat_roughness: 0.0,
            material_transmission: 0.0,
            material_dispersion: 0.0,
            material_thickness: 0.0,
            material_attenuation_distance: f64::INFINITY,
            material_attenuation_color: Color::new(1.0, 1.0, 1.0),
            material_clearcoat_normal_scale: Vector2::new(1.0, 1.0),
            env_rotation: Matrix4::identity(),
            material_env_intensity: 1.0,
            material_ao_map_intensity: 1.0,
            material_light_map_intensity: 1.0,
            material_point_size: 1.0,
            background_rotation: Matrix4::identity(),
            background_blurriness: 0.0,
            background_intensity: 1.0,
            scene_environment_intensity: 1.0,
            fog_color: Color::new(1.0, 1.0, 1.0),
            fog_near: 1.0,
            fog_far: 1000.0,
            fog_density: 0.00025,
            viewport_size: Vector2::new(0.0, 0.0),
            viewport: Vector4::new(0.0, 0.0, 0.0, 0.0),
            screen_dpr: 1.0,
            camera_near: 0.1,
            camera_far: 2000.0,
            camera_view_matrices: &[],
            camera_projection_matrices: &[],
            camera_viewports: &[],
            time: 0.0,
            delta_time: 0.0,
            frame_id: 0,
            tone_mapping_exposure: 1.0,
            lights: &[],
            morph_base: 1.0,
            morph_influences: &[],
            bind_matrix: Matrix4::identity(),
            bind_matrix_inverse: Matrix4::identity(),
            object_center: Vector2::new(0.5, 0.5),
            bone_matrices: &[],
            previous_bone_matrices: &[],
            velocity: Default::default(),
            camera_id: 0,
            object: None,
            occluded: None,
            clipping: None,
        }
    }
}

impl UniformContext<'_> {
    /// `Object3DNode.update()` for the vector and scalar scopes: of the drawn
    /// object's `matrixWorld`, or of `object`'s when the node names one.
    fn object_3d(
        &self,
        scope: crate::nodes::Object3DScope,
        object: Option<&crate::nodes::node::LiveValue>,
    ) -> Vec<f32> {
        use crate::nodes::Object3DScope;
        let vector = |v: Vector3| vec![v.x as f32, v.y as f32, v.z as f32];
        if scope == Object3DScope::Direction {
            // `Object3D.getWorldDirection()`: the normalised third column,
            // negated by `Camera.getWorldDirection()`. An explicit object's
            // read already did both (and refreshed its world matrix); the
            // drawn object's `matrixWorld` is current for the draw.
            return match object {
                Some(read) => read.get()[..3].iter().map(|&c| c as f32).collect(),
                None => {
                    let e = &self.model_world.elements;
                    let mut v = Vector3::new(e[8], e[9], e[10]);
                    v.normalize();
                    if self.object.is_some_and(|object| object.is_camera) {
                        v.negate();
                    }
                    vector(v)
                }
            };
        }
        let world = match object {
            Some(read) => {
                let mut world = Matrix4::identity();
                world.elements.copy_from_slice(&read.get()[..16]);
                world
            }
            None => self.model_world,
        };
        match scope {
            Object3DScope::Position => {
                let mut v = Vector3::new(0.0, 0.0, 0.0);
                v.set_from_matrix_position(&world);
                vector(v)
            }
            Object3DScope::Scale => {
                let mut v = Vector3::new(0.0, 0.0, 0.0);
                v.set_from_matrix_scale(&world);
                vector(v)
            }
            Object3DScope::Direction => unreachable!("handled above"),
            Object3DScope::ViewPosition => {
                let mut v = Vector3::new(0.0, 0.0, 0.0);
                v.set_from_matrix_position(&world);
                v.apply_matrix4(&self.camera_view);
                vector(v)
            }
            // `frame.object.geometry`'s bounding sphere, through the scoped
            // object's `matrixWorld`; `Sphere.applyMatrix4()` scales the radius
            // by the matrix's largest axis scale. 0 for a draw with no geometry.
            Object3DScope::Radius => {
                let radius = self
                    .object
                    .and_then(|object| object.geometry())
                    .and_then(|geometry| geometry.compute_bounding_sphere())
                    .map_or(0.0, |sphere| sphere.radius * world.get_max_scale_on_axis());
                vec![radius as f32]
            }
        }
    }

    /// `Bindings.updateBinding()`: the bytes of one generated uniform struct,
    /// each member written at the offset the builder gave it.
    pub fn bytes(&self, members: &[UniformMember], size: u32) -> Vec<u8> {
        let mut data = vec![0u8; size as usize];

        for member in members {
            let offset = member.offset as usize;
            // A multi-row dispatch can exceed the exact integer range of
            // f32. Write baked u32 uniforms (including the tail guard)
            // directly from their original f64 values.
            if let UniformSource::Value(values) = &member.source {
                if member.ty.component_type() == Type::U32 {
                    for (slot, &v) in values.iter().enumerate() {
                        let start = offset + slot * 4;
                        data[start..start + 4].copy_from_slice(&(v as u32).to_ne_bytes());
                    }
                    continue;
                }
            }
            let values: Vec<f32> = match &member.source {
                UniformSource::CameraProjectionMatrix => {
                    self.camera_projection.to_f32_array().to_vec()
                }
                UniformSource::CameraViewMatrix => self.camera_view.to_f32_array().to_vec(),
                // Never read: each sub-camera binds its own group; see
                // `UniformSource::CameraIndex`.
                UniformSource::CameraIndex => vec![0.0],
                UniformSource::CameraWorldMatrix => self.camera_world.to_f32_array().to_vec(),
                UniformSource::CameraPosition => {
                    let m = self.camera_world.to_f32_array();
                    vec![m[12], m[13], m[14]]
                }
                UniformSource::CameraProjectionMatrixInverse => {
                    self.camera_projection_inverse.to_f32_array().to_vec()
                }
                // `modelWorldMatrixInverse`: `self.value.copy(
                // object.matrixWorld ).invert()`, per object.
                UniformSource::ModelWorldMatrixInverse => {
                    let mut inverse = self.model_world;
                    inverse.invert();
                    inverse.to_f32_array().to_vec()
                }
                UniformSource::ModelWorldMatrix => self.model_world.to_f32_array().to_vec(),
                UniformSource::ModelNormalMatrix => {
                    let mut normal_matrix = Matrix3::identity();
                    normal_matrix.get_normal_matrix(&self.model_world);
                    normal_matrix.to_padded_f32_array().to_vec()
                }
                UniformSource::MaterialColor => vec![
                    self.material_color.r as f32,
                    self.material_color.g as f32,
                    self.material_color.b as f32,
                ],
                UniformSource::MaterialOpacity => vec![self.material_opacity as f32],
                UniformSource::MaterialAlphaTest => vec![self.material_alpha_test as f32],
                UniformSource::MaterialRotation => vec![self.material_rotation as f32],
                UniformSource::MaterialReflectivity => vec![self.material_reflectivity as f32],
                UniformSource::MaterialRefractionRatio => {
                    vec![self.material_refraction_ratio as f32]
                }
                UniformSource::CameraNormalMatrix => Matrix3::identity().to_padded_f32_array().to_vec(),
                UniformSource::HighpModelViewMatrix => {
                    let mut model_view = Matrix4::identity();
                    model_view.multiply_matrices(&self.camera_view, &self.model_world);
                    model_view.to_f32_array().to_vec()
                }
                UniformSource::HighpModelNormalViewMatrix => {
                    let mut model_view = Matrix4::identity();
                    model_view.multiply_matrices(&self.camera_view, &self.model_world);
                    let mut normal_matrix = Matrix3::identity();
                    normal_matrix.get_normal_matrix(&model_view);
                    normal_matrix.to_padded_f32_array().to_vec()
                }
                UniformSource::Object3D { scope, object } => self.object_3d(*scope, object.as_ref()),
                UniformSource::MaterialEnvIntensity => vec![self.material_env_intensity as f32],
                UniformSource::MaterialAoMapIntensity => {
                    vec![self.material_ao_map_intensity as f32]
                }
                UniformSource::MaterialLightMapIntensity => {
                    vec![self.material_light_map_intensity as f32]
                }
                UniformSource::MaterialPointSize => vec![self.material_point_size as f32],
                UniformSource::MaterialShininess => vec![self.material_shininess as f32],
                UniformSource::MaterialSpecular => vec![
                    self.material_specular.r as f32,
                    self.material_specular.g as f32,
                    self.material_specular.b as f32,
                ],
                UniformSource::MaterialEmissive => vec![
                    self.material_emissive.r as f32,
                    self.material_emissive.g as f32,
                    self.material_emissive.b as f32,
                ],
                UniformSource::MaterialEmissiveIntensity => {
                    vec![self.material_emissive_intensity as f32]
                }
                UniformSource::MaterialLineWidth => vec![self.material_line_width as f32],
                UniformSource::MaterialMetalness => vec![self.material_metalness as f32],
                UniformSource::MaterialRoughness => vec![self.material_roughness as f32],
                UniformSource::MaterialBumpScale => vec![self.material_bump_scale as f32],
                UniformSource::MaterialDisplacementScale => {
                    vec![self.material_displacement_scale as f32]
                }
                UniformSource::MaterialDisplacementBias => {
                    vec![self.material_displacement_bias as f32]
                }
                UniformSource::MaterialIor => vec![self.material_ior as f32],
                UniformSource::MaterialSpecularIntensity => {
                    vec![self.material_specular_intensity as f32]
                }
                UniformSource::MaterialSpecularColor => vec![
                    self.material_specular_color.r as f32,
                    self.material_specular_color.g as f32,
                    self.material_specular_color.b as f32,
                ],
                UniformSource::MaterialSheen => vec![self.material_sheen as f32],
                UniformSource::MaterialSheenColor => vec![
                    self.material_sheen_color.r as f32,
                    self.material_sheen_color.g as f32,
                    self.material_sheen_color.b as f32,
                ],
                UniformSource::MaterialSheenRoughness => {
                    vec![self.material_sheen_roughness as f32]
                }
                UniformSource::MaterialIridescence => vec![self.material_iridescence as f32],
                UniformSource::MaterialIridescenceIor => {
                    vec![self.material_iridescence_ior as f32]
                }
                UniformSource::MaterialIridescenceThicknessMax => {
                    vec![self.material_iridescence_thickness_range[1] as f32]
                }
                UniformSource::MaterialIridescenceThicknessMin => {
                    vec![self.material_iridescence_thickness_range[0] as f32]
                }
                UniformSource::MaterialDiffuseRoughness => {
                    vec![self.material_diffuse_roughness as f32]
                }
                UniformSource::MaterialNormalScale => vec![
                    self.material_normal_scale.x as f32,
                    self.material_normal_scale.y as f32,
                ],
                // `MaterialProperties.js`: `materialAnisotropyVector` is set
                // from the pair, not carried as two uniforms.
                UniformSource::MaterialAnisotropyVector => vec![
                    (self.material_anisotropy * self.material_anisotropy_rotation.cos()) as f32,
                    (self.material_anisotropy * self.material_anisotropy_rotation.sin()) as f32,
                ],
                UniformSource::MaterialClearcoat => vec![self.material_clearcoat as f32],
                UniformSource::MaterialClearcoatRoughness => {
                    vec![self.material_clearcoat_roughness as f32]
                }
                UniformSource::MaterialClearcoatNormalScale => vec![
                    self.material_clearcoat_normal_scale.x as f32,
                    self.material_clearcoat_normal_scale.y as f32,
                ],
                UniformSource::MaterialTransmission => vec![self.material_transmission as f32],
                UniformSource::MaterialDispersion => vec![self.material_dispersion as f32],
                UniformSource::MaterialThickness => vec![self.material_thickness as f32],
                // `attenuationDistance` defaults to `Infinity`, which reaches
                // the shader as an `f32` infinity and makes `volumeAttenuation`
                // take its `!= 0` branch with a zero coefficient — the same
                // transmittance of 1 the `+inf` comment in three describes.
                UniformSource::MaterialAttenuationDistance => {
                    vec![self.material_attenuation_distance as f32]
                }
                UniformSource::MaterialAttenuationColor => {
                    let c = self.material_attenuation_color;
                    vec![c.r as f32, c.g as f32, c.b as f32]
                }
                UniformSource::EnvRotationMatrix => self.env_rotation.to_f32_array().to_vec(),
                UniformSource::BackgroundRotation => {
                    self.background_rotation.to_f32_array().to_vec()
                }
                UniformSource::BackgroundBlurriness => vec![self.background_blurriness as f32],
                UniformSource::BackgroundIntensity => vec![self.background_intensity as f32],
                UniformSource::FogColor => vec![
                    self.fog_color.r as f32,
                    self.fog_color.g as f32,
                    self.fog_color.b as f32,
                ],
                UniformSource::FogNear => vec![self.fog_near as f32],
                UniformSource::FogFar => vec![self.fog_far as f32],
                UniformSource::FogDensity => vec![self.fog_density as f32],
                UniformSource::Time => vec![self.time as f32],
                UniformSource::DeltaTime => vec![self.delta_time as f32],
                // A `u32` member: written as its integer bits below, exact
                // for the first 2^24 frames.
                UniformSource::FrameId => vec![self.frame_id as f32],
                UniformSource::ViewportSize => {
                    vec![self.viewport_size.x as f32, self.viewport_size.y as f32]
                }
                UniformSource::Viewport => vec![
                    self.viewport.x as f32,
                    self.viewport.y as f32,
                    self.viewport.z as f32,
                    self.viewport.w as f32,
                ],
                UniformSource::ScreenDpr => vec![self.screen_dpr as f32],
                UniformSource::CameraNear => vec![self.camera_near as f32],
                UniformSource::CameraFar => vec![self.camera_far as f32],
                UniformSource::LightColorIntensity(i) => {
                    let light = &self.lights[*i];
                    vec![
                        light.color.r as f32,
                        light.color.g as f32,
                        light.color.b as f32,
                    ]
                }
                UniformSource::LightWorldPosition(i) => {
                    let p = self.lights[*i].world_position;
                    vec![p.x as f32, p.y as f32, p.z as f32]
                }
                UniformSource::LightCutoffDistance(i) => vec![self.lights[*i].distance as f32],
                UniformSource::LightDecay(i) => vec![self.lights[*i].decay as f32],
                UniformSource::LightViewPosition(i) => {
                    let p = self.lights[*i].view_position;
                    vec![p.x as f32, p.y as f32, p.z as f32]
                }
                UniformSource::LightHalfWidth(i) | UniformSource::LightHalfHeight(i) => {
                    let axis = usize::from(matches!(&member.source, UniformSource::LightHalfHeight(_)));
                    let p = self.lights[*i].half_axes[axis];
                    vec![p.x as f32, p.y as f32, p.z as f32]
                }
                // `Morph.js`' `OnObjectUpdate`: `base.value = 1 - Σ influences`
                // (or 1 when `morphTargetsRelative`).
                UniformSource::MorphBase => vec![self.morph_base as f32],
                UniformSource::BindMatrix => self.bind_matrix.to_f32_array().to_vec(),
                UniformSource::BindMatrixInverse => {
                    self.bind_matrix_inverse.to_f32_array().to_vec()
                }
                UniformSource::ObjectCenter => {
                    vec![self.object_center.x as f32, self.object_center.y as f32]
                }
                UniformSource::PreviousModelWorldMatrix => self
                    .velocity
                    .previous_model_world
                    .to_f32_array()
                    .to_vec(),
                UniformSource::VelocityProjectionMatrix => {
                    self.velocity.current_projection.to_f32_array().to_vec()
                }
                UniformSource::PreviousProjectionMatrix => {
                    self.velocity.previous_projection.to_f32_array().to_vec()
                }
                UniformSource::PreviousCameraViewMatrix => {
                    self.velocity.previous_camera_view.to_f32_array().to_vec()
                }
                UniformSource::LightTargetPosition(i) => {
                    let p = self.lights[*i].target_position;
                    vec![p.x as f32, p.y as f32, p.z as f32]
                }
                UniformSource::LightGroundColor(i) => {
                    let c = self.lights[*i].ground_color;
                    vec![c.r as f32, c.g as f32, c.b as f32]
                }
                UniformSource::LightConeCos(i) => vec![self.lights[*i].cone_cos as f32],
                UniformSource::LightPenumbraCos(i) => vec![self.lights[*i].penumbra_cos as f32],
                UniformSource::ShadowMatrix(i) => {
                    self.lights[*i].shadow_matrix.to_f32_array().to_vec()
                }
                UniformSource::ShadowCameraNear(i) => {
                    vec![self.lights[*i].shadow_camera_near as f32]
                }
                UniformSource::ShadowCameraFar(i) => vec![self.lights[*i].shadow_camera_far as f32],
                UniformSource::ShadowBias(i) => vec![self.lights[*i].shadow_bias as f32],
                UniformSource::ShadowNormalBias(i) => {
                    vec![self.lights[*i].shadow_normal_bias as f32]
                }
                UniformSource::ShadowRadius(i) => vec![self.lights[*i].shadow_radius as f32],
                UniformSource::ShadowBlurSamples(i) => {
                    vec![self.lights[*i].shadow_blur_samples as f32]
                }
                UniformSource::ShadowMapSize(i) => {
                    let s = self.lights[*i].shadow_map_size;
                    vec![s.x as f32, s.y as f32]
                }
                UniformSource::ShadowIntensity(i) => vec![self.lights[*i].shadow_intensity as f32],
                UniformSource::ToneMappingExposure => vec![self.tone_mapping_exposure as f32],
                UniformSource::Value(values) => values.iter().map(|&v| v as f32).collect(),
                // Read per draw, so `sampleWeight.value = …` between two
                // `render_quad()` calls reaches the second one's buffer.
                UniformSource::Settable(cell) => cell.get().iter().map(|&v| v as f32).collect(),
                // Read when the buffer is written, from the object it names.
                UniformSource::Live(value) => value.get().iter().map(|&v| v as f32).collect(),
                // `Node.update( frame )` for a `NodeUpdateType.OBJECT` node,
                // run here rather than in a separate pre-pass because here is
                // where three runs it too: `Bindings.updateBindings()` calls
                // `nodeFrame.updateBeforeNode`/`updateNode` for the render
                // object whose buffer it is about to write.
                UniformSource::ObjectUpdate(update) => update
                    .value(&crate::nodes::NodeFrame {
                        object: self.object.expect(
                            "three-rs: an object-update uniform is only reachable from a draw that has a render object",
                        ),
                        occluded: self.occluded,
                    })
                    .iter()
                    .map(|&v| v as f32)
                    .collect(),
            };

            if member.ty.component_type() == Type::U32 {
                let raw: Vec<u32> = values.iter().map(|&v| v as u32).collect();
                data[offset..offset + raw.len() * 4].copy_from_slice(bytemuck::cast_slice(&raw));
                continue;
            }
            if member.ty.component_type() == Type::I32 {
                let raw: Vec<i32> = values.iter().map(|&v| v as i32).collect();
                data[offset..offset + raw.len() * 4].copy_from_slice(bytemuck::cast_slice(&raw));
                continue;
            }
            data[offset..offset + values.len() * 4].copy_from_slice(bytemuck::cast_slice(&values));
        }

        data
    }
}

/// A compiled `ComputeNode` — `WebGPUPipelineUtils.createComputePipeline()`.
///
/// The same shape as [`Program`] with one module and no vertex or render state:
/// a compute pipeline has nothing a pass can vary, so the program cache *is*
/// the pipeline cache and there is no second `PipelineKey` level.
pub struct ComputeProgramGpu {
    pub layouts: Vec<wgpu::BindGroupLayout>,
    pub pipeline: wgpu::ComputePipeline,
}

impl ComputeProgramGpu {
    pub fn new(device: &wgpu::Device, program: &crate::nodes::ComputeProgram) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("three-rs compute"),
            source: wgsl_source(&program.wgsl),
        });

        let layouts: Vec<wgpu::BindGroupLayout> = program
            .groups
            .iter()
            .map(|bindings| {
                let entries: Vec<wgpu::BindGroupLayoutEntry> = bindings
                    .iter()
                    .enumerate()
                    .map(|(binding, desc)| layout_entry(binding as u32, desc))
                    .collect();
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("three-rs compute bindings"),
                    entries: &entries,
                })
            })
            .collect();

        let refs: Vec<Option<&wgpu::BindGroupLayout>> = layouts.iter().map(Some).collect();
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("three-rs compute pipeline layout"),
            bind_group_layouts: &refs,
            immediate_size: 0,
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("three-rs compute pipeline"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        ComputeProgramGpu { layouts, pipeline }
    }
}
