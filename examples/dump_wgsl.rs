//! Prints the WGSL the node system generates for every material in rungs 1–4,
//! so it can be diffed against three.js' own dumped output.

#[allow(dead_code)]
#[path = "webgpu_morphtargets.rs"]
mod morphtargets;

use three_rs::lights::{LightKind, ShadowFilter, ShadowFilterMap};
use three_rs::materials::environment::{Environment, EnvironmentNode};
use three_rs::materials::phong::{LightDesc, ShadowMap};
use three_rs::materials::{setup, MeshBasicNodeMaterial, SetupContext, Side};
use three_rs::math::Color;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::*;
use three_rs::nodes::NodeBuilder;
use three_rs::textures::{CubeTexture, DepthTexture, Image, Texture};

#[path = "webgpu_tsl_galaxy.rs"]
#[allow(dead_code)] // the example's own `main()` is unused here
mod webgpu_tsl_galaxy;

#[path = "webgpu_tsl_raging_sea.rs"]
#[allow(dead_code)]
mod webgpu_tsl_raging_sea;

#[path = "webgpu_mesh_batch.rs"]
#[allow(dead_code)]
mod webgpu_mesh_batch;

#[path = "webgpu_compute_points.rs"]
#[allow(dead_code)]
mod webgpu_compute_points;

#[path = "webgpu_postprocessing_anamorphic.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_anamorphic;

#[path = "../tests/display/materials.rs"]
mod display_materials;
#[path = "webgpu_instance_path.rs"]
#[allow(dead_code)]
mod webgpu_instance_path;

#[path = "webgpu_refraction.rs"]
#[allow(dead_code)]
mod webgpu_refraction;

#[path = "webgpu_backdrop.rs"]
#[allow(dead_code)]
mod webgpu_backdrop;

#[path = "webgpu_tsl_earth.rs"]
#[allow(dead_code)]
mod webgpu_tsl_earth;
#[path = "webgpu_tsl_halftone.rs"]
#[allow(dead_code)]
mod webgpu_tsl_halftone;
#[path = "webgpu_tsl_interoperability.rs"]
#[allow(dead_code)]
mod webgpu_tsl_interoperability;

fn show(label: &str, material: &MeshBasicNodeMaterial, ctx: SetupContext) {
    show_fog(label, material, ctx, None)
}

fn show_fog(
    label: &str,
    material: &MeshBasicNodeMaterial,
    ctx: SetupContext,
    fog: Option<&three_rs::nodes::tsl::FogNode>,
) {
    show_into(label, material, ctx, fog, 4)
}

/// [`show_fog`] for a render target with `components` colour channels —
/// `NodeBuilder.getOutputType()`, which makes the VSM blur passes write a
/// `vec2` into their `RGFormat` targets.
fn show_into(
    label: &str,
    material: &MeshBasicNodeMaterial,
    ctx: SetupContext,
    fog: Option<&three_rs::nodes::tsl::FogNode>,
    components: u32,
) {
    let flow = setup(material, &ctx, fog);
    let program = NodeBuilder::new()
        .with_output_components(components)
        .with_array_cameras(ctx.array_cameras)
        .build(&flow);
    println!("########## {label} — vertex");
    println!("{}", program.vertex_wgsl);
    println!("########## {label} — fragment");
    println!("{}", program.fragment_wgsl);
    // Names and types only: an `AttributeSlot`'s source carries an `Rc`, and a
    // `BindingDesc::Buffer`'s `id` is a heap address, so printing either
    // verbatim would make two runs of this tool differ.
    let attributes: Vec<(&str, three_rs::nodes::Type)> = program
        .attributes
        .iter()
        .map(|slot| (slot.name.as_str(), slot.ty))
        .collect();
    println!("########## {label} — attributes {attributes:?}");
    for (i, g) in program.groups.iter().enumerate() {
        println!("  group {i}:");
        for (b, d) in g.iter().enumerate() {
            println!("    {b}: {}", strip_ids(&format!("{d:?}")));
        }
    }
    // The grouped vertex buffer layouts, printed only when something is
    // instanced — for a plain geometry material they are one buffer per
    // attribute and the attribute list above already says it.
    let buffers = program.vertex_buffers();
    if buffers.iter().any(|desc| desc.instanced) {
        println!("  vertex buffers:");
        for (slot, desc) in buffers.iter().enumerate() {
            let kind = match &desc.source {
                three_rs::nodes::builder::VertexBufferSource::Geometry(slot) => {
                    slot.name.to_string()
                }
                three_rs::nodes::builder::VertexBufferSource::Instance(buffer) => {
                    format!("{:?} x{}", buffer.source, buffer.count)
                }
            };
            println!(
                "    slot {slot}: stride {} step {} {kind} attributes {:?}",
                desc.array_stride,
                if desc.instanced { "instance" } else { "vertex" },
                desc.attributes
            );
        }
    }
}

/// `id: 94139…, ` out of a `BindingDesc` debug line.
fn strip_ids(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("id: ") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 4..];
        let end = after.find(", ").map(|i| i + 2).unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// A compute kernel: one module, one entry point, and the dispatch the
/// renderer will ask for. `dispatch` and `workgroup_size` are printed because
/// three.js' dump records them beside the WGSL and a kernel with the right
/// source and the wrong dispatch is the failure the graded image cannot see.
fn show_compute(label: &str, flow: &three_rs::nodes::ComputeFlow) {
    let program = NodeBuilder::new().build_compute(flow);
    println!("########## {label} — compute");
    println!("{}", program.wgsl);
    println!(
        "########## {label} — workgroup_size {:?} dispatch {:?}",
        program.workgroup_size, program.dispatch
    );
    for (i, g) in program.groups.iter().enumerate() {
        println!("  group {i}:");
        for (b, d) in g.iter().enumerate() {
            println!("    {b}: {}", strip_ids(&format!("{d:?}")));
        }
    }
}

use three_rs::addons::lines::LineGeometry;
use three_rs::nodes::materialx::{mx_fractal_noise_float, mx_fractal_noise_vec3};

fn main() {
    // rung 1: the scene override material and the depth-texture quad.
    show(
        "basic",
        &MeshBasicNodeMaterial::new(),
        SetupContext::default(),
    );

    // The `lines` branch: `new LineBasicNodeMaterial( { color: 0xffffff } )`,
    // the d3-three treemap's tile outlines. Three's own dump of it from that page is
    // in `docs/lines/LineBasicNodeMaterial_27.{vert,frag}.wgsl`; it is the
    // `basic` program above statement for statement, which is why there is no
    // `MaterialKind::Line`. What makes it a line is the topology the *object*
    // picks, and that is not in the WGSL at all.
    show(
        "line_basic",
        &MeshBasicNodeMaterial::line(Color::from_hex(0xffffff)),
        SetupContext::default(),
    );

    let depth = DepthTexture::new();
    let mut quad = MeshBasicNodeMaterial::new();
    quad.color_node = Some(depth_texture(&depth));
    quad.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("depth_texture_quad", &quad, SetupContext::default());

    // rung 2: the instanced mesh.
    let mut inst = MeshBasicNodeMaterial::new();
    inst.color_node = Some(mix(
        normal_world(),
        three_rs::materials::instanced_range(
            Color::new(0.0, 1.0, 0.0),
            Color::new(0.0, 0.0, 1.0),
            1000,
        )
        .xyz(),
        osc_sine(time().mul(float(0.1))),
    ));
    show(
        "instance_mesh",
        &inst,
        SetupContext {
            environment: None,
            lighting_disabled: false,
            viewport_opaque_mip: None,
            instance_count: Some(1000),
            instanced: true,
            instance_color: None,
            lights: Vec::new(),
            dynamic_point_lights: None,
            clustered_lighting: None,
            morph: None,
            skin: None,
            batch: None,
            sprite: false,
            mrt: None,
            output: None,
            vertex_color_size: 0,
            geometry_missing_normal: false,
            has_tangent_attribute: false,
            geometry_attributes: Vec::new(),
            array_cameras: 0,
            orthographic: false,
            ambient_occlusion: None,
            clipping: None,
        },
    );

    // rung 3: the env-mapped sphere and the skybox background.
    //
    // `webgpu_materials_envmaps` and `webgpu_materials_cubemap_mipmaps` are
    // the same two materials and are covered by the same two sections: the
    // sphere modules three.js dumps for both of them (`m03`/`m04` and
    // `m00`/`m01` respectively) are byte-for-byte each other and match
    // `basic_envmap` below, and `webgpu_materials_envmaps`' background
    // (`m01`/`m02`) matches `background_cube`. Neither example reaches the
    // node system at all: what they add is on the upload side — JPEG faces
    // and a hand-supplied cube mip chain. See
    // `docs/webgpu_materials_envmaps-progress.md`.
    let cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let mut env = MeshBasicNodeMaterial::new();
    env.env_map = Some(cube.clone());
    show("basic_envmap", &env, SetupContext::default());

    let mut bg = MeshBasicNodeMaterial::new();
    bg.color_node = Some(three_rs::materials::background_color_node(&cube));
    bg.vertex_node = Some(three_rs::materials::background_vertex_node());
    bg.side = Side::Back;
    bg.depth_test = false;
    bg.depth_write = false;
    show("background_cube", &bg, SetupContext::default());

    // the output pass.
    let framebuffer = Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float);
    let mut out = MeshBasicNodeMaterial::new();
    out.fragment_node = Some(three_rs::materials::output_fragment_node(
        &framebuffer,
        three_rs::ToneMapping::None,
    ));
    show("output_color_transform", &out, SetupContext::default());

    // rung 8: the same pass with Reinhard tone mapping and exposure.
    let mut out_reinhard = MeshBasicNodeMaterial::new();
    out_reinhard.fragment_node = Some(three_rs::materials::output_fragment_node(
        &framebuffer,
        three_rs::materials::ToneMapping::Reinhard,
    ));
    show(
        "output_color_transform_reinhard",
        &out_reinhard,
        SetupContext::default(),
    );

    // rung 4: the textured box and the hue/saturation quad.
    let uv_texture = Texture::new(1024, 1024, Some(vec![0; 4]));
    let mut box_material = MeshBasicNodeMaterial::new();
    box_material.color_node = Some(texture(&uv_texture));
    show("rtt_box", &box_material, SetupContext::default());

    let rt = Texture::render_target(800, 500, wgpu::TextureFormat::Rgba8Unorm);
    let mouse = uniform_value(three_rs::nodes::Type::Vec2, vec![0.0, 0.0]);
    let mut fx = MeshBasicNodeMaterial::new();
    fx.color_node = Some(hue(
        saturation(texture(&rt).rgb(), mouse.x().one_minus()),
        mouse.y(),
    ));
    fx.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("rtt_fx_quad", &fx, SetupContext::default());

    // rung 9: the masking RenderPipeline quad.
    let rt = |_n: &str| Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float);
    let base = to_var(None, texture_uv(&rt("base"), uv()));
    let mask1 = to_var(None, texture_uv(&rt("mask1"), uv()));
    let mask2 = to_var(None, texture_uv(&rt("mask2"), uv()));
    let texture1 = Texture::new(758, 600, Some(vec![0; 4]));
    let texture2 = Texture::new(4096, 2048, Some(vec![0; 4]));
    let mut compose = base;
    compose = mask1.a().mix(compose, texture(&texture1));
    compose = mask2.a().mix(compose, texture(&texture2));
    let mut masking = MeshBasicNodeMaterial::new();
    masking.fragment_node = Some(three_rs::materials::render_output(
        compose,
        three_rs::ToneMapping::None,
    ));
    masking.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("masking_quad", &masking, SetupContext::default());

    // rung webgpu_postprocessing_radial_blur: the RenderPipeline quad.
    let pass_rt = Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float);
    let mut options = three_rs::nodes::display::RadialBlurOptions::default();
    options.weight = uniform_value(three_rs::nodes::Type::F32, vec![0.9]);
    options.decay = uniform_value(three_rs::nodes::Type::F32, vec![0.95]);
    options.exposure = uniform_value(three_rs::nodes::Type::F32, vec![5.0]);
    options.count = uniform_value(three_rs::nodes::Type::F32, vec![32.0]);
    let mut radial = MeshBasicNodeMaterial::new();
    radial.fragment_node = Some(three_rs::materials::render_output(
        three_rs::nodes::display::radial_blur(&pass_rt, &options),
        three_rs::ToneMapping::Neutral,
    ));
    radial.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("radial_blur_quad", &radial, SetupContext::default());

    // …and its scene: one flat-shaded instanced `MeshStandardMaterial` with
    // `setColorAt()` colours, under a hemisphere light and a point light.
    let mut radial_scene = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 0.0);
    radial_scene.flat_shading = true;
    show(
        "radial_blur_scene",
        &radial_scene,
        SetupContext {
            instance_count: Some(100),
            instanced: true,
            instance_color: Some(100),
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Hemisphere,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Point,
                    shadow_map: None,
                },
            ],
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_ssaa: the accumulation quad. `texture( rt )`
    // — with its `mat3x3` uv matrix — times the sample weight, unpremultiplied,
    // on a material whose `premultipliedAlpha` premultiplies it again.
    let sample_rt = Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float);
    let (sample_weight, _cell) = uniform_settable(three_rs::nodes::Type::F32, vec![0.125]);
    let mut ssaa = MeshBasicNodeMaterial::new();
    ssaa.name = "SSAA";
    ssaa.fragment_node = Some(unpremultiply_alpha(texture(&sample_rt).mul(sample_weight)));
    ssaa.transparent = true;
    ssaa.depth_test = false;
    ssaa.depth_write = false;
    ssaa.premultiplied_alpha = true;
    ssaa.blending = three_rs::materials::Blending::Additive;
    ssaa.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("ssaa_quad", &ssaa, SetupContext::default());

    // …its `RenderPipeline` quad, which is `renderOutput` over the pass
    // texture with no tone mapping at all.
    // Built from a real `PassNode`, so this is the port's own graph and not a
    // hand-rolled stand-in: `renderOutput( passNode.getTextureNode() )`.
    let accumulator = three_rs::PassNode::new();
    let mut ssaa_output = MeshBasicNodeMaterial::new();
    ssaa_output.name = "RenderPipeline";
    ssaa_output.fragment_node = Some(three_rs::materials::render_output(
        accumulator.node(),
        three_rs::ToneMapping::None,
    ));
    ssaa_output.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "ssaa_render_pipeline_quad",
        &ssaa_output,
        SetupContext::default(),
    );

    // …and its scene: one instanced `MeshStandardMaterial` with `setColorAt()`
    // colours, under three point lights and an ambient one. Smooth-shaded,
    // unlike radial_blur's.
    let ssaa_scene = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 0.0);
    show(
        "ssaa_scene",
        &ssaa_scene,
        SetupContext {
            instance_count: Some(120),
            instanced: true,
            instance_color: Some(120),
            lights: (0..3)
                .map(|index| LightDesc {
                    index,
                    kind: LightKind::Point,
                    shadow_map: None,
                })
                .chain(std::iter::once(LightDesc {
                    index: 3,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                }))
                .collect(),
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_bloom_selective (part A): the MRT scene
    // material. One `MeshBasicNodeMaterial` per sphere, each with
    // `mrtNode = mrt( { bloomIntensity: uniform( 0 or 1 ) } )` over the pass's
    // `mrt( { output, bloomIntensity: float( 0 ) } )`. The fragment stage's
    // `OutputType` struct and its two `output.mN` lines are the whole of what
    // part A adds; diffed against `m00`/`m01` of the scout's dump.
    let mut bloom_scene = MeshBasicNodeMaterial::new();
    bloom_scene.color = Color::new(0.25, 0.5, 0.75);
    bloom_scene.mrt_node = Some(three_rs::nodes::mrt(vec![(
        "bloomIntensity",
        uniform_value(three_rs::nodes::Type::F32, vec![1.0]),
    )]));
    show(
        "bloom_selective_scene",
        &bloom_scene,
        SetupContext {
            mrt: Some(three_rs::materials::MrtContext {
                node: three_rs::nodes::mrt(vec![
                    ("output", output_property()),
                    ("bloomIntensity", float(0.0)),
                ]),
                attachments: vec!["output".to_string(), "bloomIntensity".to_string()],
                output_types: Vec::new(),
            }),
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_bloom_selective (part B): the twelve bloom
    // quads and the final `RenderPipeline` one, built from a real `BloomNode`
    // over a real `PassNode` — so these are the port's own graphs, uniform
    // numbering and all, and not hand-rolled stand-ins.
    //
    // The pass is the page's: `mrt( { output, bloomIntensity: float( 0 ) } )`,
    // and the bloom input is `outputPass.mul( bloomIntensityPass )`.
    let bloom_pass = three_rs::PassNode::new();
    bloom_pass.set_mrt(three_rs::nodes::mrt(vec![
        ("output", output_property()),
        ("bloomIntensity", float(0.0)),
    ]));
    let bloom_node = three_rs::nodes::display::bloom(
        bloom_pass
            .texture_node("output")
            .mul(bloom_pass.texture_node("bloomIntensity")),
    );

    // `m03`, then `m05..m09`, then `m11`. The vertical blur of each mip is the
    // same module as its horizontal one with a different input texture and a
    // different `direction` uniform value, so only the horizontal of each pair
    // is dumped — three.js has five `Bloom_separable` modules for the same
    // reason, having swapped `colorTexture.value` instead.
    let materials = bloom_node.quad_materials();
    let labels = [
        "bloom_high_pass",
        "bloom_separable_0",
        "bloom_separable_1",
        "bloom_separable_2",
        "bloom_separable_3",
        "bloom_separable_4",
        "bloom_comp",
    ];
    let indices = [0usize, 1, 3, 5, 7, 9, 11];
    for (label, index) in labels.iter().zip(indices) {
        let mut quad = materials[index].clone();
        quad.vertex_node = Some(three_rs::materials::quad_vertex_node());
        show(label, &quad, SetupContext::default());
    }

    // `m12`: `outputNode = outputPass.add( bloomPass ).renderOutput()` with
    // `outputColorTransform = false`, under neutral tone mapping.
    let mut bloom_output = MeshBasicNodeMaterial::new();
    bloom_output.name = "RenderPipeline";
    bloom_output.fragment_node = Some(three_rs::materials::render_output(
        bloom_pass.texture_node("output").add(bloom_node.node()),
        three_rs::ToneMapping::Neutral,
    ));
    bloom_output.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "bloom_render_pipeline_quad",
        &bloom_output,
        SetupContext::default(),
    );

    // rung webgpu_postprocessing_difference: the `RenderPipeline` quad, which
    // is the whole effect — four TSL lines over the pass's current and
    // previous textures, then `renderOutput` with `NeutralToneMapping`.
    // Diffed against `dump-difference/m04_fragment_fragment_RenderPipeline.wgsl`.
    // Built from a real `PassNode`, so the `getTextureNode()` /
    // `getPreviousTextureNode()` pair is the port's own graph: one var each,
    // not the `to_var` pair a pass *used as a value* emits.
    let difference_pass = three_rs::PassNode::new();
    let current = difference_pass.texture_node(three_rs::renderer::OUTPUT_ATTACHMENT);
    let previous = difference_pass.previous_texture_node(three_rs::renderer::OUTPUT_ATTACHMENT);
    let frame_diff = previous.sub(current.clone()).abs();
    let saturation_amount = luminance(frame_diff).mul(1000.0).clamp(0.0, 3.0);
    let mut difference_quad = MeshBasicNodeMaterial::new();
    difference_quad.name = "RenderPipeline";
    difference_quad.fragment_node = Some(three_rs::materials::render_output(
        saturation(current, saturation_amount),
        three_rs::ToneMapping::Neutral,
    ));
    difference_quad.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("difference_quad", &difference_quad, SetupContext::default());

    // …and its scene: one `MeshBasicMaterial` with a `map` and linear fog,
    // against `m01`/`m02` of the same dump.
    let crate_gif = Texture::new(256, 256, Some(vec![0; 256 * 256 * 4]));
    let mut difference_scene = MeshBasicNodeMaterial::new();
    difference_scene.map = Some(crate_gif);
    show_fog(
        "difference_scene",
        &difference_scene,
        SetupContext::default(),
        Some(
            &three_rs::SceneFog::from(three_rs::Fog::new(Color::from_hex(0x0487e2), 7.0, 25.0))
                .node(),
        ),
    );

    // rung webgpu_postprocessing_direct: the `DirectRenderPipeline` hook, which
    // inlines the output transform at the end of *every* material's fragment
    // shader. Diffed against `dump-direct/m03_fragment_fragment.wgsl` (the
    // spheres) and `m01_…_Background.material.wgsl` (the background quad).
    //
    // The hook's node is what `_updateContext()` builds: `renderOutput(
    // vec4( saturation( output.rgb, uniform( 0 ) ), output.a ),
    // NeutralToneMapping )`, reading the material's own result back out of the
    // `Output` property the hook has just assigned it to.
    let direct_hook = three_rs::materials::OutputContext {
        node: three_rs::materials::render_output(
            vec4_join(vec![
                saturation(
                    output_property().rgb(),
                    uniform_value(three_rs::nodes::Type::F32, vec![0.0]),
                ),
                output_property().a(),
            ]),
            three_rs::ToneMapping::Neutral,
        ),
    };
    let direct_context = SetupContext {
        output: Some(direct_hook.clone()),
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Directional,
                shadow_map: None,
            },
        ],
        ..SetupContext::default()
    };
    let mut direct_scene = MeshBasicNodeMaterial::phong(Color::from_hex(0x888888));
    direct_scene.flat_shading = true;
    show("direct_scene", &direct_scene, direct_context);

    // The background quad of the same frame: `Background.material` with the
    // substituted `uniform( color )` node, and the same inline tail.
    let mut direct_background = MeshBasicNodeMaterial::new();
    direct_background.name = "Background.material";
    direct_background.color_node = Some(three_rs::materials::background_node_color_node(
        uniform_value(three_rs::nodes::Type::Vec3, vec![0.0, 0.0, 0.0]),
    ));
    direct_background.vertex_node = Some(three_rs::materials::background_vertex_node());
    show(
        "direct_background",
        &direct_background,
        SetupContext {
            output: Some(direct_hook),
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_anamorphic: the `backgroundNode` skybox,
    // against `m01` — a screen-space vignette, so it is also where
    // `screenUV.distance( 0.5 )` has to splat its scalar operand.
    let mut anamorphic_background = MeshBasicNodeMaterial::new();
    anamorphic_background.color_node = Some(three_rs::materials::background_node_color_node(mix(
        Color::from_hex(0x111111),
        Color::from_hex(0x000000),
        distance(screen_uv(), float(0.5)).mul(float(2.0)),
    )));
    anamorphic_background.vertex_node = Some(three_rs::materials::background_vertex_node());
    anamorphic_background.side = Side::Back;
    anamorphic_background.depth_test = false;
    anamorphic_background.depth_write = false;
    anamorphic_background.fog = false;
    show(
        "anamorphic_background",
        &anamorphic_background,
        SetupContext::default(),
    );

    // rung webgpu_postprocessing_anamorphic: the instanced spheres, against
    // `m02`/`m03`. The `positionNode` is applied *after* the instance matrix,
    // so its `positionLocal` is the already-instanced one — that ordering is
    // the whole content of the vertex diff.
    let mut anamorphic_scene = MeshBasicNodeMaterial::new();
    anamorphic_scene.color = Color::from_hex(0xffffff);
    let time_scale = uniform_value(three_rs::nodes::Type::F32, vec![0.5]);
    let bob = time()
        .add(
            instance_index()
                .to(three_rs::nodes::Type::F32)
                .mul(float(0.5)),
        )
        .mul(time_scale)
        .sin()
        .mul(float(5.0));
    anamorphic_scene.position_node =
        Some(position_local().add(vec3_join(vec![float(0.0), bob, float(0.0)])));
    show(
        "anamorphic_scene",
        &anamorphic_scene,
        SetupContext {
            instance_count: Some(200),
            instanced: true,
            instance_color: Some(200),
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_anamorphic: the `rtt()` quad, the streak that
    // reads it, and the final `RenderPipeline` quad, against `m05`, `m07` and
    // `m17` of the scout's `dump-anamorphic/`.
    //
    // The high pass is the example's own `anamorphic_high_pass`, included from
    // the example rather than rebuilt here, so what is diffed is the graph the
    // graded frame actually runs.
    let anamorphic_pass = three_rs::PassNode::new();
    let samples = uniform_value(three_rs::nodes::Type::F32, vec![80.0]);
    let mut anamorphic_bright_pass = None;
    let anamorphic_bloom = three_rs::nodes::display::BloomNode::with_high_pass(
        anamorphic_pass.texture_node("output"),
        |args| {
            let (node, high_pass) =
                webgpu_postprocessing_anamorphic::anamorphic_high_pass(args, samples);
            anamorphic_bright_pass = Some(node);
            high_pass
        },
    );
    let anamorphic_bright_pass = anamorphic_bright_pass.expect("the high pass built its rtt()");

    // `m05`: the bright pass proper, drawn into the `rtt()` target.
    let mut anamorphic_rtt = anamorphic_bright_pass.quad_material().clone();
    anamorphic_rtt.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("anamorphic_rtt", &anamorphic_rtt, SetupContext::default());

    // `m07`: the eighty-tap horizontal streak over that target, which is where
    // `Loop( { start, end } )`'s node-valued start reaches the loop header.
    let mut anamorphic_high_pass = anamorphic_bloom.quad_materials()[0].clone();
    anamorphic_high_pass.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "anamorphic_high_pass",
        &anamorphic_high_pass,
        SetupContext::default(),
    );

    // `m17`: `scenePass.add( bloomPass.mul( tintColor ) )` — a `vec4` plus a
    // `vec4 * vec3`, so the tint widens with `w = 1.0`.
    let tint_color = uniform_value(three_rs::nodes::Type::Vec3, vec![0.478, 0.541, 1.0]);
    let mut anamorphic_output = MeshBasicNodeMaterial::new();
    anamorphic_output.name = "RenderPipeline";
    anamorphic_output.fragment_node = Some(three_rs::materials::render_output(
        anamorphic_pass
            .node()
            .add(anamorphic_bloom.node().mul(tint_color)),
        three_rs::ToneMapping::Neutral,
    ));
    anamorphic_output.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "anamorphic_render_pipeline_quad",
        &anamorphic_output,
        SetupContext::default(),
    );
    // rung webgpu_postprocessing_bloom: the scene's own two materials, against
    // `scouts/webgpu_postprocessing_bloom/dump/m0{0,1}_*_constant1.wgsl` and
    // `m02_fragment_fragment_HoloFillDark.wgsl`.
    //
    // These come out of `GLTFLoader` rather than being spelled out, so what is
    // diffed is the material `assignFinalMaterial()` actually built — the
    // `vertexColors` clone included. `constant1` is `DoubleSide`, opaque, with
    // an emissive factor; `HoloFillDark` is the `alphaMode: 'BLEND'` one, so
    // `m02` is the free check on the transparent, `FrontSide` path.
    //
    // The lights are the page's, in the order the scene graph hands them to
    // `LightsNode`: the point light is a child of the camera, which is added
    // to the scene before the ambient light.
    {
        let three = three_rs::testing::three_js_dir();
        let gltf = three_rs::loaders::GltfLoader::load(
            three.join("examples/models/gltf/PrimaryIonDrive.glb"),
        )
        .expect("three-rs: PrimaryIonDrive.glb is in three.js' examples");

        let lit = SetupContext {
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Point,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
            ],
            // `COLOR_0` is a `VEC4` on every one of the file's primitives, so
            // the attribute is read whole rather than widened from a `vec3`.
            vertex_color_size: 4,
            has_tangent_attribute: false,
            geometry_attributes: Vec::new(),
            ..SetupContext::default()
        };

        // `Material.name` is a `&'static str` in the port, so a loaded
        // material carries none and the two are picked out by the mesh they
        // are on instead — `<mesh>_<material>_<primitive>` is three's own
        // `createUniqueName` for a multi-primitive mesh, so the name says
        // which material it is.
        let mut seen: Vec<String> = Vec::new();
        gltf.scene.traverse(&mut |node| {
            let object = node.borrow();
            let label = match object.name.as_str() {
                "circle_constant1_0" => "bloom_scene_constant1",
                "circle_HoloFillDark_0" => "bloom_scene_HoloFillDark",
                _ => return,
            };
            let Some(mesh) = object.payload.mesh() else {
                return;
            };
            let Some(material) = &mesh.material else {
                return;
            };
            seen.push(label.to_string());
            show(label, material, lit.clone());
        });
        assert_eq!(seen.len(), 2, "three-rs: both scene materials were dumped");

        // `m03`/`m04` and `m13`: the same `BloomNode` as part B above but over
        // a plain, single-texture pass — `bloom( scenePassColor )`, no MRT — and
        // the page's `RenderPipeline` quad, which here keeps
        // `outputColorTransform` on with `ReinhardToneMapping`. The five
        // separable quads and the composite are byte-identical to part B's and
        // are not dumped twice.
        let scene_pass = three_rs::PassNode::new();
        let bloom_node = three_rs::nodes::display::bloom(scene_pass.texture_node("output"));

        let mut high_pass = bloom_node.quad_materials()[0].clone();
        high_pass.vertex_node = Some(three_rs::materials::quad_vertex_node());
        show(
            "bloom_high_pass_single",
            &high_pass,
            SetupContext::default(),
        );

        let mut output = MeshBasicNodeMaterial::new();
        output.name = "RenderPipeline";
        output.fragment_node = Some(three_rs::materials::render_output(
            scene_pass.texture_node("output").add(bloom_node.node()),
            three_rs::ToneMapping::Reinhard,
        ));
        output.vertex_node = Some(three_rs::materials::quad_vertex_node());
        show(
            "bloom_render_pipeline_quad_reinhard",
            &output,
            SetupContext::default(),
        );
    }

    // rung 5: the three teapots and the light spheres, against
    // `target/dumps/webgpu_lights_phong/`.
    let fog = fog(Color::from_hex(0xFF00FF), range_fog_factor(12.0, 30.0));
    let four = SetupContext {
        lights: (0..4)
            .map(|index| LightDesc {
                index,
                kind: LightKind::Point,
                shadow_map: None,
            })
            .collect(),
        ..SetupContext::default()
    };

    let normal_map_texture = Texture::new(512, 512, Some(vec![0; 4]));
    let alpha_texture = Texture::new(512, 512, Some(vec![0; 4]));

    let grey = Color::from_hex(0x555555);

    let mut left = MeshBasicNodeMaterial::phong(grey);
    left.lights_node = Some(vec![0]);
    left.specular_node = Some(texture(&alpha_texture));
    show_fog("phong_left", &left, four.clone(), Some(&fog));

    let mut centre = MeshBasicNodeMaterial::phong(grey);
    centre.normal_node = Some(normal_map(texture(&normal_map_texture)));
    centre.shininess = 80.0;
    show_fog("phong_centre", &centre, four.clone(), Some(&fog));

    let mut right = MeshBasicNodeMaterial::phong(grey);
    right.lights_node = Some(vec![1]);
    right.specular_node = Some(mix(
        Color::from_hex(0x0000FF),
        Color::from_hex(0xFF0000),
        checker(uv().mul(5.0)),
    ));
    right.shininess = 90.0;
    show_fog("phong_right", &right, four.clone(), Some(&fog));

    // rung 8: the four physical materials, against
    // `handoff/scouts/rung8/MeshStandardMaterial_*`.
    let bulb_lights = |shadow: Option<ShadowMap>| SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Point,
                shadow_map: shadow,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Hemisphere,
                shadow_map: None,
            },
        ],
        ..SetupContext::default()
    };
    let two_lights = bulb_lights(None);

    let mut bulb = MeshBasicNodeMaterial::standard(Color::from_hex(0x000000), 1.0, 0.0);
    bulb.emissive = Color::from_hex(0xffffee);
    bulb.emissive_intensity = 1.0;
    show("standard_bulb", &bulb, two_lights.clone());

    let brick_for_shadow = Texture::new(512, 512, Some(vec![0; 4]));
    let hardwood = Texture::new(1024, 1024, Some(vec![0; 4]));
    let hardwood_bump = Texture::new(1024, 1024, Some(vec![0; 4]));
    let hardwood_roughness = Texture::new(1024, 1024, Some(vec![0; 4]));
    let mut floor = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 0.8, 0.2);
    floor.map = Some(hardwood.clone());
    floor.bump_map = Some(hardwood_bump.clone());
    floor.roughness_map = Some(hardwood_roughness.clone());
    show("standard_floor", &floor, two_lights.clone());
    // The same floor material with the bulb's shadow wired in: the one
    // `receiveShadow` mesh of the scene. Target: `MeshStandardMaterial_18`.
    show(
        "standard_floor_shadow",
        &floor,
        bulb_lights(Some(ShadowMap::Cube(
            three_rs::textures::CubeDepthTexture::new(512),
        ))),
    );
    // `ShadowBaseNode._getShadowMaterial()` for a casting material with a map.
    // Target: `ShadowMaterial_24`.
    let mut shadow = MeshBasicNodeMaterial::new();
    shadow.color_node = Some(vec4_join(vec![
        vec3(0.0, 0.0, 0.0),
        float(1.0).mul(texture(&brick_for_shadow).a()),
    ]));
    shadow.side = Side::Back;
    show("shadow_material", &shadow, SetupContext::default());

    let brick = Texture::new(512, 512, Some(vec![0; 4]));
    let brick_bump = Texture::new(512, 512, Some(vec![0; 4]));
    let mut cube_material = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 0.7, 0.2);
    cube_material.map = Some(brick.clone());
    cube_material.bump_map = Some(brick_bump.clone());
    show("standard_cube", &cube_material, two_lights.clone());

    let earth = Texture::new(2048, 1024, Some(vec![0; 4]));
    let earth_specular = Texture::new(2048, 1024, Some(vec![0; 4]));
    let mut ball = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 0.5, 1.0);
    ball.map = Some(earth.clone());
    ball.metalness_map = Some(earth_specular.clone());
    show("standard_ball", &ball, two_lights);

    let mut sphere = MeshBasicNodeMaterial::phong(Color::new(1.0, 1.0, 1.0));
    sphere.lights = false;
    sphere.color_node = Some(Color::from_hex(0x0040ff).into());
    show_fog("phong_light_sphere", &sphere, four.clone(), Some(&fog));

    // The instanced-attribute path: the same material as rung 2's, with an
    // instance count whose matrices (2000 * 64 = 128000 bytes) and whose
    // `range()` (2000 * 16 = 32000 bytes) straddle the 64 KiB uniform buffer
    // limit, so the matrix becomes four instanced `vec4` attributes and the
    // range stays a uniform buffer. Nothing in the ladder reaches this yet;
    // rung 13 (20000 sprites) and sdf-text's glyph quads do.
    const MANY: usize = 2000;
    let mut many = MeshBasicNodeMaterial::new();
    many.color_node = Some(mix(
        normal_world(),
        three_rs::materials::instanced_range(
            Color::new(0.0, 1.0, 0.0),
            Color::new(0.0, 0.0, 1.0),
            MANY,
        )
        .xyz(),
        osc_sine(time().mul(float(0.1))),
    ));
    show(
        "instance_mesh_2000",
        &many,
        SetupContext {
            instance_count: Some(MANY),
            instanced: true,
            ..SetupContext::default()
        },
    );

    // rung 6: the morphing box, against
    // `handoff/scouts/rung6/MeshPhongNodeMaterial.{vert,frag}-r186.wgsl`.
    let geometry = std::rc::Rc::new(morphtargets::create_geometry());
    let mut morph = MeshBasicNodeMaterial::phong(Color::from_hex(0xff0000));
    morph.flat_shading = true;
    show(
        "morphtargets",
        &morph,
        SetupContext {
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Point,
                    shadow_map: None,
                },
            ],
            morph: three_rs::nodes::morph::get_entry(&geometry),
            ..SetupContext::default()
        },
    );

    // rung 13: the galaxy's `SpriteNodeMaterial`, against
    // `handoff/scouts/rung13/{vertex,fragment}-r186.wgsl`.
    show(
        "tsl_galaxy_sprite",
        &webgpu_tsl_galaxy::galaxy_material(),
        SetupContext {
            instance_count: Some(webgpu_tsl_galaxy::COUNT),
            instanced: true,
            ..SetupContext::default()
        },
    );

    // rung 7: `webgpu_shadowmap`, against
    // `handoff/scouts/rung7/m0*-r186.wgsl`. Light order is the scene order:
    // ambient, spot, directional.
    let shadow_fog =
        three_rs::SceneFog::from(three_rs::Fog::new(Color::from_hex(0x222244), 50.0, 100.0)).node();

    let mut background = MeshBasicNodeMaterial::new();
    background.color_node = Some(three_rs::materials::background_node_color_node(
        Color::from_hex(0x222244).into(),
    ));
    background.vertex_node = Some(three_rs::materials::background_vertex_node());
    background.side = Side::Back;
    background.depth_test = false;
    background.depth_write = false;
    background.fog = false;
    show("shadowmap_background", &background, SetupContext::default());

    let spot_map = DepthTexture::new();
    let dir_map = DepthTexture::new();
    let lit = |shadows: bool| SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Spot,
                shadow_map: shadows.then(|| ShadowMap::Planar(spot_map.clone())),
            },
            LightDesc {
                index: 2,
                kind: LightKind::Directional,
                shadow_map: shadows.then(|| ShadowMap::Planar(dir_map.clone())),
            },
        ],
        ..SetupContext::default()
    };

    // The pillars and the torus knot share one `MeshPhongNodeMaterial`; only
    // the knot's clone carries the mask, and only the ground receives shadows.
    let mut pillars = MeshBasicNodeMaterial::phong(Color::from_hex(0x999999));
    pillars.shininess = 0.0;
    pillars.specular = Color::from_hex(0x222222);
    show_fog(
        "shadowmap_phong_pillars",
        &pillars,
        lit(false),
        Some(&shadow_fog),
    );

    let mut knot = pillars.clone();
    knot.transparent = true;
    knot.mask_node = Some(
        mx_fractal_noise_float(position_local().mul(0.1), 3, 2.0, 0.5, 1.0)
            .x()
            .greater_than(0.0),
    );
    show_fog("shadowmap_phong_knot", &knot, lit(true), Some(&shadow_fog));

    let ground_position = || {
        let pos = to_var(None, position_world());
        let sum = to_var(
            None,
            pos.clone().xz().add(
                mx_fractal_noise_vec3(position_world().mul(2.0), 3, 2.0, 0.5, 1.0)
                    .saturate()
                    .xz(),
            ),
        );
        let statements = vec![
            pos.clone().x().assign(sum.clone().element_node(int(0))),
            pos.clone().z().assign(sum.element_node(int(1))),
        ];
        (pos, statements)
    };

    let mut ground = MeshBasicNodeMaterial::phong(Color::from_hex(0x999999));
    ground.shininess = 0.0;
    ground.specular = Color::from_hex(0x111111);
    let (pos, statements) = ground_position();
    ground.received_shadow_position_node = Some(block(statements, pos));
    let (_pos, statements) = ground_position();
    ground.color_node = Some(block(
        statements,
        mx_fractal_noise_vec3(position_world().mul(2.0), 3, 2.0, 0.5, 1.0)
            .saturate()
            .zzz()
            .mul(0.2)
            .add(0.5),
    ));
    show_fog(
        "shadowmap_phong_ground",
        &ground,
        lit(true),
        Some(&shadow_fog),
    );

    // The three `ShadowMaterial` programs, one per source material.
    show(
        "shadowmap_shadow_pillars",
        &three_rs::materials::shadow_material(&pillars),
        SetupContext::default(),
    );
    show(
        "shadowmap_shadow_ground",
        &three_rs::materials::shadow_material(&ground),
        SetupContext::default(),
    );
    show(
        "shadowmap_shadow_knot",
        &three_rs::materials::shadow_material(&knot),
        SetupContext::default(),
    );

    // rung `webgpu_shadowmap_vsm`, against three's
    // `target/dumps/webgpu_shadowmap_vsm/m*.wgsl`: the same Phong scene
    // without the noise, `renderer.shadowMap.type = VSMShadowMap`. Every
    // mesh casts *and* receives, so there is one lit program; the shadow
    // pass draws each material's own side (`shadow_material_for`), which is
    // pipeline state and does not show in the WGSL.
    let vsm_spot = DepthTexture::new();
    let vsm_vertical = Texture::new(256, 256, None);
    let vsm_horizontal = Texture::new(256, 256, None);
    // `RGFormat` / `HalfFloatType`, as `ShadowNode` creates both targets.
    vsm_vertical.set_format(wgpu::TextureFormat::Rg16Float);
    vsm_horizontal.set_format(wgpu::TextureFormat::Rg16Float);
    let vsm_dir_moments = Texture::new(512, 512, None);
    vsm_dir_moments.set_format(wgpu::TextureFormat::Rg16Float);
    let mut vsm_vertical_material = MeshBasicNodeMaterial::new();
    vsm_vertical_material.fragment_node = Some(three_rs::lights::vsm_pass_vertical(1, &vsm_spot));
    vsm_vertical_material.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show_into(
        "shadowmap_vsm_vertical",
        &vsm_vertical_material,
        SetupContext::default(),
        None,
        2,
    );
    let mut vsm_horizontal_material = MeshBasicNodeMaterial::new();
    vsm_horizontal_material.fragment_node =
        Some(three_rs::lights::vsm_pass_horizontal(1, &vsm_vertical));
    vsm_horizontal_material.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show_into(
        "shadowmap_vsm_horizontal",
        &vsm_horizontal_material,
        SetupContext::default(),
        None,
        2,
    );
    let vsm_lit = SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Spot,
                shadow_map: Some(ShadowMap::Filtered {
                    map: ShadowFilterMap::Moments(vsm_horizontal.clone()),
                    filter: ShadowFilter::Vsm,
                }),
            },
            LightDesc {
                index: 2,
                kind: LightKind::Directional,
                shadow_map: Some(ShadowMap::Filtered {
                    map: ShadowFilterMap::Moments(vsm_dir_moments.clone()),
                    filter: ShadowFilter::Vsm,
                }),
            },
        ],
        ..SetupContext::default()
    };
    show_fog("shadowmap_vsm_phong", &pillars, vsm_lit, Some(&shadow_fog));

    // rung `webgpu_shadowmap_pointlight`, against
    // `target/dumps/webgpu_shadowmap_pointlight/m*.wgsl`: the alpha-mapped,
    // alpha-tested double-sided spheres (m06), the back-sided room box (m08)
    // and the shadow pass's override material for the spheres (m04).
    let bars = Texture::new(2, 2, Some(vec![0; 16]));
    let two_points = SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Point,
                shadow_map: Some(ShadowMap::Cube(three_rs::textures::CubeDepthTexture::new(
                    128,
                ))),
            },
            LightDesc {
                index: 2,
                kind: LightKind::Point,
                shadow_map: Some(ShadowMap::Cube(three_rs::textures::CubeDepthTexture::new(
                    128,
                ))),
            },
        ],
        ..SetupContext::default()
    };
    let mut cage = MeshBasicNodeMaterial::phong(Color::from_hex(0xffffff));
    cage.side = Side::Double;
    cage.alpha_map = Some(bars.clone());
    cage.alpha_test = 0.5;
    show("pointlight_cage", &cage, two_points.clone());
    let mut room = MeshBasicNodeMaterial::phong(Color::from_hex(0xa0adaf));
    room.shininess = 10.0;
    room.specular = Color::from_hex(0x111111);
    room.side = Side::Back;
    show("pointlight_room", &room, two_points);
    show(
        "pointlight_cage_shadow",
        &three_rs::materials::shadow_material_for(&cage, Default::default()),
        SetupContext::default(),
    );

    // rung `webgpu_materials`: the TSL breadth example, against
    // `scouts/scouts/webgpu_materials/dump/m*.wgsl`.
    // The uv-grid texture every textured material in the page shares (one
    // `TextureLoader.load`, so one `Texture` and one texture matrix uniform).
    let uv_texture = Texture::new(1024, 1024, Some(vec![0; 4]));
    let opacity_texture = Texture::new(512, 512, Some(vec![0; 4]));

    let colour = |label: &str, node: three_rs::nodes::NodeRef| {
        let mut m = MeshBasicNodeMaterial::new();
        m.color_node = Some(node);
        show(label, &m, SetupContext::default());
    };

    colour("materials_position_local", position_local());
    colour("materials_position_world", position_world());
    colour("materials_normal_local", normal_local());
    colour("materials_normal_world", normal_world());
    colour("materials_normal_view", normal_view());
    colour("materials_texture", texture(&uv_texture));
    colour(
        "materials_camera_projection",
        camera_projection_matrix().mul(position_local()),
    );

    let mut opacity = MeshBasicNodeMaterial::new();
    opacity.color_node = Some(Color::from_hex(0x0099ff).into());
    opacity.opacity_node = Some(texture(&uv_texture));
    opacity.transparent = true;
    show("materials_opacity", &opacity, SetupContext::default());

    let mut alpha_test = MeshBasicNodeMaterial::new();
    alpha_test.color_node = Some(texture(&uv_texture));
    alpha_test.opacity_node = Some(texture(&opacity_texture));
    alpha_test.alpha_test_node = Some(float(0.5));
    show("materials_alpha_test", &alpha_test, SetupContext::default());

    let (_grid_geometry, grid_material) = three_rs::helpers::GridHelper::parts(
        1000.0,
        40,
        Color::from_hex(0x303030),
        Color::from_hex(0x303030),
    );
    show("materials_grid", &grid_material, SetupContext::default());

    // Materials 28 and 29 of the page: `Fn( ( input ) => vec3( 0.299, 0.587,
    // 0.114 ).dot( input.color.xyz ) )` called with the texture, and the same
    // body with the texture captured and no inputs at all. Neither `Fn()` has
    // a layout, so both inline, and three emits byte-identical WGSL for the
    // two — which is why they share one pipeline. The port gets that for free:
    // an inlined `FnDef` contributes nothing to the graph but its body.
    let desaturate = inline_fn(1, three_rs::nodes::Type::F32, |args| {
        vec3(0.299, 0.587, 0.114).dot(args[0].clone().xyz())
    });
    colour(
        "materials_desaturate_fn",
        call(&desaturate, vec![texture(&uv_texture)]),
    );
    colour(
        "materials_desaturate_captured",
        vec3(0.299, 0.587, 0.114).dot(texture(&uv_texture).xyz()),
    );

    colour(
        "materials_triplanar",
        triplanar_texture(&uv_texture, None, None, float(0.01)),
    );
    colour(
        "materials_screen_uv",
        texture_uv(&uv_texture, screen_uv().flip_y()),
    );

    // Materials 30 and 31 of the page: hand-written WGSL through `wgslFn`.
    // The source text is copied through verbatim, including the example
    // file's own indentation and the whitespace a JS template literal leaves
    // after the closing brace, so these two string literals are written with
    // the same tabs three's are.
    let desaturate_wgsl = wgsl_fn(
        "
					fn desaturate( color:vec3<f32> ) -> vec3<f32> {

						let lum = vec3<f32>( 0.299, 0.587, 0.114 );

						return vec3<f32>( dot( lum, color ) );

					}
				",
        vec![],
    );
    let some_wgsl = wgsl_fn(
        "
					fn someFn( color:vec3<f32> ) -> vec3<f32> {

						return desaturate( color );

					}
				",
        vec![three_rs::nodes::tsl::code(&desaturate_wgsl)],
    );
    colour(
        "materials_wgsl_include",
        call_wgsl(&some_wgsl, vec![("color", texture(&uv_texture).xyz())]),
    );

    let get_sample = wgsl_fn(
        "
					fn getWGSLTextureSample( tex: texture_2d<f32>, tex_sampler: sampler, uv:vec2<f32> ) -> vec4<f32> {

						return textureSample( tex, tex_sampler, uv ) * vec4<f32>( 0.0, 1.0, 0.0, 1.0 );

					}
				",
        vec![],
    );
    // One `texture( uvTexture )` node bound to both the texture and the
    // sampler parameter, which is how three's example writes it.
    let texture_node = texture(&uv_texture);
    colour(
        "materials_wgsl_texture",
        call_wgsl(
            &get_sample,
            vec![
                ("tex", texture_node.clone()),
                ("tex_sampler", texture_node),
                ("uv", uv()),
            ],
        ),
    );

    // Material 34 of the page: a `Loop()` used as a `colorNode`. `LoopNode`
    // is a *statement* node — its `generate()` writes the `for` and returns an
    // empty snippet — so `vec4( colorNode )` in `setupDiffuseColor()` casts
    // nothing and three emits `DiffuseColor = vec4<f32>(  );`. The loop still
    // runs, its result is still discarded, and the teapot is opaque black.
    // The port reproduces this on purpose: see docs/nodes.md §8.
    const LOOP_COUNT: usize = 10;
    let i = loop_index();
    let out = to_var(None, vec4(0.0, 0.0, 0.0, 1.0));
    let scale_i = osc_sine(time())
        .mul(0.09)
        .mul(i.to(three_rs::nodes::Type::F32));
    // `scaleI.negate()` is read twice (the right and bottom taps). `Node::Neg`
    // is not one of the kinds `needs_var` promotes, so the temp three's usage
    // counter gives it has to be asked for here.
    let scale_i_neg = to_var(None, scale_i.clone().negate());
    let tap = |offset: three_rs::nodes::NodeRef| {
        out.assign(out.add(texture_uv(&uv_texture, uv().add(offset))))
    };
    colour(
        "materials_loop",
        loop_statement(
            LOOP_COUNT,
            i.clone(),
            vec![
                tap(vec2_join(vec![scale_i.clone(), float(0.0)])),
                tap(vec2_join(vec![scale_i_neg.clone(), float(0.0)])),
                tap(vec2_join(vec![float(0.0), scale_i])),
                tap(vec2_join(vec![float(0.0), scale_i_neg])),
            ],
        ),
    );

    let mut normal = MeshBasicNodeMaterial::normal();
    normal.opacity = 0.5;
    normal.transparent = true;
    show(
        "materials_normal_material",
        &normal,
        SetupContext::default(),
    );

    // The output pass, this time with ACES filmic tone mapping.
    let mut aces = MeshBasicNodeMaterial::new();
    aces.fragment_node = Some(three_rs::materials::output_fragment_node(
        &framebuffer,
        three_rs::ToneMapping::AcesFilmic,
    ));
    show(
        "shadowmap_output_color_transform",
        &aces,
        SetupContext::default(),
    );

    // rung 10: the scene's `backgroundNode`, against
    // `handoff/scouts/rung10/m0{0,1}_*_Background.material-r186.wgsl`.
    let mut background = MeshBasicNodeMaterial::new();
    background.name = "Background.material";
    background.vertex_node = Some(three_rs::materials::background_vertex_node());
    background.side = Side::Back;
    background.color_node = Some(three_rs::materials::background_node_color_node(
        screen_uv()
            .y()
            .mix(Color::from_hex(0x66bbff), Color::from_hex(0x4466ff)),
    ));
    show("skinning_background", &background, SetupContext::default());

    // rung 10: Michelle's skinned body, against
    // `handoff/scouts/rung10/m03_vertex_Ch03_Body-r186.wgsl`.
    let diffuse = Texture::new(512, 512, Some(vec![0; 4]));
    let glossiness = Texture::new(512, 512, Some(vec![0; 4]));
    let specular_map = Texture::new(512, 512, Some(vec![0; 4]));
    let normal_tex = Texture::new(512, 512, Some(vec![0; 4]));
    let mut body = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 1.0, 0.5);
    body.side = Side::Double;
    body.map = Some(diffuse);
    body.metalness_map = Some(glossiness.clone());
    body.roughness_map = Some(glossiness);
    body.specular_color_map = Some(specular_map);
    body.normal_map = Some(normal_tex);
    body.normal_scale = three_rs::math::Vector2::new(1.0, -1.0);
    body.ior = 1.45;
    show(
        "skinning_body",
        &body,
        SetupContext {
            skin: Some(three_rs::nodes::skinning::SkinEntry {
                bones: 65,
                previous: false,
            }),
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Point,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
            ],
            ..SetupContext::default()
        },
    );

    // rung 11: `webgpu_mesh_batch`'s `MeshBasicNodeMaterial` on a
    // `BatchedMesh`, against `handoff/scouts/rung11/{vertex,fragment}-r186.wgsl`.
    // The three data textures only have to exist for `batch()` to bind them,
    // so one geometry and one coloured instance is enough to build the graph.
    let batched = three_rs::objects::BatchedMesh::new(
        webgpu_mesh_batch::COUNT,
        3 * 512,
        3 * 1024,
        webgpu_mesh_batch::batch_material(),
    );
    let batch_entry = {
        let mut object = batched.borrow_mut();
        let mesh = object.payload.batched_mesh_mut().unwrap();
        let geometry_id = mesh.add_geometry(&three_rs::box_geometry(2.0, 2.0, 2.0, 1, 1, 1));
        let instance_id = mesh.add_instance(geometry_id);
        mesh.set_color_at(instance_id, &three_rs::Color::new(1.0, 1.0, 1.0));
        mesh.batch_entry()
    };
    show(
        "mesh_batch",
        &webgpu_mesh_batch::batch_material(),
        SetupContext {
            batch: Some(batch_entry),
            ..SetupContext::default()
        },
    );

    // Rung 12: the two compute kernels and the points material that reads what
    // they wrote. The kernels are the only programs in the tree with no
    // material behind them, so they go through `build_compute` instead of
    // `show`.
    let particles = webgpu_compute_points::particles();
    show_compute(
        "compute_points_precompute_velocity",
        particles.update.on_init.as_ref().unwrap(),
    );
    show_compute("compute_points_update_particles", &particles.update);
    show(
        "compute_points_material",
        &webgpu_compute_points::material(),
        SetupContext::default(),
    );
    // The screen and inverse-matrix uniforms, and the `If( … ).ElseIf( … )`
    // arm, on their own. This is the slice of `Line2NodeMaterial.mvpLine()`
    // that needs no geometry: the trimmed segment's `If`/`ElseIf`, the
    // screen-space offset scaled by `materialLineWidth`, the divide by
    // `viewport.w / screenDPR`, and the round trip back through
    // `modelWorldMatrixInverse * cameraWorldMatrix *
    // cameraProjectionMatrixInverse`. Three's own text for it is
    // `scouts/scouts/webgpu_lines_fat/dump/m00_vertex_vertex.wgsl`.
    //
    // It is here so the five uniforms are visible in this dump — every one of
    // them is a new `UniformSource`, and a uniform that reaches the wrong
    // group, or the wrong `f32` count, is a silent wrong frame.
    let mut screen = MeshBasicNodeMaterial::new();
    let start = to_var(
        Some("start"),
        model_view_matrix().mul(vec4(0.0, 0.0, 0.0, 1.0)),
    );
    let end = to_var(
        Some("end"),
        model_view_matrix().mul(vec4(1.0, 0.0, 0.0, 1.0)),
    );
    let clip_start = to_var(None, camera_projection_matrix().mul(start.clone()));
    let clip_end = to_var(None, camera_projection_matrix().mul(end.clone()));

    let direction = to_var(
        None,
        clip_end
            .xyz()
            .div(clip_end.w())
            .xy()
            .sub(clip_start.xyz().div(clip_start.w()).xy()),
    );
    let aspect = to_var(None, viewport().z().div(viewport().w()));
    let offset = to_var(None, vec2_join(vec![direction.y(), direction.x().negate()]));

    // `If( position.y.lessThan( 0.0 ), … ).ElseIf( position.y.greaterThan( 1.0
    // ), … )` — a nested `if`/`else`, exactly as `StackNode.ElseIf()` builds it.
    let trim = if_else_if(
        position_geometry().y().less_than(float(0.0)),
        vec![offset.sub_assign(direction.clone())],
        position_geometry().y().greater_than(float(1.0)),
        vec![offset.add_assign(direction.clone())],
    );

    let scaled = offset
        .mul(material_line_width())
        .div(viewport().w().div(screen_dpr()));
    let clip = to_var(
        None,
        position_geometry()
            .y()
            .less_than(float(0.5))
            .select(clip_start.clone(), clip_end.clone()),
    );
    let shifted = clip.add(vec4_join(vec![
        scaled.x().mul(clip.w()),
        scaled.y().mul(clip.w()),
        float(0.0),
        float(0.0),
    ]));
    let back = to_var(
        None,
        model_world_matrix_inverse()
            .mul(camera_world_matrix())
            .mul(camera_projection_matrix_inverse())
            .mul(shifted),
    );

    // The vars are emitted as statements ahead of the `If`, which is the order
    // `Line2NodeMaterial` builds them in; leave them to be pulled in by their
    // first *use* and each branch re-emits its own copy.
    screen.position_node = Some(block(
        vec![
            start,
            end,
            clip_start,
            clip_end,
            direction,
            aspect,
            offset.clone(),
            trim,
            clip.clone(),
        ],
        back.xyz().div(back.w()),
    ));
    show("screen_uniforms", &screen, SetupContext::default());

    // `webgpu_lines_fat`: the real `Line2NodeMaterial`, over a two-segment
    // `LineGeometry`. Three's own text for both stages is
    // `scouts/scouts/webgpu_lines_fat/dump/m00_vertex_vertex.wgsl` and
    // `m01_fragment_fragment.wgsl`; the divergences are in `docs/nodes.md` §8.
    //
    // The vertex-buffer block below is the other half of the gate: four
    // buffers, strides 12 / 24 / 8 / 24, two of them `stepMode: instance` with
    // two views each. Two vertex buffers where three has one would draw a
    // garbage ribbon and raise nothing.
    let mut fat = LineGeometry::new();
    fat.set_positions(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0]);
    fat.set_colors(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    let mut line2 = MeshBasicNodeMaterial::line2(Color::from_hex(0xffffff));
    line2.linewidth = 5.0;
    line2.vertex_colors = true;
    line2.alpha_to_coverage = false;
    show(
        "line2",
        &line2,
        SetupContext {
            geometry_attributes: fat.as_segments().geometry().attribute_descs(),
            ..SetupContext::default()
        },
    );

    // The same material with `alphaToCoverage`, which is the other branch of
    // `alphaLine()`: `smoothstep( 1 - dlen, 1 + dlen, len2 ).oneMinus()` in
    // place of the `discard`. `webgpu_lines_fat` does not take it — the
    // example's GUI does — but it is one flag away and a silent divergence if
    // it rots.
    let mut coverage = line2.clone();
    coverage.alpha_to_coverage = true;
    show(
        "line2_alpha_to_coverage",
        &coverage,
        SetupContext {
            geometry_attributes: fat.as_segments().geometry().attribute_descs(),
            ..SetupContext::default()
        },
    );

    // The `PMREMGenerator` materials of three.js 2f80402 on. Three's own dump
    // of `PMREM_ggx` and `PMREM_integration` is `m03`/`m04` and `m05`/`m06` in
    // `target/dumps/webgpu_pmrem_test/`; `PMREM_blur` is
    // `webgpu_postprocessing_ca`'s. All three read the generator's source
    // cube; the uniforms they are driven with change no code.
    let hdr_cube = CubeTexture::new(
        (0..6)
            .map(|_| Image::rgba16float(4, 4, &[0u16; 4 * 4 * 4]))
            .collect(),
    );
    show(
        "pmrem_cubemap",
        &three_rs::renderer::pmrem::cubemap_material(&hdr_cube),
        SetupContext::default(),
    );
    for (label, material) in three_rs::renderer::pmrem::dump_materials() {
        show(label, &material, SetupContext::default());
    }

    // `webgpu_pmrem_test`: `PMREM_equirect`, the 4-tap equirect-to-cube
    // material. Three's dump of it is `m00`/`m01` in
    // `target/dumps/webgpu_pmrem_test/`. The source is 1024×512,
    // as `spot1Lux.hdr` decodes; the shader does not depend on the size, but
    // the material is built from a texture so the binding has one.
    let equirect = Texture::data_rgba16float(4, 2, &[0u16; 4 * 2 * 4]);
    show(
        "pmrem_equirect",
        &three_rs::renderer::pmrem::equirect_material(&equirect),
        SetupContext::default(),
    );

    // `webgpu_pmrem_equirectangular`'s `scene.backgroundNode = pmremTexture(
    // map, normalWorldGeometry, uniform( 0.5 ) )` — three's `m05`/`m06` in
    // `dump-pmrem_equirectangular/`, which this matches line for line once the
    // uniform *numbering* and the render/object struct order are normalised
    // (§8's first two entries).
    // The PMREM has not been generated here, so the three cubeUV uniforms are
    // still zero; they are uniforms, so the WGSL does not depend on their
    // values, which is the whole reason `PMREMNode` holds them as uniforms
    // rather than baking them the way `_getGGXShader` does.
    let environment = PmremEnvironment::new(&hdr_cube);
    let (level, _level_cell) = uniform_settable(three_rs::nodes::Type::F32, vec![0.5]);
    let mut background = MeshBasicNodeMaterial::new();
    background.name = "Background.material";
    background.vertex_node = Some(three_rs::materials::background_vertex_node());
    background.side = Side::Back;
    background.depth_test = false;
    background.depth_write = false;
    background.color_node = Some(three_rs::materials::background_node_color_node(
        environment.sample(normal_world_geometry(), level),
    ));
    show("pmrem_background", &background, SetupContext::default());

    // The read side on a lit material: `MeshPhysicalNodeMaterial` with
    // `envMap`, which is `m06`/`m07`. The example has no lights, so the only
    // lighting is `EnvironmentNode`'s two samples.
    let mut sphere = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 0.2, 0.6);
    sphere.pmrem_env = Some(environment.handle());
    show("pmrem_physical", &sphere, SetupContext::default());

    // `webgpu_pmrem_equirectangular`'s grid cell — three's `m07`/`m08` in
    // `dump-pmrem_equirectangular/`. Roughness and metalness are uniforms, so
    // all thirty cells compile to this one module; it is shown at the page's
    // `i = 0, j = 4` (roughness 0, metalness 1), the mirror sphere at the top
    // left, because that is the cell a wrong environment is most visible on.
    //
    // It is the same module `pmrem_physical` above prints, which is the point:
    // this rung's delta is the *loader*, not the node graph. The two entries
    // are kept apart so a change to either example's material shows up here.
    let mut equirect_sphere = MeshBasicNodeMaterial::physical(Color::from_hex(0xffffff), 0.0, 1.0);
    equirect_sphere.pmrem_env = Some(environment.handle());
    show(
        "pmrem_equirectangular_physical",
        &equirect_sphere,
        SetupContext::default(),
    );

    // `webgpu_pmrem_test`'s background: `scene.background = radianceMap`,
    // which is `Background.update()`'s node branch with
    // `NodeManager.getBackgroundNode()`'s `pmremTexture( background )` inside
    // it and `backgroundRotation` / `backgroundBlurriness` supplied by the
    // node context. Three's dump of it is `m05`/`m06` in `dump-pmrem_test/`.
    // Same atlas read as `pmrem_background` above, a different uv and level.
    let mut pmrem_background = MeshBasicNodeMaterial::new();
    pmrem_background.name = "Background.material";
    pmrem_background.vertex_node = Some(three_rs::materials::background_vertex_node());
    pmrem_background.side = Side::Back;
    pmrem_background.depth_test = false;
    pmrem_background.depth_write = false;
    pmrem_background.color_node = Some(three_rs::materials::background_pmrem_color_node(
        &environment.handle(),
    ));
    show(
        "pmrem_test_background",
        &pmrem_background,
        SetupContext::default(),
    );

    // And `webgpu_furnace_test`'s grid material: `MeshPhysicalMaterial` with
    // `envMap` and **no lights at all** — three's `m04`/`m05`. Roughness and
    // metalness are uniforms, so one cell of the 11x11 grid is every cell.
    let mut furnace = MeshBasicNodeMaterial::physical(Color::from_hex(0xffffff), 0.0, 0.0);
    furnace.ior = 1.5;
    furnace.pmrem_env = Some(environment.handle());
    show("furnace_physical", &furnace, SetupContext::default());

    // `webgpu_pmrem_scene`: the cube-UV read with **no PBR in front of it**.
    // `new MeshBasicNodeMaterial( { colorNode: pmremTexture( sceneRT.texture,
    // normalWorld, uniform( .5 ) ) } )` — three's `m07`/`m08` in the scout's
    // `dump-pmrem_scene/`, and the only place on the ladder where
    // `textureCubeUV` is the entire fragment shader rather than one term of a
    // lighting model. The uv is `normalWorld`, not the `normalWorldGeometry`
    // the two background sections above use.
    let (scene_level, _scene_level_cell) = uniform_settable(three_rs::nodes::Type::F32, vec![0.5]);
    let mut pmrem_colour = MeshBasicNodeMaterial::new();
    pmrem_colour.color_node = Some(environment.sample(normal_world(), scene_level));
    show(
        "pmrem_scene_colornode",
        &pmrem_colour,
        SetupContext::default(),
    );

    // And the lit material with a light in the graph: the example's
    // intensity-zero `DirectionalLight` is why `m08` carries a directional
    // block at all. The colour is the row-0 white metal.
    let mut lit = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 0.0, 1.0);
    lit.pmrem_env = Some(environment.handle());
    show(
        "pmrem_test_physical",
        &lit,
        SetupContext {
            lights: vec![LightDesc {
                index: 0,
                kind: LightKind::Directional,
                shadow_map: None,
            }],
            ..SetupContext::default()
        },
    );

    // rung webgpu_postprocessing_bloom_emissive. Three's dump of the page has
    // the three modules this section covers: `m01`/`m02` the equirectangular →
    // cube conversion, `m03`/`m04` the cube skybox under the page's MRT, and
    // `m09`/`m10` the helmet.
    let mrt_emissive = || three_rs::materials::MrtContext {
        node: three_rs::nodes::mrt(vec![
            ("output", output_property()),
            (
                "emissive",
                three_rs::nodes::tsl::vec4_join(vec![
                    three_rs::nodes::tsl::emissive_color(),
                    output_property().w(),
                ]),
            ),
        ]),
        attachments: vec!["output".to_string(), "emissive".to_string()],
        output_types: Vec::new(),
    };

    // `CubeRenderTarget.fromEquirectangularTexture`'s box material: an unnamed
    // `NodeMaterial` whose colour is the equirect map at level 0 along
    // `positionWorldDirection`. `m02` is the whole of it; the conversion runs
    // with `renderer.setMRT( null )`, so it has one attachment.
    let equirect_source = Texture::data_rgba16float(4, 2, &[0u16; 4 * 2 * 4]);
    let mut equirect_box = MeshBasicNodeMaterial::new();
    equirect_box.color_node = Some(three_rs::nodes::tsl::texture_level(
        &equirect_source,
        three_rs::nodes::tsl::equirect_uv(three_rs::nodes::tsl::position_world_direction()),
        float(0.0),
    ));
    equirect_box.side = Side::Back;
    equirect_box.blending = three_rs::materials::Blending::No;
    show(
        "bloom_emissive_equirect_to_cube",
        &equirect_box,
        SetupContext::default(),
    );

    // `m04`: the skybox, drawn into both attachments. `EmissiveColor` is
    // declared and never assigned, so the sky writes WGSL's zero-initialised
    // `vec3` to attachment 1 — which is why the environment does not bloom.
    let background_cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let mut emissive_background = MeshBasicNodeMaterial::new();
    emissive_background.name = "Background.material";
    emissive_background.color_node =
        Some(three_rs::materials::background_color_node(&background_cube));
    emissive_background.vertex_node = Some(three_rs::materials::background_vertex_node());
    emissive_background.side = Side::Back;
    emissive_background.depth_test = false;
    emissive_background.depth_write = false;
    show(
        "bloom_emissive_background",
        &emissive_background,
        SetupContext {
            mrt: Some(mrt_emissive()),
            ..SetupContext::default()
        },
    );

    // `m10`: `Material_MR`, the helmet — five maps, a PMREM environment, no
    // lights, and the MRT tail that writes `vec4( EmissiveColor, Output.w )`
    // to attachment 1.
    let map = || Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    let mut helmet = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 1.0);
    helmet.name = "Material_MR";
    helmet.map = Some(map());
    let metal_roughness = map();
    helmet.metalness_map = Some(metal_roughness.clone());
    helmet.roughness_map = Some(metal_roughness);
    helmet.normal_map = Some(map());
    helmet.emissive_map = Some(map());
    helmet.ao_map = Some(map());
    helmet.emissive = Color::new(1.0, 1.0, 1.0);
    helmet.pmrem_env = Some(environment.handle());
    show(
        "bloom_emissive_helmet",
        &helmet,
        SetupContext {
            mrt: Some(mrt_emissive()),
            ..SetupContext::default()
        },
    );
    // rung `webgpu_loader_gltf`: the same helmet, but with no MRT and with the
    // environment reaching it through `scene.environment` rather than the
    // material's own `envMap` — against `dump-gltf/m12`. The two paths must
    // generate the same code, which is the point of the section: the only
    // difference from `bloom_emissive_helmet` above is where the handle came
    // from, and the fragment shader may not be able to tell.
    let mut gltf_helmet = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 1.0);
    gltf_helmet.name = "Material_MR";
    gltf_helmet.map = Some(map());
    let metal_roughness = map();
    gltf_helmet.metalness_map = Some(metal_roughness.clone());
    gltf_helmet.roughness_map = Some(metal_roughness);
    gltf_helmet.normal_map = Some(map());
    gltf_helmet.emissive_map = Some(map());
    gltf_helmet.ao_map = Some(map());
    gltf_helmet.emissive = Color::new(1.0, 1.0, 1.0);
    show(
        "loader_gltf_helmet",
        &gltf_helmet,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            ..SetupContext::default()
        },
    );

    // rung `webgpu_loader_gltf_anisotropy`: AnisotropyBarnLamp's three
    // materials, against `dump-aniso/m08` (filament), `m10` (metal) and `m12`
    // (glass). The metal is the interesting one — a `TANGENT` attribute, an
    // anisotropy map, a clearcoat with its own normal map, and a PMREM
    // environment whose radiance rides the bent normal.
    let mut lamp_metal = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 1.0, 1.0);
    lamp_metal.name = "lamp metal";
    lamp_metal.map = Some(map());
    let metal_roughness = map();
    lamp_metal.metalness_map = Some(metal_roughness.clone());
    lamp_metal.roughness_map = Some(metal_roughness.clone());
    lamp_metal.ao_map = Some(metal_roughness);
    let normal = map();
    lamp_metal.normal_map = Some(normal.clone());
    lamp_metal.clearcoat_normal_map = Some(normal);
    lamp_metal.anisotropy = 0.75;
    lamp_metal.anisotropy_map = Some(map());
    lamp_metal.clearcoat = 0.25;
    lamp_metal.clearcoat_roughness = 0.15;
    show(
        "loader_gltf_anisotropy_metal",
        &lamp_metal,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            has_tangent_attribute: true,
            geometry_attributes: Vec::new(),
            ..SetupContext::default()
        },
    );

    // The glass: no maps at all, but `KHR_materials_transmission` /
    // `_volume`, so the whole of `getIBLVolumeRefraction` inlines into `main`
    // over the renderer's mipped copy of the opaque frame.
    let mut lamp_glass = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 0.0, 0.1);
    lamp_glass.name = "lamp glass";
    lamp_glass.ior = 1.5;
    lamp_glass.transmission = 1.0;
    lamp_glass.thickness = 0.02;
    lamp_glass.attenuation_distance = 1.0;
    lamp_glass.attenuation_color = Color::new(0.9, 0.9, 0.9);
    lamp_glass.emissive = Color::new(1.0, 1.0, 1.0);
    show(
        "loader_gltf_anisotropy_glass",
        &lamp_glass,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            viewport_opaque_mip: Some(three_rs::materials::transmission::OpaqueFrame {
                // `viewportOpaqueMipTexture()` — the renderer owns the real
                // one; only its identity reaches the shader.
                texture: Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float),
            }),
            ..SetupContext::default()
        },
    );

    let mut lamp_filament = MeshBasicNodeMaterial::standard(Color::new(0.09, 0.09, 0.09), 0.7, 0.0);
    lamp_filament.name = "lamp filament";
    lamp_filament.emissive = Color::new(1.0, 0.5, 0.25);
    lamp_filament.emissive_intensity = 25.0;
    show(
        "loader_gltf_anisotropy_filament",
        &lamp_filament,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            ..SetupContext::default()
        },
    );

    // `dump-gltf/m04`: the cube skybox with no MRT — `scene.background` at
    // `backgroundBlurriness` 0, so the sharp cube and not a PMREM read.
    let mut gltf_background = MeshBasicNodeMaterial::new();
    gltf_background.name = "Background.material";
    gltf_background.color_node = Some(three_rs::materials::background_color_node(&background_cube));
    gltf_background.vertex_node = Some(three_rs::materials::background_vertex_node());
    gltf_background.side = Side::Back;
    gltf_background.depth_test = false;
    gltf_background.depth_write = false;
    show(
        "loader_gltf_background",
        &gltf_background,
        SetupContext::default(),
    );

    // rung `webgpu_mrt`: the same two materials again, this time under the
    // four-attachment MRT the page sets on the pass — against
    // `dump-mrt/m04` (the skybox) and `dump-mrt/m10` (the helmet).
    //
    // The tail is the whole point of the section: `normal` is deferred, so the
    // skybox's `normalView` is `normalViewGeometry * - 1` (`BackSide`) while
    // the helmet's is its normal map's, and the two `vec3` members are written
    // as `vec4( v, 1.0 )` rather than carrying `Output.w`.
    let mrt_four = || three_rs::materials::MrtContext {
        node: {
            let mut node = three_rs::nodes::mrt(vec![("output", output_property())]);
            node.set_deferred("normal", || {
                three_rs::nodes::tsl::pack_normal_to_rgb(three_rs::nodes::tsl::normal_view())
            });
            node.set("diffuse", three_rs::nodes::tsl::diffuse_color());
            node.set("emissive", three_rs::nodes::tsl::emissive_color());
            node
        },
        attachments: vec![
            "output".to_string(),
            "normal".to_string(),
            "diffuse".to_string(),
            "emissive".to_string(),
        ],
        output_types: Vec::new(),
    };
    show(
        "mrt_background",
        &gltf_background,
        SetupContext {
            mrt: Some(mrt_four()),
            ..SetupContext::default()
        },
    );
    show(
        "mrt_helmet",
        &gltf_helmet,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            mrt: Some(mrt_four()),
            ..SetupContext::default()
        },
    );

    // rung `webgpu_loader_gltf_sheen`: `SheenChair_fabric` — against
    // `dump-gltf_sheen/m10`. Three things meet here and nowhere else on the
    // ladder: `Sheen` / `SheenRoughness` and the sheen half of
    // `PhysicalLightingModel`, an `aoMap` on `uv1`, and a `KHR_texture_transform`
    // uv matrix that is not the identity.
    //
    // The chair's other three materials are ordinary `MeshStandardMaterial`s —
    // `GLTFMaterialsSheenExtension.getMaterialType()` promotes only the two
    // fabrics — and `loader_gltf_helmet` above already covers that shape.
    let sheen_map = || {
        let map = Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
        map.set_offset(-3.0, 3.0);
        map.set_repeat(7.0, 7.0);
        map
    };
    let mut fabric = MeshBasicNodeMaterial::physical(Color::new(0.883, 0.035, 0.0), 0.8, 0.0);
    fabric.name = "fabric Mystere Mango Velvet";
    fabric.map = Some(sheen_map());
    // `occlusionTexture.texCoord = 1`: the one `uv1` read on the ladder.
    let ao = map();
    ao.set_channel(1);
    fabric.ao_map = Some(ao);
    let normal = map();
    normal.set_offset(-0.5, 0.5);
    normal.set_repeat(2.0, 2.0);
    fabric.normal_map = Some(normal);
    fabric.normal_scale = three_rs::math::Vector2::new(0.6, -0.6);
    fabric.sheen = 1.0;
    fabric.sheen_color = Color::new(1.0, 0.329, 0.1);
    fabric.sheen_roughness = 0.8;
    show(
        "loader_gltf_sheen_fabric",
        &fabric,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            ..SetupContext::default()
        },
    );

    // rung `webgpu_instance_uniform`: twelve teapots, one material, one
    // per-object `vec3` uniform — against `dump-instance_uniform/m0{1,2}`.
    // The grid's `LineBasicNodeMaterial` is `materials_grid` above (the same
    // `GridHelper( 1000, 40, 0x303030, 0x303030 )`), and three's `m03`/`m04`
    // for this page are byte-identical to that example's `m13`/`m14`.
    let castle = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let instance_uniform = uniform_object(three_rs::nodes::Type::Vec3, |_| vec![0.0, 0.0, 0.0]);
    let castle_node = cube_texture(
        &castle,
        material_env_rotation().mul(vec4_join(vec![reflect_vector(), float(1.0)])),
    );
    let mut instanced = MeshBasicNodeMaterial::new();
    instanced.color_node = Some(instance_uniform.clone().add(castle_node.clone()));
    instanced.emissive_node = Some(instance_uniform.mul(castle_node));
    show(
        "instance_uniform_teapot",
        &instanced,
        SetupContext::default(),
    );

    // rung `webgpu_tsl_interoperability`: the same CRT shader as two
    // `wgslFn()` blocks and as TSL — against `dump-interoperability/m0{1..4}`.
    let (wgsl_crt, tsl_crt) = webgpu_tsl_interoperability::materials();
    show("interoperability_wgsl", &wgsl_crt, SetupContext::default());
    show("interoperability_tsl", &tsl_crt, SetupContext::default());
    // rung webgpu_postprocessing_ca.
    dump_room_environment();
    dump_scene_fog();
    dump_shadowmap_opacity();
    dump_tsl_halftone();
    dump_tsl_earth();
    dump_sky();
    dump_water();
    dump_water2();
    dump_materials_alphahash();
    dump_diffuse_roughness();
    dump_cubemap_mix();
    dump_chromatic_aberration();

    // #144's display nodes, each as the three.js page that dumps it builds it:
    // the quads `tests/nodes_display_wgsl.rs` checks against
    // `tests/fixtures/nodes_display/`, whose names say which dump each is.
    for quad in display_materials::display_quads() {
        println!("########## {} — three's is {}", quad.label, quad.fixture);
        show(quad.label, &quad.material, SetupContext::default());
    }

    // rung `webgpu_custom_fog_background`: the composite quad, against
    // `dump-custom_fog_background/m08_fragment_fragment_RenderPipeline.wgsl`.
    // The scene program is `webgpu_loader_gltf`'s `Material_MR`, already
    // covered by that rung's section.
    //
    // Built from a real `PassNode` so that the pass-as-a-value `to_var` pair
    // and the memoised depth node are the port's own. `set_multisample( true )`
    // is what `renderTarget.samples = renderer.samples` does under
    // `antialias: true`; without it the binding would be `texture_depth_2d`
    // and `multisampled: false`.
    let fog_pass = three_rs::PassNode::new();
    fog_pass.depth_texture().set_multisample(true);
    let fog_factor = range_fog_factor_with_view_z(
        float(2.7),
        float(4.0),
        fog_pass.view_z_node(three_rs::renderer::DEPTH_ATTACHMENT),
    );
    let scene_pass_tm = three_rs::materials::tone_mapping_node(
        three_rs::ToneMapping::AcesFilmic,
        float(1.0),
        fog_pass.node(),
    );
    let mut custom_fog_quad = MeshBasicNodeMaterial::new();
    custom_fog_quad.name = "RenderPipeline";
    custom_fog_quad.fragment_node = Some(three_rs::materials::render_output(
        fog_factor.mix(scene_pass_tm, Color::from_hex(0x4080cc)),
        three_rs::ToneMapping::None,
    ));
    custom_fog_quad.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("custom_fog_quad", &custom_fog_quad, SetupContext::default());

    // `webgpu_tsl_raging_sea`: the MaterialX `mx_noise_float` waves (#142),
    // against three.js' `m00_vertex` / `m01_fragment` for the page.
    show(
        "tsl_raging_sea",
        &webgpu_tsl_raging_sea::raging_sea_material(),
        SetupContext {
            lights: vec![LightDesc {
                index: 0,
                kind: LightKind::Directional,
                shadow_map: None,
            }],
            ..SetupContext::default()
        },
    );

    dump_deferred();
    dump_instance_path();
    dump_modifier_curve();
    dump_refraction();
    dump_backdrop();
}

/// Rung `webgpu_refraction`: the refractor's `MeshBasicNodeMaterial` with a
/// `backdropNode` of `viewportSharedTexture( viewportSafeUV( … ) )`, under
/// the page's four point lights, against `dump-refraction/m06`.
fn dump_refraction() {
    let floor_normal = Texture::new(2, 2, Some(vec![0; 16]));
    let material = webgpu_refraction::refractor_material(&floor_normal);
    show(
        "refraction_refractor",
        &material,
        SetupContext {
            lights: (0..4)
                .map(|index| LightDesc {
                    index,
                    kind: LightKind::Point,
                    shadow_map: None,
                })
                .collect(),
            ..SetupContext::default()
        },
    );
}

/// Rung `webgpu_backdrop`: the eight portal spheres'
/// `MeshStandardNodeMaterial`s, each with a `backdropNode` over
/// `viewportSharedTexture()`, under the page's one spot light, against
/// `dump-backdrop/m06`…`m17`.
fn dump_backdrop() {
    let spot = || SetupContext {
        lights: vec![LightDesc {
            index: 0,
            kind: LightKind::Spot,
            shadow_map: None,
        }],
        ..SetupContext::default()
    };
    for (index, (backdrop, alpha)) in webgpu_backdrop::backdrops().into_iter().enumerate() {
        let material = webgpu_backdrop::backdrop_material(backdrop, alpha);
        show(&format!("backdrop_sphere_{index}"), &material, spot());
    }
}

/// Rung `webgpu_modifier_curve`: the text's `Flow`-bent
/// `MeshStandardNodeMaterial` under the page's directional and ambient
/// lights, against `dump-modifier_curve/m0{2,3}`.
fn dump_modifier_curve() {
    let flow = three_rs::addons::curve_modifier_gpu::Flow::new(
        std::rc::Rc::new(three_rs::core::BufferGeometry::new()),
        &MeshBasicNodeMaterial::standard(Color::from_hex(0x99ffff), 1.0, 0.0),
        1,
    );
    let object = flow.object3d.borrow();
    let material = object.payload.mesh().unwrap().material.clone().unwrap();
    show(
        "modifier_curve_text",
        &material,
        SetupContext {
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Directional,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
            ],
            ..SetupContext::default()
        },
    );
}

/// Rung `webgpu_instance_path`: the thousand instanced ico-spheres'
/// `MeshStandardNodeMaterial`, against `dump-instance_path/m1{5,6}`.
fn dump_instance_path() {
    let material = webgpu_instance_path::material(&webgpu_instance_path::heart_path());
    let cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let environment = PmremEnvironment::new(&cube);
    show(
        "instance_path_spheres",
        &material,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            ..SetupContext::default()
        },
    );
}

/// rung `webgpu_deferred`: the G-buffer material and the resolve quad, against
/// `dump-deferred/m11`+`m12` and `m13`+`m14`.
///
/// The two are the same `MeshStandardNodeMaterial` flow read twice — once
/// writing the G-buffer and once reading it — so the interesting lines are at
/// the two ends:
///
/// * the G-buffer fragment has an empty light list (`lighting.enabled =
///   false`), so `Output` is only the emissive, and three attachments whose
///   `position` / `normal` members are `vec4( positionView, Metalness )` /
///   `vec4( normalView, Roughness )`;
/// * the resolve fragment opens with `output.depth = …` from `depthNode`,
///   discards on a cleared depth, and then runs the whole standard lighting
///   flow with `nodeVar3.xyz` / `nodeVar4.xyz` inlined wherever `positionView`
///   and `normalView` would have been — `overrideNodes()` hands the
///   replacement back with no `toVar()`, so there is no var of its own.
///   `Roughness` is `min( ( max( …, 0.045 ) + 0.0 ), 1.0 )`: the quad
///   geometry has no normal attribute, so `getGeometryRoughness()` is
///   `float( 0 )`.
fn dump_deferred() {
    let eight_points: Vec<LightDesc> = (0..8)
        .map(|index| LightDesc {
            index,
            kind: LightKind::Point,
            shadow_map: None,
        })
        .collect();

    // `opaquePass.setMRT( mrt( { output: diffuseColor, position: vec4(
    // positionView, metalness ), normal: vec4( normalView, roughness ) } ) )`.
    let g_buffer = || three_rs::materials::MrtContext {
        node: {
            let mut node = three_rs::nodes::mrt(vec![("output", diffuse_color())]);
            node.set_deferred("position", || vec4_join(vec![position_view(), metalness()]));
            node.set_deferred("normal", || vec4_join(vec![normal_view(), roughness()]));
            node
        },
        attachments: vec![
            "output".to_string(),
            "position".to_string(),
            "normal".to_string(),
        ],
        output_types: Vec::new(),
    };

    // `new THREE.MeshStandardMaterial( { color: 0x333333, roughness: 0.2,
    // metalness: 0.8 } )` on the teapot, drawn by the unlit opaque pass.
    let teapot = MeshBasicNodeMaterial::standard(Color::from_hex(0x333333), 0.2, 0.8);
    show(
        "deferred_gbuffer",
        &teapot,
        SetupContext {
            mrt: Some(g_buffer()),
            // `opaquePass.lighting = false`: the G-buffer pass builds its
            // materials with no lights and no environment, so the teapot's
            // standard material emits no lighting chain at all.
            lighting_disabled: true,
            ..SetupContext::default()
        },
    );

    // The resolve quad. The G-buffer taps are plain textures here rather than
    // a live `PassNode`'s attachments — the node the builder sees is the same
    // `texture( … , uv() )` either way.
    let attachment = || Texture::new(1, 1, Some(vec![0; 4]));
    let output_attachment = texture_uv(&attachment(), uv());
    let position_attachment = texture_uv(&attachment(), uv());
    let normal_attachment = texture_uv(&attachment(), uv());
    let depth = DepthTexture::new();
    let depth_node = pass_depth_texture(&depth);

    let mut resolve = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 0.0);
    resolve.color_node = Some(block(
        vec![if_then(
            depth_node.greater_than_equal(float(1.0)),
            vec![discard()],
        )],
        output_attachment,
    ));
    resolve.metalness_node = Some(position_attachment.w());
    resolve.roughness_node = Some(normal_attachment.w());
    resolve.vertex_node = Some(vec4_join(vec![
        position_geometry().xy(),
        float(0.0),
        float(1.0),
    ]));
    resolve.depth_node = Some(depth_node);
    let mut overrides = OverrideNodes::default();
    overrides.position_view = Some(position_attachment.xyz());
    overrides.position_view_direction = Some(position_attachment.xyz().negate().normalize());
    overrides.normal_view = Some(normal_attachment.xyz());
    resolve.context_overrides = Some(overrides);

    let hdr_cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let environment = PmremEnvironment::new(&hdr_cube);

    show(
        "deferred_resolve",
        &resolve,
        SetupContext {
            environment: Some(Environment::Pmrem(environment.handle())),
            lights: eight_points,
            // The quad geometry has position and uv and no normal, which is
            // what makes `getGeometryRoughness()` `float( 0 )`.
            geometry_missing_normal: true,
            ..SetupContext::default()
        },
    );
}

/// `webgpu_postprocessing_ca`'s two quad programs: the `RTT` pass that
/// `convertToTexture( renderOutput( scenePass ) )` inserts, and the
/// `RenderPipeline` quad that samples it through `chromaticAberration()`.
/// Diffed against `dump-postprocessing_ca/m17_fragment_fragment_RTT.wgsl` and
/// `m19_fragment_fragment_RenderPipeline.wgsl`.
///
/// Both are built from the real nodes the example uses, not stand-ins, so the
/// `RTTNode` here is the same `TextureNode`-over-a-`RenderTarget` the page
/// draws into.
fn dump_chromatic_aberration() {
    // `convertToTexture( renderOutput( scenePass ) )`. The page sets no
    // `toneMapping`, so the output transform is `NoToneMapping` over the
    // renderer's output colour space.
    let scene_pass = three_rs::PassNode::new();
    let ca_input = three_rs::nodes::display::convert_to_texture(
        three_rs::materials::render_output(scene_pass.node(), three_rs::ToneMapping::None),
    );
    let mut rtt = ca_input.quad_material().clone();
    rtt.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("ca_rtt_quad", &rtt, SetupContext::default());

    // `chromaticAberration( outputPass, 1.5, vec2( 0.5 ), 1.2 )` straight onto
    // the pipeline's output node: `renderPipeline.outputColorTransform = false`,
    // so there is no second `renderOutput` around it.
    let mut ca = MeshBasicNodeMaterial::new();
    ca.name = "RenderPipeline";
    ca.fragment_node = Some(three_rs::nodes::display::chromatic_aberration(
        &ca_input.texture(),
        uniform_value(three_rs::nodes::Type::F32, vec![1.5]),
        uniform_value(three_rs::nodes::Type::Vec2, vec![0.5, 0.5]),
        uniform_value(three_rs::nodes::Type::F32, vec![1.2]),
    ));
    ca.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show("ca_render_pipeline_quad", &ca, SetupContext::default());
}

/// `webgpu_postprocessing_ca`'s three `RoomEnvironment` programs, as three's
/// `dump-postprocessing_ca/` numbers them: `m02`/`m03` the `BackSide` room box,
/// `m04`/`m05` the six-instance `InstancedMesh`, `m06`/`m07` the emissive-only
/// Lambert panels. All three are lit by the room's single `PointLight` and none
/// of them has a `uv` attribute — `geometry.deleteAttribute( 'uv' )`.
fn dump_room_environment() {
    let point = SetupContext {
        lights: vec![LightDesc {
            index: 0,
            kind: LightKind::Point,
            shadow_map: None,
        }],
        ..SetupContext::default()
    };

    // `new MeshStandardMaterial( { side: BackSide } )`.
    let mut room = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1.0, 0.0);
    room.side = Side::Back;
    show("room_box", &room, point.clone());

    // `new InstancedMesh( geometry, new MeshStandardMaterial(), 6 )`.
    let boxes = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1.0, 0.0);
    show(
        "room_boxes",
        &boxes,
        SetupContext {
            instance_count: Some(6),
            instanced: true,
            ..point.clone()
        },
    );

    // `createAreaLightMaterial( 50 )`.
    let panel = MeshBasicNodeMaterial {
        emissive: Color::from_hex(0xffffff),
        emissive_intensity: 50.0,
        ..MeshBasicNodeMaterial::lambert(Color::from_hex(0x000000))
    };
    show("room_panel", &panel, point);

    // rung `webgpu_clearcoat`: three's `dump-clearcoat` m10 (car paint, which
    // has a normal map and no clearcoat normal map), m12 (fibers: a colour
    // map too) and m14 (golf and the red sphere share it: both maps). One
    // point light, so `direct()`'s clearcoat lobe is in all three.
    let hdr_cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let environment = PmremEnvironment::new(&hdr_cube);
    let clearcoat_ctx = || SetupContext {
        environment: Some(Environment::Pmrem(environment.handle())),
        lights: vec![LightDesc {
            index: 0,
            kind: LightKind::Point,
            shadow_map: None,
        }],
        ..SetupContext::default()
    };
    let map = || Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    let car_paint = MeshBasicNodeMaterial {
        clearcoat: 1.0,
        clearcoat_roughness: 0.1,
        normal_map: Some(map()),
        ..MeshBasicNodeMaterial::physical(Color::from_hex(0x0000ff), 0.5, 0.9)
    };
    show("clearcoat_car_paint", &car_paint, clearcoat_ctx());
    let fibers = MeshBasicNodeMaterial {
        clearcoat: 1.0,
        clearcoat_roughness: 0.1,
        map: Some(map()),
        normal_map: Some(map()),
        ..MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 0.5, 0.0)
    };
    show("clearcoat_fibers", &fibers, clearcoat_ctx());
    let golf = MeshBasicNodeMaterial {
        clearcoat: 1.0,
        normal_map: Some(map()),
        clearcoat_normal_map: Some(map()),
        ..MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 0.1, 0.0)
    };
    show("clearcoat_golf", &golf, clearcoat_ctx());

    // rung `webgpu_occlusion`: the plane (`m01`, `DoubleSide`, its `colorNode`
    // the `OcclusionNode`'s per-object `vec3` uniform) and the sphere (`m02`),
    // under one ambient and one directional light.
    let occlusion_ctx = || SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Directional,
                shadow_map: None,
            },
        ],
        ..SetupContext::default()
    };
    // rung `webgpu_materials_toon`: three's `dump-materials_toon` m04/m05 (a
    // `MeshToonNodeMaterial` with a `RedFormat` gradient map, under the
    // page's ambient and point light) and m02/m03 (`toonOutlinePass`'s
    // `Toon_Outline` material).
    let toon_ctx = SetupContext {
        lights: vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Point,
                shadow_map: None,
            },
        ],
        ..SetupContext::default()
    };
    let mut occlusion_plane = MeshBasicNodeMaterial::phong(Color::from_hex(0x00ff00));
    occlusion_plane.side = Side::Double;
    occlusion_plane.color_node = Some(uniform_frame(three_rs::nodes::Type::Vec3, |_| {
        vec![0.0, 0.0, 1.0]
    }));
    show("occlusion_plane", &occlusion_plane, occlusion_ctx());
    show(
        "occlusion_sphere",
        &MeshBasicNodeMaterial::phong(Color::from_hex(0xffff00)),
        occlusion_ctx(),
    );
    let ramp = Texture::data_r8(3, 1, &[0, 85, 170]);
    let toon = MeshBasicNodeMaterial::toon(Color::new(0.5, 0.25, 0.25), Some(ramp));
    show("toon", &toon, toon_ctx);
    let outline = three_rs::nodes::display::toon_outline_pass();
    show(
        "toon_outline",
        outline.outline_material(),
        SetupContext::default(),
    );
    // rung `webgpu_sprites`: one `SpriteNodeMaterial` on a `Sprite` (so
    // `object.center` is read), rotated by `userData( 'rotation', 'float' )`,
    // under `fog( color( 0x0000ff ), rangeFogFactor( 1500, 2100 ) )`. Against
    // three's `m01` / `m02`.
    let sprite_map = Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    let sprite_texture = texture(&sprite_map);
    let mut sprite_material = MeshBasicNodeMaterial::sprite();
    sprite_material.color_node = Some(sprite_texture.mul(uv()).mul(2.0).saturate());
    sprite_material.opacity_node = Some(sprite_texture.w());
    sprite_material.rotation_node = Some(user_data("rotation", three_rs::nodes::Type::F32));
    show_fog(
        "sprites",
        &sprite_material,
        SetupContext {
            sprite: true,
            ..SetupContext::default()
        },
        Some(&fog(color(0x0000ff), range_fog_factor(1500.0, 2100.0))),
    );
    // rung `webgpu_instance_sprites`: `SpriteNodeMaterial( { map, alphaMap:
    // map, alphaTest: 0.1 } )` on one `Sprite` of count 10000, placed by an
    // instanced attribute and rotated by `time.add( instanceIndex ).sin()`,
    // under `scene.fog = new FogExp2( … )`. Against three's `m01` / `m02`.
    let snowflake = Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    let mut instance_sprite = MeshBasicNodeMaterial::sprite();
    instance_sprite.map = Some(snowflake.clone());
    instance_sprite.alpha_map = Some(snowflake);
    instance_sprite.alpha_test = 0.1;
    instance_sprite.position_node = Some(instanced_data_attribute(
        &std::rc::Rc::new(vec![0.0; 30]),
        3,
        0,
        three_rs::nodes::Type::Vec3,
    ));
    instance_sprite.rotation_node = Some(time().add(instance_index()).sin());
    instance_sprite.scale_node = Some(uniform_value(three_rs::nodes::Type::F32, vec![15.0]));
    show_fog(
        "instance_sprites",
        &instance_sprite,
        SetupContext {
            sprite: true,
            ..SetupContext::default()
        },
        Some(
            &three_rs::SceneFog::from(three_rs::FogExp2::new(Color::from_hex(0x000000), 0.001))
                .node(),
        ),
    );
    // `webgpu_textures_2d-array_compressed`: `new NodeMaterial()` with
    // `colorNode = texture( texturearray, uv().flipY() ).depth( depth )`.
    // The texture is a stand-in with the page's layer count; only its being
    // an array texture reaches the WGSL.
    let array = Texture::compressed_array(
        vec![three_rs::textures::Mipmap {
            data: vec![0; 4 * 4 * 4 * 5],
            width: 4,
            height: 4,
        }],
        4,
        4,
        5,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let mut array_material = MeshBasicNodeMaterial::new();
    array_material.color_node = Some(texture_array(
        &array,
        uv().flip_y(),
        uniform_value(three_rs::nodes::Type::F32, vec![1.0]),
    ));
    show(
        "textures_2d_array_compressed",
        &array_material,
        SetupContext::default(),
    );

    // `webgpu_lights_custom`: the page's `CustomLightingModel` on a
    // `PointsNodeMaterial` whose `lightsNode` is `lights( [ light1, light2,
    // light3 ] ).context( { lightingModel } )` — three's `m05`.
    #[derive(Debug)]
    struct CustomLightingModel;
    impl three_rs::materials::lighting_model::LightingModel for CustomLightingModel {
        fn direct(
            &self,
            data: &three_rs::materials::lighting_model::DirectLightData,
            builder: &mut three_rs::materials::lighting_model::LightingBuilder,
        ) {
            builder.push(
                data.reflected_light
                    .direct_diffuse
                    .add_assign(data.light_color.clone()),
            );
        }
    }
    let mut custom_points = MeshBasicNodeMaterial::points();
    custom_points.lights_node = Some(vec![0, 1, 2]);
    custom_points.lighting_model = Some(std::rc::Rc::new(CustomLightingModel));
    show(
        "lights_custom_points",
        &custom_points,
        SetupContext {
            lights: (0..3)
                .map(|index| LightDesc {
                    index,
                    kind: LightKind::Point,
                    shadow_map: None,
                })
                .collect(),
            ..SetupContext::default()
        },
    );
    // Its light spheres: a bare `NodeMaterial` with `colorNode = color( hex )`
    // and the empty `lights()` — three's `m01`.
    let mut custom_sphere = MeshBasicNodeMaterial::new();
    custom_sphere.color_node = Some(Color::from_hex(0xffaa00).into());
    custom_sphere.lights_node = Some(Vec::new());
    show(
        "lights_custom_sphere",
        &custom_sphere,
        SetupContext::default(),
    );

    dump_camera_array();
}

/// Rung `webgpu_camera_array`: the cylinder's `MeshPhongNodeMaterial` drawn
/// through a 36-camera `ArrayCamera`, lit by the ambient light and the
/// shadow-casting directional one, against `dump-camera_array/m0{2,3}`. The
/// camera matrices are `array< mat4x4<f32>, 36 >` render-group buffers indexed
/// by the flat `v_cameraIndex`, and the object group moves to `@group( 2 )`.
fn dump_camera_array() {
    let map = DepthTexture::new();
    let material = MeshBasicNodeMaterial::phong(Color::from_hex(0xff0000));
    show(
        "camera_array_phong",
        &material,
        SetupContext {
            array_cameras: 36,
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Directional,
                    shadow_map: Some(ShadowMap::Planar(map)),
                },
            ],
            ..SetupContext::default()
        },
    );
}

/// Issue #140: the classic `scene.fog`. One `MeshStandardNodeMaterial` lit by
/// one `DirectionalLight`, under `new Fog( 0x4080cc, 2, 6 )` and under
/// `new FogExp2( 0x4080cc, 0.25 )`, against
/// `node tools/dump-webgpu.mjs fog_standard_{linear,exp2} --html
/// tools/dump-pages/fog_standard_{linear,exp2}.html` (`m00` vertex, `m01`
/// fragment). The fog parameters are render-group uniforms, after the light's.
fn dump_scene_fog() {
    let lit = SetupContext {
        lights: vec![LightDesc {
            index: 0,
            kind: LightKind::Directional,
            shadow_map: None,
        }],
        ..SetupContext::default()
    };
    let material = MeshBasicNodeMaterial::standard(Color::from_hex(0xff8040), 0.5, 0.2);

    let linear = three_rs::SceneFog::from(three_rs::Fog::new(Color::from_hex(0x4080cc), 2.0, 6.0));
    show_fog(
        "fog_standard_linear",
        &material,
        lit.clone(),
        Some(&linear.node()),
    );

    let exp2 = three_rs::SceneFog::from(three_rs::FogExp2::new(Color::from_hex(0x4080cc), 0.25));
    show_fog("fog_standard_exp2", &material, lit, Some(&exp2.node()));

    // rung `webgpu_fog_height`: three's `dump-fog_height` m02 / m03. One
    // instanced `MeshPhongMaterial` under a directional and an ambient light,
    // with `scene.fogNode = fog( color( 0xffdfc1 ), exponentialHeightFogFactor(
    // uniform( 0.04 ), uniform( 2 ) ) )` — object-group uniforms after the
    // material's own, where `scene.fog`'s are render-group ones.
    let height_fog = fog(
        Color::from_hex(0xffdfc1),
        exponential_height_fog_factor(
            uniform_value(three_rs::nodes::Type::F32, vec![0.04]),
            uniform_value(three_rs::nodes::Type::F32, vec![2.0]),
        ),
    );
    show_fog(
        "fog_height",
        &MeshBasicNodeMaterial::phong(Color::from_hex(0xcd959a)),
        SetupContext {
            instance_count: Some(100),
            instanced: true,
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Directional,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
            ],
            ..SetupContext::default()
        },
        Some(&height_fog),
    );
}

/// Rung `webgpu_shadowmap_opacity`, against
/// `target/dumps/webgpu_shadowmap_opacity/m*.wgsl`: the shadow pass's override
/// material for a caster with a `castShadowNode` (m01, m02 with the red
/// colour), the backdrop receiving a PCF shadow with `shadowMap.transmitted`
/// (m05), and the output pass with AgX tone mapping (m09).
fn dump_shadowmap_opacity() {
    let mut dragon = MeshBasicNodeMaterial::physical(Color::from_hex(0xffffff), 0.0, 0.0);
    dragon.cast_shadow_node = Some(mix(
        vec3(1.0, 1.0, 1.0),
        three_rs::nodes::NodeRef::from(Color::new(0.921, 0.64, 0.064)),
        float(1.0),
    ));
    show(
        "shadowmap_opacity_cast_shadow",
        &three_rs::materials::shadow_material_for(&dragon, Default::default()),
        SetupContext::default(),
    );

    let cloth = Texture::new(2, 2, Some(vec![0; 16]));
    let mut backdrop = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 0.4935, 0.0);
    backdrop.map = Some(cloth);
    let colour = Texture::render_target(2048, 2048, wgpu::TextureFormat::Rgba8Unorm);
    show(
        "shadowmap_opacity_backdrop",
        &backdrop,
        SetupContext {
            lights: vec![
                LightDesc {
                    index: 0,
                    kind: LightKind::Ambient,
                    shadow_map: None,
                },
                LightDesc {
                    index: 1,
                    kind: LightKind::Directional,
                    shadow_map: Some(ShadowMap::Transmitted {
                        map: Box::new(ShadowMap::Planar(DepthTexture::new())),
                        color: colour,
                    }),
                },
            ],
            ..SetupContext::default()
        },
    );

    let framebuffer = Texture::render_target(800, 500, wgpu::TextureFormat::Rgba16Float);
    let mut out = MeshBasicNodeMaterial::new();
    out.fragment_node = Some(three_rs::materials::output_fragment_node(
        &framebuffer,
        three_rs::ToneMapping::AgX,
    ));
    show(
        "shadowmap_opacity_output_agx",
        &out,
        SetupContext::default(),
    );

    // rung `webgpu_mirror`: three's `dump-mirror` m06 (the back wall: blue
    // plus the vertical reflector, its uv nudged by a repeated normal map)
    // and m08 (the floor: white mixed toward the ground reflector by the
    // decal's alpha), both Phong under the page's four point lights.
    let mirror_ctx = || SetupContext {
        lights: (0..4)
            .map(|index| LightDesc {
                index,
                kind: LightKind::Point,
                shadow_map: None,
            })
            .collect(),
        ..SetupContext::default()
    };
    let map = || Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    {
        use three_rs::nodes::reflector_node::{reflector, ReflectorParameters};

        let floor_normal = map();
        let mut vertical = reflector(ReflectorParameters::default());
        vertical.uv_node = vertical.uv_node.add(
            texture_uv(&floor_normal, uv().mul(5.0))
                .xy()
                .mul(2.0)
                .sub(1.0)
                .mul(0.1),
        );
        let mut back = MeshBasicNodeMaterial::phong(Color::from_hex(0xffffff));
        back.color_node = Some(
            three_rs::nodes::NodeRef::from(Color::from_hex(0x0000ff))
                .mul(0.1)
                .add(&vertical),
        );
        show("mirror_vertical", &back, mirror_ctx());

        let (decal_diffuse, decal_normal) = (map(), map());
        let mut ground = reflector(ReflectorParameters::default());
        ground.uv_node = ground
            .uv_node
            .add(texture(&decal_normal).xy().mul(2.0).sub(1.0).mul(-0.08));
        let mut bottom = MeshBasicNodeMaterial::phong(Color::from_hex(0xffffff));
        bottom.color_node = Some(
            texture(&decal_diffuse)
                .a()
                .mix(Color::from_hex(0xffffff), &ground),
        );
        show("mirror_ground", &bottom, mirror_ctx());
    }
    // rung `webgpu_multiple_rendertargets`: the knot's bare `NodeMaterial`
    // (`colorNode = texture( diffuse, uv() * vec2( 10, 4 ) )`) under the
    // renderer's two-attachment MRT `{ output, normal: normalWorld }` —
    // against `m02` — and the `RenderPipeline` composite of the two
    // `NearestFilter` attachments, split at `screenUV.x = 0.5` — against
    // `m04_fragment_fragment_RenderPipeline`. Both attachments are
    // unfilterable, so the composite has no sampler and two `textureLoad`s.
    let hardwood = Texture::new(4, 4, Some(vec![0; 4 * 4 * 4]));
    hardwood.set_wrapping(
        three_rs::textures::Wrapping::Repeat,
        three_rs::textures::Wrapping::Repeat,
    );
    let mut knot = MeshBasicNodeMaterial::new();
    knot.color_node = Some(texture_uv(&hardwood, uv().mul(vec2(10.0, 4.0))));
    show(
        "multiple_rendertargets_knot",
        &knot,
        SetupContext {
            mrt: Some(three_rs::materials::MrtContext {
                node: {
                    let mut node = three_rs::nodes::mrt(vec![("output", output_property())]);
                    node.set_deferred("normal", normal_world);
                    node
                },
                attachments: vec!["output".to_string(), "normal".to_string()],
                output_types: Vec::new(),
            }),
            ..SetupContext::default()
        },
    );
    let mut options = three_rs::renderer::RenderTargetOptions::default();
    options.min_filter = three_rs::TextureFilter::Nearest;
    options.mag_filter = three_rs::TextureFilter::Nearest;
    let g_buffer = three_rs::renderer::RenderTarget::new_with_options(800, 500, options).unwrap();
    g_buffer.set_count(2);
    g_buffer.set_texture_name(1, "normal");
    let attachments = g_buffer.textures();
    let mut composite = MeshBasicNodeMaterial::new();
    composite.name = "RenderPipeline";
    composite.fragment_node = Some(three_rs::materials::render_output(
        mix(
            texture(&attachments[0]),
            texture(&attachments[1]),
            step(0.5, screen_uv().x()),
        ),
        three_rs::ToneMapping::None,
    ));
    composite.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "multiple_rendertargets_composite",
        &composite,
        SetupContext::default(),
    );

    // …and `webgpu_multiple_rendertargets_readback`'s `QuadMesh`, the same
    // composite as a bare `NodeMaterial`'s `colorNode` — against its `m04`.
    // No inline sRGB tail: the separate `outputColorTransform` pass (`m06`)
    // does that, as for every quad drawn with `antialias: true`.
    let mut readback_quad = MeshBasicNodeMaterial::new();
    readback_quad.color_node = Some(mix(
        texture(&attachments[0]),
        texture(&attachments[1]),
        step(0.5, screen_uv().x()),
    ));
    readback_quad.vertex_node = Some(three_rs::materials::quad_vertex_node());
    show(
        "multiple_rendertargets_readback_quad",
        &readback_quad,
        SetupContext::default(),
    );
}

/// Rung `webgpu_loader_gltf_diffuse_roughness`: three's dump m18
/// (`00_albedo_control_0.14`, a `MeshPhysicalMaterial` at `diffuseRoughness =
/// 1`) — `DiffuseRoughness` and the two `EON_DirectionalAlbedo` if/else
/// blocks. m20 (`01_diffuse_matte_0.00`, the extension at a factor of 0) is
/// the plain physical shader, and m16 the plain standard one.
fn dump_diffuse_roughness() {
    let cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let environment = PmremEnvironment::new(&cube);
    let ctx = || SetupContext {
        environment: Some(Environment::Pmrem(environment.handle())),
        ..SetupContext::default()
    };
    let rough = MeshBasicNodeMaterial {
        diffuse_roughness: 1.0,
        ..MeshBasicNodeMaterial::physical(Color::new(0.12, 0.1, 0.09), 0.95, 0.0)
    };
    show("gltf_diffuse_roughness_on", &rough, ctx());
    let matte = MeshBasicNodeMaterial::physical(Color::new(0.45, 0.28, 0.21), 0.95, 0.0);
    show("gltf_diffuse_roughness_zero", &matte, ctx());
}

/// `webgpu_cubemap_mix`: `scene.environmentNode = mix( pmremTexture( cube2 ),
/// pmremTexture( cube1 ), oscSine( time.mul( .1 ) ) )`, and the background is
/// the same node with `getTextureLevel` fixed at 0.5. Three's `m08` (the
/// background) and `m10` (DamagedHelmet's `Material_MR`, here without its
/// maps: the environment half is what this section is for).
fn dump_cubemap_mix() {
    let face = || {
        vec![
            Image {
                width: 1,
                height: 1,
                data: vec![0; 4],
            };
            6
        ]
    };
    let cube1 = PmremEnvironment::new(&CubeTexture::new(face()));
    let cube2 = PmremEnvironment::new(&CubeTexture::new(face()));
    let (pmrem1, pmrem2) = (cube1.handle(), cube2.handle());
    let node = EnvironmentNode::new(move |uv, level| {
        mix(
            pmrem2.sample(uv.clone(), level.clone()),
            pmrem1.sample(uv, level),
            osc_sine(time().mul(0.1)),
        )
    });

    let mut background = MeshBasicNodeMaterial::new();
    background.name = "Background.material";
    background.vertex_node = Some(three_rs::materials::background_vertex_node());
    background.side = Side::Back;
    background.depth_test = false;
    background.depth_write = false;
    background.color_node = Some(three_rs::materials::background_environment_color_node(
        &node.with_texture_level(float(0.5)),
    ));
    show(
        "cubemap_mix_background",
        &background,
        SetupContext::default(),
    );

    let helmet = MeshBasicNodeMaterial::standard(Color::new(1.0, 1.0, 1.0), 1.0, 1.0);
    show(
        "cubemap_mix_material",
        &helmet,
        SetupContext {
            environment: Some(Environment::Node(node)),
            ..SetupContext::default()
        },
    );
}
/// Rung `webgpu_materials_alphahash`, against
/// `target/dumps/webgpu_materials_alphahash/m13`+`m14`: the instanced
/// `MeshStandardMaterial` with `alphaHash` and `opacity` 0.5 under a PMREM
/// environment. The fragment opens with `getAlphaHashThreshold` as a real
/// `fn` (its `hash2D` / `hash3D` inlined, the CDF `select`s as nested
/// `if`s) and discards `DiffuseColor.w < getAlphaHashThreshold(
/// positionLocal )` — the instanced `positionLocal` varying — before the
/// opaque `DiffuseColor.w = 1.0`.
fn dump_materials_alphahash() {
    let cube = CubeTexture::new(vec![
        Image {
            width: 1,
            height: 1,
            data: vec![0; 4],
        };
        6
    ]);
    let environment = PmremEnvironment::new(&cube);
    let mut material = MeshBasicNodeMaterial::standard(Color::from_hex(0xffffff), 1.0, 0.0);
    material.alpha_hash = true;
    material.opacity = 0.5;
    show(
        "materials_alphahash",
        &material,
        SetupContext {
            instance_count: Some(27),
            instanced: true,
            instance_color: Some(27),
            environment: Some(Environment::Pmrem(environment.handle())),
            ..SetupContext::default()
        },
    );
}

/// Rung `webgpu_tsl_halftone`, against `target/dumps/webgpu_tsl_halftone/`:
/// the shared default material (m00, m01) and Michelle's skinned body (m03,
/// m04), both with `outputNode = halftones( output )`, under the page's
/// directional and ambient lights.
fn dump_tsl_halftone() {
    let halftones = webgpu_tsl_halftone::Halftones::new();
    let lights = || {
        vec![
            LightDesc {
                index: 0,
                kind: LightKind::Ambient,
                shadow_map: None,
            },
            LightDesc {
                index: 1,
                kind: LightKind::Directional,
                shadow_map: None,
            },
        ]
    };

    let mut default = MeshBasicNodeMaterial::standard(Color::from_hex(0xff622e), 1.0, 0.0);
    default.output_node = Some(halftones.output_node());
    show(
        "tsl_halftone_default",
        &default,
        SetupContext {
            lights: lights(),
            ..SetupContext::default()
        },
    );

    let diffuse = Texture::new(512, 512, Some(vec![0; 4]));
    let glossiness = Texture::new(512, 512, Some(vec![0; 4]));
    let specular_map = Texture::new(512, 512, Some(vec![0; 4]));
    let normal_tex = Texture::new(512, 512, Some(vec![0; 4]));
    let mut body = MeshBasicNodeMaterial::physical(Color::new(1.0, 1.0, 1.0), 1.0, 0.5);
    body.side = Side::Double;
    body.map = Some(diffuse);
    body.metalness_map = Some(glossiness.clone());
    body.roughness_map = Some(glossiness);
    body.specular_color_map = Some(specular_map);
    body.normal_map = Some(normal_tex);
    body.normal_scale = three_rs::math::Vector2::new(1.0, -1.0);
    body.ior = 1.45;
    body.output_node = Some(halftones.output_node());
    show(
        "tsl_halftone_body",
        &body,
        SetupContext {
            skin: Some(three_rs::nodes::skinning::SkinEntry {
                bones: 65,
                previous: false,
            }),
            lights: lights(),
            ..SetupContext::default()
        },
    );
}

/// `webgpu_tsl_earth`: the globe (a `MeshStandardNodeMaterial` with a
/// `bumpMap()` of a TSL expression and an `outputNode` mixing in the night
/// side and the atmosphere) against three's `m01` / `m02`, and the `BackSide`
/// atmosphere against `m03` / `m04`. One directional light.
fn dump_tsl_earth() {
    let day = Texture::new(4096, 2048, Some(vec![0; 4]));
    let night = Texture::new(4096, 2048, Some(vec![0; 4]));
    let bump = Texture::new(4096, 2048, Some(vec![0; 4]));
    let (globe, atmosphere) =
        webgpu_tsl_earth::materials(&day, &night, &bump, three_rs::Vector3::new(0.0, 0.0, 3.0));
    show(
        "tsl_earth_globe",
        &globe,
        SetupContext {
            lights: vec![LightDesc {
                index: 0,
                kind: LightKind::Directional,
                shadow_map: None,
            }],
            ..SetupContext::default()
        },
    );
    show("tsl_earth_atmosphere", &atmosphere, SetupContext::default());
}

/// `webgpu_sky`: `SkyMesh`'s `vertexNode` and `colorNode` against three's
/// `m00` / `m01`. `tests/nodes_sky_wgsl.rs` gates the same two stages.
fn dump_sky() {
    let sky = three_rs::addons::objects::SkyMesh::new();
    let material = sky.mesh.borrow().mesh().unwrap().material.clone().unwrap();
    show("sky", &material, SetupContext::default());
}

/// `webgpu_ocean`: `WaterMesh`'s material against three's `m09` / `m10`.
/// `tests/nodes_water_wgsl.rs` gates the same two stages.
fn dump_water() {
    let normals = three_rs::Texture::new(4, 4, Some(vec![0; 64]));
    let water = three_rs::addons::objects::WaterMesh::new(
        std::rc::Rc::new(three_rs::geometries::plane_geometry(10000.0, 10000.0, 1, 1)),
        three_rs::addons::objects::WaterMeshOptions::new(normals),
    );
    let material = water
        .mesh
        .borrow()
        .mesh()
        .unwrap()
        .material
        .clone()
        .unwrap();
    show("water", &material, SetupContext::default());
}

/// `webgpu_water`: `Water2Mesh`'s material against three's `m18` / `m19`, and
/// with a flow map against `tools/dump-pages/water2_flow_map.html`'s `m03` /
/// `m04`. `tests/nodes_water_wgsl.rs` gates the same stages.
fn dump_water2() {
    for (name, flow_map) in [("water2", false), ("water2_flow_map", true)] {
        let map = || three_rs::Texture::new(4, 4, Some(vec![0; 64]));
        let mut options = three_rs::addons::objects::Water2MeshOptions::new(map(), map());
        if flow_map {
            options.flow_map = Some(map());
        }
        let water = three_rs::addons::objects::Water2Mesh::new(
            std::rc::Rc::new(three_rs::geometries::plane_geometry(30.0, 40.0, 1, 1)),
            options,
        );
        let material = water
            .mesh
            .borrow()
            .mesh()
            .unwrap()
            .material
            .clone()
            .unwrap();
        show(name, &material, SetupContext::default());
    }
}
