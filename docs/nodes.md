# The node system (rungs 4–5)

Rungs 1–3 shipped hand-written WGSL whose headers documented, statement by
statement, the three.js node flow each file stood in for. Rung 4 replaces those
headers with code: the WGSL is now generated. This note says how, and is the
contract later rungs extend.

Ground truth for the shape of the output is a dump of what Chrome's
`GPUDevice.createShaderModule` actually receives for `webgpu_depth_texture`,
`webgpu_instance_mesh`, `webgpu_materials_basic`, `webgpu_rtt` and
`webgpu_lights_phong` (a temporary
puppeteer hook; dumps under `target/dumps/`, nothing committed). Every generated
shader is read against its dump.

## 1. The graph in Rust

```rust
pub struct NodeRef(Rc<Node>);          // src/nodes/node.rs
pub enum Node { Const(..), Uniform{..}, Attribute{..}, Varying{..},
                Property{..}, Var{..}, Assign{..}, Operator{..}, Math{..},
                Swizzle{..}, Join{..}, Convert{..}, Texture{..}, Buffer{..},
                ArrayElement{..}, Builtin{..}, Stack{..}, If{..}, Code{..}, … }
```

**`Rc<Node>`, immutable, enum.** Three's nodes are mutable JS objects: `setup()`
returns a replacement node, `TempNode` caches its generated snippet on itself,
`getCacheKey()` walks and memoises, `NodeBuilder.getUniformFromNode` /
`getVarFromNode` / `getVaryingFromNode` stash per-node state in
`nodeData[ node.uuid ][ shaderStage ]`. Three trade-offs, decided as follows.

*Identity without an arena.* All of that per-node state is keyed on node
identity. `Rc::as_ptr` is a stable `usize` key, so the builder keeps
`HashMap<(usize, Stage), NodeData>` and nodes need no mutable fields at all. An
arena with `NodeId`s would give the same keys but forces every TSL function to
take the arena (or a thread-local), which destroys the reading order of ported
example code. `Rc<RefCell<dyn Node>>` would model Three literally but re-enters
`borrow_mut()` during a recursive `generate()` — a guaranteed runtime panic
class, and exactly the silent-failure shape this project is told to avoid.

*Module singletons.* `positionLocal`, `normalWorld`, `cameraViewMatrix` are
module-level singletons in TSL, and that sharing is load-bearing: two uses of
`cameraViewMatrix` must resolve to *one* uniform. The Rust accessors are
`thread_local!` lazily-initialised `NodeRef`s cloned on each call, so
`camera_view_matrix()` returns the same `Rc` every time, and pointer identity
does the deduplication that Three gets from object identity.

*`positionLocal` is a varying.* In r186 `Position.js` reads
`positionLocal = positionGeometry.toVarying( 'positionLocal' )`, not
`.toVar()`. It matters as soon as a fragment-stage node is built on it — rung
7's `maskNode` is — because the attribute itself may only be read in the vertex
stage. The port's `Node::Varying` arm already degrades a varying that no
fragment-stage node requests into a plain `var<private>`, so making the
accessor faithful changed no earlier rung's WGSL by a byte.

*`setup()` returning a replacement.* Three's `Node.build()` calls `setup()`,
caches the returned node, then generates from it. Here `setup` is a method on
the builder (`NodeBuilder::setup(&NodeRef) -> NodeRef`) with the result cached
in the same node-data map, so the node itself stays immutable. A node whose
whole job is to expand into a subgraph (`RangeNode`, `InstanceNode`,
`BasicEnvironmentNode`, `RenderOutputNode`, `CubeMapNode`) is a variant whose
`setup` builds the subgraph; a node that emits a snippet directly
(`OperatorNode`, `MathNode`, `SwizzleNode`) has no `setup`.

*`TempNode` caching.* A `Math`/`Operator`/`Texture` node reached more than once
in a stage is emitted once into a `nodeVarN` private var and referenced
thereafter — the same `node_var` mechanism as `VarNode`, decided by the same
reference count Three uses (`builder.getDataFromNode(...).usageCount`). The
reference count is gathered in an *analyse* pass before the generate pass, which
is how Three gets `nodeVar0 = textureSample(...)` ahead of three uses of it in
`saturation()` (see `webgpu_rtt`'s FX fragment).

*`getCacheKey()`.* A recursive hash over the variant discriminant plus child
keys plus the *identity* of uniform/texture/attribute slots (not their values) —
so two materials with the same graph shape share a program, and changing a
uniform's value never rebuilds. Memoised per `Rc::as_ptr` in the program cache.

*Stacks and `Fn()`.* `builder.addStack()` / `removeStack()` become a
`Vec<Vec<NodeRef>>` of statement lists on the builder; `Node::Stack` holds the
finished list. `Fn()` is `Node::Call { body: Rc<dyn Fn(&[NodeRef]) -> NodeRef>,
layout: Option<FnLayout> }`. With `layout: None` the body is *inlined* into the
current stack, which is what Three does and what the dumps show: `saturation()`
appears three times expanded inside one expression in `webgpu_rtt`'s FX
fragment, not as a `fn` call. With a layout it emits a real
`fn tsl_name(...) -> T` into the `// codes` section — that is how
`sRGBTransferOETF` and the premultiply helpers appear in the output pass, and
it is the hook rung 7's custom `Fn()` lands on.

Why an enum rather than `dyn Node`: the node set is closed (this is a port of a
fixed library, not a plugin surface), and an exhaustive `match` in
`node_type()`/`generate()` means a new variant for rung 5 cannot be silently
forgotten in one of the passes. The escape hatches for anything genuinely open
are `Node::Call` (TSL `Fn()`) and `Node::Code` (raw WGSL, e.g.
`tsl_inverse_mat3`).

## 2. TSL in Rust

`NodeRef` carries inherent methods, so ported example code reads like the JS:

```rust
material_fx.color_node = Some(hue(
    saturation(scene_pass_texture.rgb(), screen_fx.x().one_minus()),
    screen_fx.y(),
));
```

versus

```js
materialFX.colorNode = hue( saturation( scenePassTexture.rgb, screenFXNode.x.oneMinus() ), screenFXNode.y );
```

Rules:

* Properties in JS (`.rgb`, `.x`, `.xyz`, `.a`) are methods in Rust (`.rgb()`,
  `.x()`, `.xyz()`, `.a()`) — Rust has no property syntax, and making them
  methods keeps swizzles and operations in one namespace.
* Methods that JS spells on the node (`.mul`, `.add`, `.sub`, `.div`, `.max`,
  `.mix`, `.normalize`, `.cross`, `.dot`, `.cos`, `.sin`, `.one_minus`,
  `.negate`, `.element`, `.assign`, `.to_var`, `.append`) are inherent methods.
  Every argument is `impl Into<NodeRef>`, with `From<f64>`, `From<f32>`,
  `From<i32>`, `From<Color>`, `From<Vector2/3>` and `From<Matrix4>`, so
  `.mul(0.1)` and `.mul(some_node)` both work, exactly as in TSL.
* Functions that JS spells free (`mix`, `vec3`, `vec4`, `float`, `dot`, `max`,
  `texture`, `cube_texture`, `uniform`, `attribute`, `range`, `osc_sine`, `hue`,
  `saturation`, `luminance`) are free functions in `three_rs::tsl`.
* Accessor singletons are zero-argument functions: `position_local()`,
  `normal_local()`, `normal_world()`, `normal_view_geometry()`,
  `model_view_matrix()`, `model_world_matrix()`, `model_normal_matrix()`,
  `camera_projection_matrix()`, `camera_view_matrix()`,
  `camera_world_matrix()`, `uv()`, `vertex_index()`, `instance_index()`,
  `screen_coordinate()`, `time()`. Parens are the only divergence from TSL's
  bare names; the alternative (`static` `Lazy<NodeRef>`) cannot be a
  `thread_local` and `Rc` is not `Send`.
* Names track TSL even where Rust convention would differ
  (`position_local` for `positionLocal`, `osc_sine` for `oscSine`), so a reader
  can diff a ported material against the JS line by line.

## 3. NodeBuilder / WGSLNodeBuilder

**`nodes::NodeBuilder`** (`src/nodes/builder.rs`) is everything that is not
WGSL syntax:

* the build context: material, geometry, object flags (`is_instanced_mesh`,
  `instance_count`, `is_quad_mesh`), render-target-or-canvas, camera kind;
* the two stages, built **fragment first, then vertex** — Three's
  `defaultShaderStages = [ 'fragment', 'vertex' ]`, which is why the dumped
  uniform indices run `nodeUniform0/1/2` in the fragment and jump to
  `nodeUniform5` in the vertex;
* `setup_position` / `setup_vertex` / `setup_diffuse_color` /
  `setup_variants` / `setup_lighting` / `setup_outgoing_light` /
  `setup_environment` / `setup_output`, i.e. `NodeMaterial`'s flow, as methods
  on the material port so a subclass overrides one of them;
* slot allocation: `get_uniform_from_node`, `get_var_from_node`,
  `get_varying_from_node`, `get_attribute`, `get_buffer_from_node`,
  `get_code_from_node`, each idempotent per `(node, stage)`;
* the flow: a `Vec<String>` of statement lines per stage, plus the var and
  varying declaration lists, plus `result` (the vertex clip-space snippet / the
  fragment output snippet);
* attribute → `@location(n)` assignment, in first-use order across stages
  (fragment first), which is why `webgpu_rtt`'s box gets `uv` at location 0 and
  `position` at location 1;
* uniform group layout and byte offsets (§4);
* the cache key.

**`nodes::wgsl`** (`src/nodes/wgsl.rs`) is the WGSL specialisation:

* `Type` → `f32` / `vec3<f32>` / `mat3x3<f32>` / `texture_2d<f32>` /
  `texture_depth_2d` / `texture_cube<f32>` and the constant formatter
  (`1.0`, `vec3<f32>( 0.57735, 0.57735, 0.57735 )`);
* method-name mapping (`one_minus` → `( 1.0 - x )`, `inverse_sqrt` →
  `inverseSqrt`, `mod` → `%`, comparison-to-`vec3<bool>` casts);
* the sampling snippets: `textureSample`, `textureSampleLevel`, and the
  `textureLoad` + `textureDimensions` + `tsl_coord_clampS_clampT_2d` form a
  *non-filterable* texture (a depth texture with nearest filters) forces —
  `webgpu_depth_texture`'s quad uses that path and has **no sampler binding**;
* the fixed skeleton (`// uniforms`, `// varyings`, `// vars`, `// codes`,
  `@vertex fn main(...) -> VaryingsStruct`,
  `@fragment fn main(...) -> OutputStruct`, `var<private> varyings`,
  `diagnostic( off, derivative_uniformity )`);
* bind-group-layout emission: `wgpu::BindGroupLayoutEntry` per binding with the
  visibility mask the dump shows (`7` = vertex|fragment|compute for uniform
  buffers, `2` = fragment for textures and samplers).

The split is a module boundary rather than a trait, because there is exactly one
backend and a trait with one implementor is noise; the boundary is drawn where a
trait would go, so introducing one later is mechanical.

## 4. How the renderer consumes it

```
(material, geometry, object flags, render-target-ness)
      │  NodeBuilder::build()
      ▼
NodeProgram {
    vertex_wgsl, fragment_wgsl,
    attributes:  Vec<AttributeSlot>   // name, Type, location, array_stride
    bind_groups: Vec<BindGroupDesc>   // group index → Vec<Binding>
    cache_key:   String
}
```

* `Binding` is `Uniforms { members: Vec<(UniformSource, Type, byte_offset)>,
  size, update: UpdateType }`, `TextureBinding(TextureSource)`,
  `SamplerBinding(SamplerDesc)` or `BufferBinding(BufferSource)`.
* `UniformSource` names *where the value comes from*, not a value:
  `CameraProjectionMatrix`, `CameraViewMatrix`, `CameraWorldMatrix`,
  `ModelWorldMatrix`, `ModelNormalMatrix`, `MaterialColor`, `MaterialOpacity`,
  `MaterialReflectivity`, `MaterialEnvRotation`, `TextureMatrix(id)`,
  `BackgroundRotation`, `BackgroundBlurriness`, `BackgroundIntensity`, `Time`,
  `ViewportSize`, `Literal(Vec<f32>)` (that last is `uniform( mouse )`). Writing
  a uniform block is a `match` over it, so the shader text and the bytes are
  produced by the same pass and cannot disagree — the failure mode that a
  hand-maintained `write_object_slot` has.
* Groups follow the dumps: the **render** group (camera, time, viewport,
  background params) is group 0 when it is used at all, the **object/node**
  group (material uniforms, textures, samplers, node buffers) is the next index
  — so a material that touches no camera uniform, like
  `webgpu_depth_texture`'s and `webgpu_rtt`'s quads, puts its object group at
  group 0. Bindings inside a group are numbered in creation order across both
  stages, fragment first.
* Uniform struct layout is WGSL's: `f32` align 4, `vec2` 8, `vec3`/`vec4`/
  `mat3x3`/`mat4x4` align 16 (`mat3x3<f32>` occupying 48 bytes), struct size
  rounded up to 16. Offsets are computed while the member list is built.
* `NodeProgram`s are cached on `cache_key`; pipelines on
  `(cache_key, color_format, depth_format, sample_count, front_face,
  depth_write, depth_compare)`.
* Per frame, `Renderer::render()` walks the bindings and writes the ones whose
  `UpdateType` is due — `Render` once per `render()` call (camera, viewport),
  `Frame` once per frame (`time`), `Object` per draw (world matrix, normal
  matrix, material colour). That is `NodeFrame.update` plus
  `NodeUniformsGroup.updateType` in Three. Per-object blocks keep rung 1's
  single buffer with 256-byte dynamic offsets.

## 5. What rungs 1–3's hand-written WGSL is replaced by

| file | replaced by |
|---|---|
| `basic.wgsl` | `MeshBasicNodeMaterial` with no `colorNode`: `setup_diffuse_color` → `materialColor`, `setup_outgoing_light` → `diffuseColor.rgb`, `setup_output` → `max( vec4( .., a ), 0 )` |
| `quad.wgsl` | the same material with `colorNode = texture( depthTexture )` on a `QuadMesh` (vertexNode = the `array().element(vertexIndex)` triangle), via the `textureLoad` path |
| `normal_world_range_mix.wgsl` | `colorNode = mix( normal_world(), range(min,max), osc_sine( time().mul(0.1) ) )` plus `instanced_mesh()` inside `setup_position` |
| `basic_envmap.wgsl` | `setup_environment` → `BasicEnvironmentNode( cube_texture( envMap ) )` → `CubeMapNode`, plus `BasicLightingModel`'s `indirect`/`finish` |
| `background_cube.wgsl` | `Background::update`'s `NodeMaterial`: `vertexNode` = the skybox viewProj with `setZ(w)`, `colorNode` = `vec4(cubeMap).mul(backgroundIntensity)` under a context overriding `getUV`/`getTextureLevel` |
| `output_color_transform.wgsl` | `NodeMaterial` with `fragment_node = render_output( texture( fbTarget ) )` → `ColorSpaceNode`'s sRGB OETF between unpremultiply/premultiply, on a `QuadMesh` drawn with the ortho camera through the ordinary vertex flow |
| `mipmap.wgsl` | **stays.** Three's mipmap generator is raw WGSL too (`WebGPUTexturePassUtils`), not node-generated. The dumps confirm it: the module is named `mipmap` and the pipeline `mipmap-rgba8unorm-2d-array`, built from a string template, not from a node graph. |

Each file is deleted in the commit that replaces it, and rungs 1–3 are re-run
after each deletion: a regression there is the signal that the builder, not the
new material, is wrong.

## 6. Deferred at rung 4, and where each piece landed

Rung 4 shipped only `BasicLightingModel`, and this section listed what it left
out and where each piece would plug in. All of it has since landed and is
graded by the e2e ladder; the table now says which pages grade each piece and
which sections describe it.

| deferred at rung 4 | graded by | described in |
|---|---|---|
| Phong / Standard / Physical lighting models | `webgpu_lights_phong` (rung 5), `webgpu_lights_physical` (rung 8), and the physical lobes on the glTF pages | §7 (normal maps, from rung 5), §8 (the divergences); the lobes in §25 (sheen), §26 (anisotropy, transmission), §34 (clearcoat), §54 (diffuse roughness) and §95 (iridescence); a user `LightingModel` in §40 |
| lights themselves | the same pages, `webgpu_lights_selective`, `webgpu_lightprobe` | `lights_node()` in §40, `lights( [ … ] )` in §78, `LightProbeNode` in §60 |
| shadow maps | `webgpu_shadowmap` (rung 7), `webgpu_shadowmap_vsm`, `webgpu_shadowmap_pointlight`, `webgpu_shadowmap_opacity` | §32 (the filters, `filterNode` / `shadowNode`, VSM, `alphaMap` and `alphaTest` in the shadow pass), §43 (transmitted shadows), §71 (`builtinShadowContext`) |
| morph targets, skinning, batching | `webgpu_morphtargets` (rung 6), `webgpu_skinning` (rung 10), `webgpu_mesh_batch` (rung 11) | `setup_position`, at the hook this table named; their divergences in §8; compute skinning in §44 (`webgpu_skinning_points`) |
| tone mapping | `webgpu_shadowmap` (rung 7) and most lit pages after it | §24.4 (`.toneMapping()` on a node), §43 (AgX), §68 (Cineon); three's `CustomToneMapping` is not ported |
| post-processing `pass()` | `webgpu_postprocessing_masking` (rung 9) and every `webgpu_postprocessing_*` page | `docs/postprocessing.md` |
| compute | `webgpu_compute_points` (rung 12) | §11; indirect draws, struct storage and atomics in §33 |
| `SpriteNodeMaterial` | `webgpu_tsl_galaxy` (rung 13), `webgpu_sprites` | §10, §41 |
| clipping planes (#295) | `webgpu_clipping`, `webgpu_clipping_stencil` | `src/nodes/clipping.rs`. A `ClippingGroup`'s planes reach each draw as a `ClippingContext` (the `SetupContext`'s `clipping`), and `NodeMaterial.setupClipping()` / `setupHardwareClipping()` push `clipping()`, `clippingAlpha()` (alpha-to-coverage with MSAA) or `hardwareClipping()` (`clip_distances`, when the adapter has `wgpu::Features::CLIP_DISTANCES`; otherwise the fragment discards). Gated against three's WGSL by `tests/nodes_clipping_wgsl.rs`; the plane buffers' binding numbers are the one divergence, in §8. `material.clippingPlanes` is `WebGLRenderer`-only in three and is not ported. |
| MRT, vertex colours, fog, alpha test | `webgpu_mrt`, `webgpu_deferred`, `webgpu_multiple_rendertargets`; `webgpu_lines_fat`; `webgpu_fog_height`; `webgpu_shadowmap_pointlight` | MRT in §23 and §52; `vertexColor()` in §8; fog in §28 and §43; alpha test in §32.4 |

## 7. Sub-builds, and `normalMap` as the value of `normalView`

Rung 5's centre teapot sets `material.normalNode = normalMap( texture( … ) )`.
`normalMap()` is `TBNViewMatrix * ( texel * 2 - 1 )`, and `TBNViewMatrix` is
built from `normalView` — so `normalView` has to mean two different things in
one shader: *the geometric normal* inside the normal map's own expression, and
*the mapped normal* everywhere downstream (the lighting model). A single
memoised accessor cannot do that.

Three's answer is the **sub-build**. `NodeMaterial.setupNormal()` does not
assign anything; it installs a thunk on the builder:

```js
// NodeMaterial.js:472
builder.context.setupNormal = () => subBuild( this.setupNormal( builder ), 'NORMAL', 'vec3' );
```

`subBuild( node, name )` pushes `name` onto `builder.subBuildLayers` for the
duration of that node's build. Two things follow from being inside a layer:

1. `normalView` resolves **geometrically** (the layer is what tells the
   accessor not to call back into `context.setupNormal`), so the recursion
   terminates.
2. Every var the layer is *tagged on* gets its layer as a name prefix, which is
   where the dump's `NORMAL_normalView`, `NORMAL_tangentView`,
   `NORMAL_bitangentView` and `NORMAL_TBNViewMatrix` come from.

### What this port does

> Since §38 the layer and `NORMAL_VALUE` are the `sub_build` and
> `setup_normal` fields of one `BuildContext` stack; what follows is
> otherwise unchanged.

`src/nodes/tsl.rs` holds the layer and the context in two thread-locals,
because our TSL functions are free functions rather than methods on a builder
that is threaded through every call:

* `SUB_BUILD: Option<&'static str>` — the single active layer.
  `in_sub_build( "NORMAL", || … )` is `subBuild()`; `sub_build_name( "x" )` is
  the prefixer, and `to_var()` runs every name through it.
* `NORMAL_VALUE: Option<NodeRef>` — `builder.context.setupNormal`'s *result*,
  i.e. the material's `normalNode`. `NodeMaterial::setup()` installs it for the
  whole of the material's setup with `with_material_normal( material.normal_node,
  … )`, which is the direct equivalent of Three assigning the thunk to
  `builder.context`: both make the material's choice visible to any accessor
  reached from anywhere inside the setup, without passing it down by hand.

`normal_view()` then reads both:

```rust
let layer = SUB_BUILD.with(|s| *s.borrow());
let value = if layer.is_some() { None } else { NORMAL_VALUE.with(|v| v.borrow().clone()) };
```

Inside `NORMAL` it is the geometric normal; outside it, the material's
`normalNode` if there is one. The memo is keyed on `(layer, value)` rather than
being a singleton, so the two meanings coexist as two vars in one shader —
which is exactly what the dump shows.

Rung 6 added a third input to that key: `builder.isFlatShading()`, which
`normalViewGeometry` switches on (`normalFlat` — the screen-space derivative
cross product — instead of the `v_normalViewGeometry` varying). The key stands
in for Three's *per-build* `nodeData`, so every fact the accessor reads has to
be in it; with the flag missing, a flat-shaded material built after a smooth one
in the same process silently reused the smooth normal.
**Everything that reads `normalView` has to share that key.** `normalWorld` and
the `tangentView` / `bitangentView` pair both do, through `normal_key()`. They
were plain `accessor!` singletons until rung 8, which made them bake in whatever
`normalView` the *first* material built in the process happened to resolve to;
every later material then re-emitted `normalView = normalViewGeometry;` after
its bump-mapped assignment, silently replacing the perturbed normal with the
geometric one for the rest of the shader. Only `webgpu_lights_physical`
exercised it — it is the first ladder example with both a `bumpMap` and a
`HemisphereLight` (the one `normalWorld` reader) on the same material.

### Tagging is on ancestors, not descendants

Three tags the node a layer is *declared through*, and the tag propagates up
`builder.chaining` to that node's **ancestors** — not down to what it is built
from. So in the dump `NORMAL_TBNViewMatrix` is prefixed but the two vars it is
assembled from, `tangentViewFrame` and `bitangentViewFrame`, are not, even
though they are only ever reached from inside the layer. `to_var_untagged()` is
the sibling of `to_var()` that skips the prefixer for exactly these.

### Scope

One layer at a time is all the ladder needs, and `NORMAL` is the only name so
far. Three also runs the position chain as a `VERTEX` sub-build; this port does
not (see §8, "`VERTEX_` sub-builds" — cosmetic, because nothing reads a second
meaning of a vertex-stage node). If a later rung needs nested or concurrent
layers, `SUB_BUILD` becomes a `Vec<&'static str>` and `sub_build_name()` joins
it, which is what `getSubBuildProperty()` does.

## 8. Known divergences from the dumps

Textual identity is not a goal; these are the deliberate or unexplained
differences, each verified to be pixel-neutral.

* **`enable subgroups;` and `@builtin( subgroup_size )`.** On a device that
  has the `subgroups` feature (`renderer.hasFeature( 'subgroups' )`,
  `WGSLNodeBuilder.js:1907`), three's compute template emits the directive
  and threads a `subgroupSize : u32` parameter into every `@compute` entry
  point, whether or not the kernel uses either; `webgpu_compute_points` uses
  neither. This port emits neither in a kernel that uses neither, because
  `enable subgroups;` is a WebGPU feature request that fails to compile on an
  adapter without the feature, and an unused entry-point parameter is the only
  thing it would buy. Since the subgroup sweep (§84) both come back, in
  three's text, for a stage that reads a subgroup builtin or calls a subgroup
  function, which is what three.js should be doing.
  `tests/nodes_compute_wgsl.rs::canonical()` strips both before diffing.
* **One storage binding, not two.** Three allocates a fresh `NodeStorageBuffer`
  per stage (`sharedNodeData` is declared but never written for storage
  buffers), so the *same* particle buffer appears twice in the points
  material's group 1: binding 0 visible to `FRAGMENT` and binding 2 visible to
  `VERTEX`. wgpu cannot give one resource two binding numbers in one group, and
  would not gain anything by it. This port emits one binding with
  `VERTEX | FRAGMENT`, which shifts the object group's later binding numbers by
  one. Same class as the instance-buffer binding swap below: the layout and the
  shader come from the same descriptors.
* **Widening-only `format()`.** Three's `NodeBuilder.format()` will narrow
  (`vec4` → `vec3` by swizzle) and re-wrap same-width casts; `wgsl::convert()`
  ports only the widening half (`vec2` → `vec4( v, 0.0, 1.0 )` and friends) and
  leaves same-width and narrowing casts to the explicit constructor the node
  already carries. The full ladder was tried first and moved 73 lines of WGSL
  across six green rungs, all of them Three re-wrapping a value it had just
  built; the widening half is the part that is load-bearing.
* **Generated names.** `nodeVarN` / `nodeUniformN` / `nodeVaryingN` counters are
  allocated by this port's own traversal order, so the numbers differ from the
  dumps even where the structure matches. Two more counters join them at
  `webgpu_postprocessing_bloom_selective`: a `NodeBuffer_N` block is numbered
  from the port's own buffer table rather than from three's node id
  (`NodeBuffer_0` against the dump's `NodeBuffer_1297`), and a uniform *buffer*
  does not consume a `nodeUniformN` index here where three.js gives it one —
  so `Bloom_comp`'s object struct runs `0, 2, 4, 6, 8, 10, 11` where three's
  runs `0, 3, 5, 7, 9, 11, 12`. Numbering the buffer would shift every green
  dump for nothing. Semantic names (`DiffuseColor`,
  `positionLocal`, `modelViewMatrix`, `v_normalViewGeometry`,
  `cameraProjectionMatrix`) do match.
* **`DiffuseColor.w = 1.0`.** Emitted under `builder.isOpaque()`, as
  `setupDiffuseColor()` does (see §9.1). Three emits it for three of the four
  examples but not for `webgpu_depth_texture`'s scene material, despite
  identical material settings (`transparent: false`, `blending:
  NormalBlending`, so `isOpaque()` is true there too) — unexplained; this port
  emits it for all four. It is pixel-neutral here because `materialOpacity` is 1
  in every rung-1–4 material, so the preceding `w = w * opacity` already
  leaves 1. **This habit stops at `Line2NodeMaterial`**, whose constructor sets
  `blending = NoBlending`: `isOpaque()` is false there, Three does not emit the
  line, and neither does the port. It is not pixel-neutral for a fat line —
  `alphaLine()` writes the coverage into `DiffuseColor.w` and the output pass
  reads it — so §12 treats it as a structural requirement, not a cosmetic one.
* ~~**Output-pass depth attachment.**~~ Withdrawn at rung 9: the port's canvas
  passes do carry the `depth24plus` attachment three.js gives them
  (`canvas_pass( true )`), and the pipeline declares `less-equal` /
  `depthWriteEnabled: true` to match `renderPipeline_RenderPipeline_19` in the
  rung-9 dump.
* **Canvas format.** `rgba8unorm` instead of Chrome's preferred `bgra8unorm`,
  so readback is already in comparator order. Same 8-bit unorm precision.
* **Declaration order.** `var<private>` declarations and `fn` definitions are
  emitted in the order the flow first reaches them; Three emits them in its own
  cache order. The set is identical, so naga sees the same program.
* **`VERTEX_` sub-builds.** Three runs `subBuild( node, 'VERTEX' )` for the
  position chain, which gives its vertex stage a second name for every node
  (`VERTEX_nodeVarN`) and one extra temp: `nodeVarN = cameraProjectionMatrix *
  vec4( v_positionView, 1.0 ); v_modelViewProjection = nodeVarN;`. This port
  writes the varying directly. Cosmetic.
* **Property-assignment temps.** Where Three writes `nodeVarN = expr; prop =
  nodeVarN;` this port writes `prop = expr;`, and Three's no-op
  `indirectDiffuse = vec4<f32>( 0.0, 0.0, 0.0, 0.0 ).xyz;` is omitted.
* **Uniform-struct member order.** Members are appended to a group's struct in
  the order the traversal first reaches them, so a struct's *layout* can differ
  from the dump's even when its membership and total size agree. The
  `screen_uniforms` material of `dump_wgsl` is the worked example: its render
  group holds the same six members as Three's `renderStruct` and comes to the
  same 288 bytes, and its object group the same five as `objectStruct` at the
  same 160, but `viewport` sits at byte 128 here and Three puts it elsewhere.
  This is safe only because the struct, its `std140`-style padding and the
  bytes the CPU writes all come from one description of the group (see
  `UniformContext::bytes`) — nothing outside the port ever addresses a member
  by offset. It is a divergence to *record*, not one to chase: matching Three's
  order would mean reproducing its node-cache order, which the "Generated
  names" bullet above already declines to do.
* **Instance buffer binding indices.** The two bindings of the instanced
  material's object group are swapped relative to the dump; the layout is built
  from the same descriptors the shader is, so they cannot disagree.
* **Attribute `@location` order.** On the instanced-attribute path (§9.2) this
  port assigns locations in flow order: since rung 6 `positionLocal = position`
  is emitted first, so `position` takes 0, the four instance-matrix `vec4`s
  1–4 and `normal` 5; Three's dump puts both geometry attributes first.
  Pixel-neutral, but note it is *not* free: the same flow order decides which
  `range()` buffer is filled first, which is load-bearing (§9.2,
  `tests/nodes_range_buffers.rs`). Same class as the binding-index swap: the vertex buffer
  layouts come from the same `AttributeSlot`s the shader's declarations do.
* **Matrix column index literal.** `m[ 0u ]` where Three prints `m[ 0 ]`.
* **`NORMAL_normalView` with no normal map.** Three always runs its
  `setupNormal` thunk, so even a material with no `normalNode` gets the
  sub-build pair `NORMAL_normalView = normalViewGeometry; normalView =
  NORMAL_normalView;`. This port's `normal_view()` short-circuits to
  `normalViewGeometry` and emits one var. Same value.
* **`ivec2` morph coordinate.** `getMorph()`'s `ivec2( x, y )` lands in a var of
  its own in Three's dump even though it is read once: `TextureNode` builds its
  uv snippet twice during the analyze stage, so `TempNode`'s usage count passes
  1. This port counts one usage, so `morph_reference()` asks for the var
  explicitly rather than leaving the join inlined — same shape, for a different
  reason.
* **Branch-local temps.** A node read from both arms of a `Select` is promoted
  to a var by this port (usage 2) and emitted in each arm; Three caches the
  property name per flow scope, so its `else` arm re-inlines the expression
  (`nodeVar10 = ( 1.0 / max( pow( length( nodeVar7 ), … )` in the rung-6
  fragment dump). Same value in both arms.
* **MaterialX `fn` declaration order.** Three emits the `mx_*` helpers in
  dependency order (`mx_select`, `mx_negate_if`, `mx_gradient_float_1`,
  `mx_gradient_vec3_1`, `mx_trilerp_1`, …); this port's `Node::Call` arm emits
  the function before it generates the call's arguments, so a caller lands
  before its callees. WGSL has no forward-declaration rule for functions
  defined in the same module, so naga accepts both orders and the bodies are
  identical.
* **`FlipNode`'s one-minus.** `screenUV.flipY()` prints `vec2<f32>( v.x, 1.0 -
  v.y )` in three, because `FlipNode.generate()` builds that component as a
  bare string. The port builds it out of `sub`, so it comes out parenthesised:
  `vec2<f32>( v.x, ( 1.0 - v.y ) )`. Same value.
* **One trailing blank line in `// codes`.** Three's assembly leaves one more
  empty line between the last `fn` and `@fragment` than this port's does. Pure
  whitespace; naga does not see it.
* **Splatted vector constants.** `clamp( x, vec3<f32>( 0.0, 0.0, 0.0 ),
  vec3<f32>( 1.0, 1.0, 1.0 ) )` where Three prints `vec3<f32>( 0.0 )` /
  `vec3<f32>( 1.0 )`. Same value.
* **Shared sub-expressions across chains.** Where a single node feeds both the
  position chain and the colour chain of one material — the ground's
  `mx_fractal_noise_vec3` in `webgpu_shadowmap` — Three's cache emits it once
  and reuses the temp; this port re-evaluates it in each chain. The function is
  pure, so the values agree; only the instruction count differs.
* ~~**Fog parameters as constants.**~~ Gone since `scene.fog` (§28): a page
  that sets `scene.fog` gets `fogColor` / `fogNear` / `fogFar` (or
  `density`) as `renderStruct` members, as three does. Only a hand-built
  `scene.fog_node` with literal arguments — `webgpu_lights_phong`'s, which
  is literal in the page too — still has constants.
* **`toConst` on the shadow filter.** `to_const()` exists since
  `webgpu_postprocessing_radial_blur` (`Node::Let`, a WGSL `let nodeConstN`),
  but `pointShadowFilter`'s `shadowPosition` and `shadowPositionAbs` are still
  `to_var()`s, where Three uses `toConst()`. Same single evaluation, same
  value. Two of them are not optional: `Node::Swizzle` and `Node::Neg` are not
  kinds the builder promotes on usage count, so `shadowCoord.xyz` and
  `viewZ.negate()` are wrapped by hand or the expression would be emitted
  twice.
* **`sphericalGaussianBlur` hoists its direction into a var.** Three inlines
  `normalize( outputDirection )` into both the `getFace` and the `getUV` call
  of the `mipInt == 0` arm, and inlines the whole spiral-sample direction
  (`axis * cos( theta ) + ( ... ) * sin( theta )`) twice inside the sample
  loop; the port emits each once as a `nodeVar` and reads it twice. Same
  arithmetic, one fewer evaluation, and it shifts every `nodeVarN` number in
  `m09` of `dump-postprocessing_ca/` by one or two. `color.divAssign(
  weightSum )` is spelled `color.assign( color.div( weightSum ) )` and prints
  identically.

* **Helper `fn` declaration order and `fn0`/`fn1` numbering.** The `// codes`
  block is emitted in the order the builder first *generates* a call, which is
  not the order Three declares them in, and an anonymous `Fn()` takes its
  number from that order too — so `premultiplyAlpha` / `unpremultiplyAlpha` are
  `fn0` / `fn1` in the radial-blur quad where Three has them the other way
  round. WGSL has no forward-declaration rule for functions in the same module,
  so naga accepts both orders and the bodies are identical. (The MaterialX
  entry below is the same cause, seen first.)
* **`Node::Block` needs an explicit var.** An effect built as a statement list
  ending in a value — `radial_blur()` — is wrapped in a `to_var()` by the port,
  because `Node::Block` is not a kind `generate()` caches or `analyze()`
  promotes, so without it the whole block would be emitted once per read. Three
  gets the same result from `Fn()`'s own stack. Same statements, same order.
* **`PassNode`'s outer var is always emitted.** `PassNode.setup()` returns a
  `PassTextureNode`, and both are `TempNode`s, so the pair *can* emit two vars —
  `nodeVar0 = textureSample( … ); nodeVar1 = nodeVar0;`. Three only promotes a
  `TempNode` to a var when `analyze()` saw it read more than once, so in the
  `RenderPipeline` quad of `webgpu_postprocessing_ssaa`, where the pass texture
  is read exactly once, Three emits only `nodeVar0` (dump `m05`) while this port
  emits the copy and shifts every later `nodeVarN` by one. The port builds the
  pass as `to_var( None, texture_uv( … ) )` unconditionally — the same choice
  the masking rung's dump *did* show, where the outer node is read twice.
  The copy is a `var<private>` assignment of a value already in a register; the
  colour is the same.
* **Named lighting temps.** Three names `singleScatteringDielectric`,
  `multiScatteringDielectric`, `singleScatteringMetallic`,
  `multiScatteringMetallic`, `dfg` and `multiScatteringCompensation`; this port
  leaves them as numbered vars or inlines them where they are read once.
* **MRT member values are not promoted to a var.** Three's G-buffer fragment
  for `webgpu_deferred` writes `nodeVar1 = vec4<f32>( v_positionView,
  Metalness ); output.m1 = nodeVar1;` — the joined `vec4` is a `TempNode` that
  `analyze()` saw twice, once through the MRT node and once through the output
  struct member. This port's `MrtValue::Deferred` builds the value once and
  writes it straight into the member: `output.m1 = vec4<f32>( v_positionView,
  Metalness );`. Same value, one fewer `var<private>`, and every later
  `nodeVarN` shifts down. (Named MRT members whose value is a property read —
  `webgpu_postprocessing_bloom_selective`'s — get no var in either, which is
  why this only shows up here.)
* **Hoisted accumulator zeros.** In the physical flow, `LightingContextNode`'s
  five accumulators (`directDiffuse`, `directSpecular`, `irradiance`,
  `indirectDiffuse`, `indirectSpecular`) are zeroed together before the light
  loop rather than each at its first use. Nothing reads one before it is
  written either way. Each zero is emitted once: the accumulator is a var
  whose initialiser is the zero, and the flow pushes the var itself as the
  statement. It used to push `assign( vec3( 0 ) )`, which emitted the
  initialiser and then the same zero again (issue #281). The Phong, Lambert
  and Toon flow hoists nothing: each zero lands right above the statement
  that first uses it, as in three's dumps.
* **`clearcoatNormalView` assigned before the light loop (§34).** Three
  assigns the var at its first read, inside `direct()` after `irradiance`; the
  port assigns it where the normal is set up, ahead of the loop, and emits the
  direct clearcoat statement before the `irradiance` var rather than after.
  Straight-line assignments of the same values, each ahead of every read.
* **Inlined `faceDirection` and the extra `length()` temp.** Three keeps
  `faceDirection` and the point light's `length( lVector )` as their own vars;
  this port inlines the first and re-emits the second inside each arm of the
  distance-attenuation `if`/`else`, exactly as the dump does in the `else` arm.
* **Render-struct member order.** `nodeUniformN` numbers are assigned at
  *generation* time, but three.js orders the `renderStruct` / `objectStruct`
  members by the order the uniform *objects* were created — `uniform()` eagerly,
  `reference()` lazily — so dump 18's members run `18, 29, 30, 32, 33, 31, 17,
  19, 23, 22, 21, 24, 26, 27, 28`. This port appends members in generation
  order, and numbers without the gaps three leaves for uniforms it consumes but
  never emits (20, and object-group 8 in dump 18). The layout is built from the
  same member list the shader is, so they cannot disagree.
* **Builtins before varyings.** `@builtin( front_facing )` / `@builtin(
  position )` are emitted ahead of the `@location` parameters of `main`, and the
  `@location` numbering follows this port's varying order.
* **`NoBlending` on the shadow override material.** Three's shadow material sets
  `blending = NoBlending`, which makes `builder.isOpaque()` false and drops the
  `DiffuseColor.w = 1.0` line (dump 24). This port has no `blending` field and
  emits the line. The shadow pass's colour attachment is never sampled — only
  its depth is — so it is unobservable.
* **JPEG decode.** `TextureLoader` decodes through `zune-jpeg`; Chromium uses
  libjpeg-turbo, so the inverse DCT rounds differently. Measured on
  `uv_grid_opengl.jpg` against the browser's own decode: 34030 of 4194304
  channels differ by 1, 4428 by 2, 16 by 3; worst per-texel RGB distance 3.46,
  against a comparator threshold of 44.
* **meshopt filters follow the SIMD build, on purpose.** three.js'
  `meshopt_decoder.module.js` runs meshoptimizer's WebAssembly SIMD filters
  wherever SIMD validates (every current browser, and node). Those round
  `x + 0x1.8p23` to nearest-even and keep the low bits of the float, where the
  scalar C++ filters, and the `meshopt-rs` crate's copy of them, round half
  away from zero, and the crate's quaternion filter also reads its components
  unsigned. `src/loaders/meshopt.rs` ports the SIMD kernels operation for
  operation; `tests/gltf_meshopt.rs` holds them to the WebAssembly bytes.
* **Malformed `EXT_meshopt_compression` is an error.** A mode, filter and
  `byteStride` the extension does not allow together is `GltfError::Meshopt`
  up front; meshoptimizer only `assert`s them, and its release WebAssembly
  build compiles the asserts out and decodes garbage.

* **The skin matrix is CSEd.** `getSkinnedNormalAndTangent()` builds
  `bindMatrixInverse * skinMatrix * bindMatrix` once and reads three columns off
  it; Three re-emits the whole 4x4 product inside each `mat3x3<f32>` argument
  (three times in `m03_vertex_Ch03_Body`), because `OperatorNode` is a
  `TempNode` whose usage count is taken per *generated* argument. This port
  promotes it to one var and indexes that. Same matrix.
* **No bone texture.** `getBoneMatricesNode()` picks a `DataTexture` over the
  uniform array when the skeleton exceeds the device's uniform-buffer limit.
  Only the uniform branch is ported (`src/nodes/skinning.rs`); Michelle is 65
  bones = 4160 bytes, and a skeleton large enough to need the texture would
  fail loudly on the binding, not silently in the pixels.
* **`TBNViewMatrix` is keyed by sub-build *and side*.** Three caches the frame
  on the builder; this port caches it in a map keyed by the sub-build layer and
  `material.side`, because `negateOnBackSide` makes a `DoubleSide` material's
  frame a different expression from a `FrontSide` one and a process-wide cache
  would hand the first one out forever. Same expression per material.
* **`batch()`'s `toConst` block becomes vars (rung 11).** Every value
  `BatchNode` builds — the indirect texel coordinate pair, the matrix and
  colour coordinates, the four matrix rows — is a `toConst()` in Three, so its
  dump reads `let nodeConst0 = …` in construction order. This port has no
  `let`; `batch()` pushes the same values onto the statement list as
  `nodeVarN` vars, in Three's construction order, so the *sequence* of
  statements matches one for one and only the keyword and the numbering
  differ. Same class as the `toConst` entry above.
* **`mat3( batchingMatrix )` is hoisted (rung 11).** Three inlines the whole
  `mat3x3<f32>( m[0].xyz, m[1].xyz, m[2].xyz )` construction seven times in
  the `normalLocal` line, because `MathNode`'s usage count is reset per
  sub-build. This port sees seven usages of one node and hoists it to
  `nodeVar17`. Identical arithmetic, one seventh of the text.
* **`vBatchIndirectId` is declared and never read (rung 11).** Three's
  `batchIndirectIndex` is a `varyingProperty`, so it is written in the vertex
  stage and declared in the fragment stage even though nothing in this
  material reads it. The port reproduces the declaration, but its
  `@location` numbers differ from the dump's: the port builds the fragment
  stage first, so the varyings are numbered in fragment-flow order
  (`vBatchIndirectId` 0, `vBatchColor` 1, `v_normalViewGeometry` 2) where
  Three has 0/1/2 the other way round. Same class as "Attribute `@location`
  order".
* **Data-texture binding indices (rung 11).** Three's object group puts the
  uniform buffer at binding 0 and the three data textures at 1–3; the port
  emits the textures first and the buffer last. Same class as "Instance buffer
  binding indices": the layout and the shader come from the same descriptors.
* **Clipping-plane buffer binding indices (#295).** Three's render group
  numbers its bindings in the order they are created, fragment stage first: the
  fragment stage's plane `NodeBuffer`s sit ahead of the `render` struct, while
  the vertex stage's hardware-clipping buffer follows it (the knot in
  `tests/fixtures/webgpu_clipping/` has its fragment planes at binding 0,
  `render` at 1 and the vertex `clip_distances` planes at 2). The port's
  `render` struct is always binding 0 and every plane buffer follows. Same
  class as "Instance buffer binding indices": the layout and the shader come
  from the same descriptors.
  `tests/nodes_clipping_wgsl.rs` compares with the group-0 binding numbers
  canonicalised.
* **The indirect-diffuse block is emitted before the environment's (§25).**
  `PhysicalLightingModel.indirectDiffuse()` reads `irradiance`, and three runs
  it after `EnvironmentNode` has written `radiance` / `iblIrradiance`; this port
  pushes it while building `indirectDiffuse`, which is before. Nothing between
  the two points writes `irradiance` — on a lit page the light loop has already
  run, and on `webgpu_loader_gltf_sheen` there are no lights at all — so the
  statements are the same statements in a different order, with the same
  values. It is visible in the dump as the whole `singleScattering` /
  `multiScattering` pair (and, with sheen, the first `IBLSheenBRDF` term)
  sitting above `radiance = vec3<f32>( 0.0, 0.0, 0.0 )` instead of below it.
* **`IBLSheenBRDF` is inlined three times (§25).** Three gives it no
  `setLayout`, so it is not a `fn`; each of its three readers — the `irradiance`
  sheen term, the `iblIrradiance` one and the energy compensation — rebuilds
  the whole fit. The port does the same, because the three calls are three
  separate `NodeRef`s and the builder promotes by `Rc` identity. Identical
  arithmetic, identical text apart from the temp numbers.
* **`uv().flipY()` as a texture coordinate is not re-declared (§29).** In
  `webgpu_textures_2d-array_compressed` three writes the flip as `nodeVar0 =
  nodeVarying4; let nodeVar0 = vec2<f32>( nodeVar0.x, 1.0 - nodeVar0.y );` —
  a `let` shadowing the var it was just assigned — and samples with the `let`.
  The port keeps the var and puts the `vec2` inline in the `textureSample`
  call. Same expression evaluated once either way; the parenthesised one-minus
  is the `FlipNode` entry above.

* **A shared conversion is written out at each use (issue #141).** Three's
  `Node.build()` caches *any* cacheable node read more than once as
  `let nodeConstN`; the port promotes only `Op`, `Math` and `Join` nodes
  (`needs_var`) and leaves a shared `Cast` inline, so
  `determinant( mat3x3<f32>( m ) )` / `inverse( … )` repeat the constructor
  where three names it once. Same expression, same value; widening the
  promotion to casts would renumber the temps in every green dump.
  `tests/nodes_tsl_batch.rs::inline_let()` folds three's `let` back in before
  comparing.
* **`let nodeConstN` against `var nodeVarN`.** Where three caches a shared
  value it writes an immutable `let`; the port's promoted temp is a `var`.
  Pixel-neutral; `nodes_tsl_batch.rs` maps the one onto the other.
* **`billboarding()`'s matrices are explicit vars (issue #141).** Three
  assigns straight into the `modelWorldMatrix` / `modelViewMatrix` operator
  nodes and lets its builder turn them into temps; the port asks for the two
  `var`s itself (`to_var`) and assigns their elements in the flow. Same
  statements, same order, same value — `webgpu_tsl_vfx_flames` grades 31 of
  100000.
* **Usage-promoted temps (§31).** Three at 5f610f5 turns a temp that is read
  more than once into `let nodeConstN` without a `toConst()` in the source:
  `webgpu_compute_texture`'s `posX`, `posY`, `x`, `y` and `v`,
  `RaymarchingBox`'s hit-box temps and `webgpu_volume_perlin`'s
  `surfacePos + 0.5`. The port's builder still promotes such a temp to a
  `nodeVarN`, so both examples and `raymarching_box()` ask for `to_const`
  where the dump has a `let`, with a comment at each. The material tail's
  output value, `let nodeConstN = max( vec4<f32>( DiffuseColor.xyz,
  DiffuseColor.w ), vec4<f32>( 0.0 ) )`, is shared by every rung and stays a
  var here. Same single evaluation,
  same value; `tests/nodes_texture_wgsl.rs` compares the sections up to it.
* **Whitespace-only lines (§31).** Three leaves an indented blank line after
  the last statement of every `If` body and an empty `// directives` block at
  the top of a render stage. The port emits neither;
  `tests/nodes_texture_wgsl.rs::canonical()` drops lines that are empty or
  only whitespace on both sides.
* **Two unread `vec3` privates in `webgpu_volume_perlin` (§31).** Three's
  fragment declares two `var<private>` `vec3<f32>` temps (`nodeVar14`,
  `nodeVar15` in the fixture) that no statement in the module reads or writes. Nothing in `RaymarchingBox`, the page's
  `opaqueRaymarchingTexture` or `Texture3DNode.normal()` explains them —
  unexplained, and the port does not declare them. The gate compares the
  uniform block and the flow, not the `// vars` block.
* **One flat `instanceIndex` varying per `range()` (§33).** Every
  `tsl::instanced_range` wraps its own `instanceIndex` in its own varying (§9),
  so `webgpu_particles`' smoke sprite passes two flat `u32` varyings holding
  the same value, where three's `IndexNode` gives the one `instanceIndex` one
  varying. Same values, one extra interpolant, and the later `@location`s
  shift by one.
* **`varyings.positionLocal = positionLocal` (§33).** Three writes every
  assignment to a varying straight into `varyings.name`, so its vertex stage
  has `varyings.positionLocal = position;` and later `varyings.positionLocal =
  nodeConst1;`. The port keeps the vertex-stage value in a private var and
  writes the varying once, from that var, when the fragment stage asks for it.
  The fragment stage reads the same final value. Before #167 the port wrote
  the geometry's position there instead of the var, which was wrong, not a
  divergence; no graded frame could see it.
* **The banner.** The pinned commit's dumps are headed
  `// Three.js r187dev - Node System`, where r186's said `r186` and the port
  says `three-rs`.
  `tests/nodes_compute_indirect_wgsl.rs::canonical()` drops it, as
  `tests/nodes_compute_wgsl.rs` drops r186's.
* **`screenUV` read more than once is a var.** Three's `ScreenNode` is not
  cacheable (`isCacheable()` returns `false`), so each read writes
  `( fragCoord.xy / render.nodeUniformN )` inline. The port's `screen_uv()`
  is an operator node, and a second read promotes it to a `nodeVarN`
  assigned once. The value is the same. `Water2Mesh` reads it three times
  (§83.2); `tests/nodes_water_wgsl.rs` puts the expression back at each read
  before comparing (`inline_screen_uv`). Issue #287 tracks making it
  non-cacheable, as three's is.

### `LineBasicNodeMaterial` adds no divergence class

Three's own `LineBasicNodeMaterial` program, dumped off
d3-three's `examples/d3_treemap.html`, is in
`docs/lines/LineBasicNodeMaterial_27.{vert,frag}.wgsl` and `.layout.txt`.
Diffed against this port's `line_basic` section of `examples/dump_wgsl.rs`
(`MeshBasicNodeMaterial::line( 0xffffff )`), the only differences are the
banner, the `nodeUniformN` / `nodeVarN` counters, `var<private>` declaration
order and Three's `VERTEX_` sub-build temps — the "Generated names",
"Declaration order" and "`VERTEX_` sub-builds" entries above. Nothing about the
material is line-specific: `LineBasicNodeMaterial` is a bare `NodeMaterial`
with `setDefaultValues( new LineBasicMaterial() )`, and every default it sets
that reaches WGSL (`color`, `opacity`, `fog`, `transparent`) is one
`MeshBasicNodeMaterial` already has. `linewidth` / `linecap` / `linejoin` are
SVGRenderer-only — WebGPU always draws a one-pixel line. Hence no
`MaterialKind::Line`; see `src/materials/mod.rs`'s `line()`. What is
line-specific is the *pipeline*, and it comes from the object
(`getPrimitiveTopology( object, material )`), not the material.

### `vertexColor()` has no "no attribute" fallback

Three's `VertexColorNode.generate()` asks `builder.hasGeometryAttribute(
'color' )` and, when the geometry has none, emits a white `vec4` constant
instead of the attribute; `setupDiffuseColor()` guards the multiply with the
same question. The port has no geometry in hand at setup time —
`SetupContext` is the whole of what `setup()` reads off the object, and it
carries no attribute list — so `material.vertex_colors` alone decides, and a
material that sets it must be drawn with a geometry that has a `color`
attribute or the renderer panics naming it. Adding the flag to `SetupContext`
would make it part of the program cache key for every material, to model a
case (`vertexColors` on a geometry without colours) that is a consumer bug
either way.

Three's `vertexAlphas` branch — a four-component `color` attribute whose alpha
reaches `DiffuseColor.a` — is not ported. `vertexColor()` is declared `vec4`
as in three, and the three-component attribute is widened with an alpha of 1
by the same rule as `NodeBuilder.format()`.

The widening happens in the *vertex* stage, before the varying, so the
interpolated value is a `vec4` and the fragment stage reads it whole — three's
`VertexColorNode` is an `AttributeNode` declared `vec4`, and `webgpu_materials`'
grid helper (m13/m14) pins the shape. Widening after the varying would give the
same pixels, because a constant interpolates to itself, but a different varying
layout.

### `Loop()` as a value renders black, on purpose

`webgpu_materials`' last teapot sets `colorNode` to a `Loop()`. `LoopNode` is a
statement node: `generate()` writes the `for` into the flow and returns an
**empty snippet**. `setupDiffuseColor()` then does `vec4( colorNode )`, which
casts nothing, and three emits

```wgsl
	DiffuseColor = vec4<f32>(  );
```

— two spaces, a zero-initialised `vec4`, and the four texture taps the loop ran
are thrown away. The teapot is opaque black in three's own reference image.

**This port reproduces it bit for bit.** `Node::Cast` formats
`"{type}( {snippet} )"`, and with the `Loop` arm's empty snippet that is exactly
three's text. The loop body is still built, so its texture bindings are still in
the layout and its cost is still in the frame.

Not fixing it is the point: the graded frame contains that black teapot, and a
port that made the loop's value flow through would lose those pixels. Pinned by
`tests/scene_webgpu_materials.rs`'s
`a_loop_as_a_color_node_discards_its_result`, rather than left to the 0.1%
threshold, which one teapot out of seventeen would very nearly slip past.

### `triplanarTexture` takes textures, not texture nodes

Three's `triplanarTextures()` is handed texture *nodes* and reads `.value` back
off each one to rebuild a tap per axis. A `NodeRef` here is an opaque
`Rc<Node>` with no way back to the `Texture`, so `triplanar_texture()` takes
the maps themselves; `None` for the y or z map means "sample x", exactly as
three's `null` does. The generated WGSL is identical (m11/m12).

### `wgslFn`: what is parsed and what is not

`src/nodes/code.rs` ports `WGSLNodeFunction.js`: three's declaration regex as a
hand-written scanner, `wgslTypeLib` as far as the port's `Type` reaches, and
`getCode()`, which rebuilds `fn <name> ( <inputs> ) -> <out>` and then appends
the source's own block **verbatim** — the example page's six-tab indentation
and the whitespace a JS template literal leaves after the closing brace both
end up in the shader, and three's dump pins that.

Left out, because nothing on the ladder reaches it: a `void` return, `ptr<>`
parameters, three's GLSL sibling (`glslFn`), and `wgslFn` in the vertex stage.
A declared type the port does not model panics at setup; three silently
produces a shader that will not compile.

Two things about the arguments are worth knowing:

* a `texture_2d<f32>` or `sampler` parameter takes a texture *node* and is
  passed the binding, not a sample of it. Those arguments are therefore left
  out of `sources()`: counting one would promote it to a var and emit a
  `textureSample` nothing reads.
* one `texture( map )` node bound to both parameters gives `nodeUniform0` and
  `nodeUniform0_sampler`, which is how three's example writes it.

`includes` are emitted before their caller, depth first, so `someFn` can call
`desaturate` (m28).

### MRT adds no divergence class, and reproduces two quirks on purpose

The MRT fragment of `webgpu_postprocessing_bloom_selective` is the first shader
on the ladder that matches three's dump in full — no entry here. Two details of
that match are deliberate rather than incidental, and a tidier port would lose
them:

* **the struct's name changes with the shape.** A single-attachment fragment
  declares `struct OutputStruct { @location( 0 ) color: vec4<f32> }`; an MRT
  one declares `struct OutputType` with `m0`, `m1`, …. That is two different
  classes in three (`OutputStructNode` names its own type `OutputType`), not
  one type with a variable member count, and both names are in the dumps.
* **`OutputType` ends with a blank member line** — a `,` then a line holding
  one tab. `getStructMembers()` pushes `` `\t${ this.getBuiltins( 'output' ) }` ``
  as a final member for any output struct, and a fragment stage with no output
  builtins makes that the tab alone. Reproduced literally.

One thing that is *not* a divergence but is easy to read as one: with an MRT,
`Output` is analysed once where the ordinary path analyses it twice. The second
analysis exists because the basic path reaches the value through both `Output`
and `output.color`, which promotes it to a var; an MRT's `output` member reads
the property back instead, so the count is one and no var appears. Three gets
there by the same route — `getFragmentOutput` vs. `OutputStructNode` — and its
dump has no var either.

### `webgpu_postprocessing_anamorphic` adds one divergence

Four of its five modules match three's dump statement for statement: the
background (`m01`), the scene fragment (`m03`), the `rtt()` quad (`m05`) and
the streak (`m07`) — including the loop header
`for ( var i : i32 = i32( ( - nodeVar1 ) ); i < i32( nodeVar1 ); i ++ )`, which
is what `Loop( { start, end } )` with **node** bounds generates and what
`tsl::loop_range` was added for. The final `RenderPipeline` quad (`m17`) differs
only in the two orderings already listed above (struct blocks and helper `fn`
declaration order).

The vertex stage is where the port and three genuinely disagree:

* **`positionNode` runs before the instance matrix, not after.** Three's
  `NodeMaterial.setupPosition()` applies instancing first and *then*
  `positionLocal.assign( positionNode )`, so the page's bob is added to an
  already-instanced position; this port applies `positionNode` first (see the
  comment at `src/materials/node_material.rs`, `setup()`, which names the
  downstream consumer written against it). The two agree whenever the
  instance matrix is an affine map with no scale or rotation applied to the
  offset — and `webgpu_postprocessing_anamorphic`'s instance matrices are pure
  translations, so the graded frame is unaffected. A rung that instances with
  rotation *and* a `positionNode` will have to pick three's order.

### The MaterialX library (#142)

`src/nodes/materialx/` ports every export of `MaterialXNodes.js` except
`mx_frame`, which reads `frameId`, a node the port does not have. Three's
unreachable internal overloads (`mx_hash_int_0/3/4`,
`mx_cell_noise_float_0/3`, `mx_cell_noise_vec3_0/3`) are also not ported:
no export resolves to them. `tests/nodes_mx_library.rs` compares every
`mx_*` fn line for line with r186's dump of
`tests/fixtures/materialx_library/page.html`. It makes two concessions:

* **`mx_hsvtorgb` is compared by skeleton only.** Three's body reads `f`,
  `p`, `q` and `t` from vars it assigned in a *sibling* `If` branch, so its
  WGSL is wrong for hue sectors 2 to 5. The port assigns each value in the
  branch that reads it. The signature and every `if` / `else` / `for` /
  `return` line still match.
* **`uv()`'s varying name is normalised.** The port numbers `nodeVaryingN`
  from its own counter; three's page happens to make it `nodeVarying3`.

The library needed one change in the builder:

* **A same-type `Node::Cast` prints as its operand.** This is three's
  `ConvertNode` when no conversion is needed (`float( x )` on a float). It
  is still a node of its own, so wrapping a value in it counts that value
  once and keeps it inline. `mx_place2d` needs this to leave its `div` where
  three leaves it.

The `webgpu_tsl_raging_sea` rung, the library's graded consumer, needed four
more (`docs/webgpu_tsl_raging_sea-progress.md`):

* **A non-`int` loop bound is written `i32( … )`.** This is what
  `LoopNode`'s `.build( builder, 'int' )` does. `wgsl::convert` still has no
  same-length arm, so the loop header writes it.
* **An inlined `Fn()` block is built once per scope.** A second reader gets
  the result, not a second run of its statements. Three builds a stack once
  per stage. The result sits in the builder's `NodeCache` (§36).
* **A layout `fn` is emitted into each stage that calls it.** Each stage is
  its own module. The name is shared.
* **A varying the vertex stage has assigned to is written from that var.**
  In three `positionLocal` *is* the varying, so the fragment stage reads the
  value after `positionLocal.assign( positionNode )`. The port writes
  `varyings.positionLocal = positionLocal;` after the assignment instead of
  three's `varyings.positionLocal = ( varyings.positionLocal + … )` in
  place: the text differs, but the value the fragment reads is the same. A
  varying that was only read keeps its old form.

### Shadow filters add no new class

The VSM and point-light-alpha modules differ from three's dumps only in the
classes above. The hooks' API shapes, the missing `shadowSide` and the
silent `PCFSoftShadowMap` are listed in §32.5.

## 9. Blending, and the instanced-attribute path

Two pieces of shared renderer work that no rung 1–9 material exercises, built
for rung 13 (`webgpu_tsl_galaxy`), sdf-text, and any scene past ~1024 instances.

### 9.1 Blend state

`src/materials/blending.rs` is `WebGPUPipelineUtils`' `_getBlending()` /
`_getBlendFactor()` / `_getBlendOperation()`, with `constants.js`' blending
enums. The material carries Three's fields — `blending` (default
`NormalBlending`), `transparent`, `premultiplied_alpha`, `alpha_to_coverage`,
and the six `blendSrc` / `blendDst` / `blendEquation` (+`Alpha`) slots for
`CustomBlending`.

The gate is Three's, in `_getBlending()`:

```
blending !== NoBlending && ( blending !== NormalBlending || transparent )
```

so an opaque `NormalBlending` material gets no blend state at all — which is why
the rungs' generated pipelines are unchanged. `RenderState` carries
`Option<wgpu::BlendState>` and it is part of the pipeline cache key, so one
program can serve an opaque and a transparent draw.

The table, with `premultipliedAlpha: false` on the left (Three's default) and
`true` on the right, as `( colorSrc, colorDst, colorOp ) / ( alphaSrc, alphaDst,
alphaOp )`:

| blending | non-premultiplied | premultiplied |
|---|---|---|
| `No` | no blend state | no blend state |
| `Normal` | `(SrcAlpha, OneMinusSrcAlpha, Add)` / `(One, OneMinusSrcAlpha, Add)` | `(One, OneMinusSrcAlpha, Add)` / `(One, OneMinusSrcAlpha, Add)` |
| `Additive` | `(SrcAlpha, One, Add)` / `(One, One, Add)` | `(One, One, Add)` / `(One, One, Add)` |
| `Subtractive` | unsupported — Three logs an error and leaves the blend undefined | `(Zero, OneMinusSrc, Add)` / `(Zero, One, Add)` |
| `Multiply` | unsupported — same | `(Zero, Src, Add)` / `(Zero, SrcAlpha, Add)` |
| `Custom` | the material's own factors and equations, `blendSrcAlpha ?? blendSrc` etc. | same |

`blending.rs`' unit tests assert every row and every factor / equation mapping
against that source, so a future edit cannot drift from it silently.

`material.is_opaque()` is `NodeBuilder.isOpaque()`: `transparent === false &&
blending === NormalBlending && alphaToCoverage === false`. At r186 `alphaHash`
is **not** part of it (it is a separate discard). `setupDiffuseColor()` emits
`DiffuseColor.w = 1.0` only when that is true, so a transparent material's
per-fragment alpha now reaches the output and the transparent render list (drawn
after opaque, back to front — `reverse_painter_sort_stable`) shows it.

### 9.2 `range()` and `instanceMatrix` as instanced vertex attributes

`RangeNode.setup()` and `createInstanceMatrixNode()` both branch on
`uniformBufferSize <= builder.getUniformBufferLimit()`, the limit being
`device.limits.maxUniformBufferBindingSize` — 65536 in Chrome and under wgpu's
`Limits::default()`, so the port branches exactly where Three's dumps do:

| node | uniform-buffer size | branches at |
|---|---|---|
| `instanceMatrix` | `max( count, 1 ) * 16 * 4` | 1024 instances |
| `range( min, max )` | `count * 4 * 4` | 4096 instances |

Under the limit: a uniform buffer read as `buffer( array, type, count ).element(
instanceIndex )`, which is what rung 2 draws (1000 instances). Over it:

* the matrices become `new InstancedInterleavedBuffer( array, 16, 1 )`, read as
  four `instancedBufferAttribute( interleaved, 'vec4', 16, offset )` views at
  float offsets 0/4/8/12 and joined back with `mat4( … )` — one vertex buffer,
  `array_stride` 64, attribute offsets 0/16/32/48, `VertexStepMode::Instance`;
* a `range()` becomes one instanced `vec4` attribute, `array_stride` 16. Because
  the port reads it in the fragment stage, `AttributeNode.generate()`'s rule
  applies — an attribute read outside the vertex stage becomes `varying( this )`
  — so the whole `vec4` crosses through a generated varying rather than a
  flat `instanceIndex` lookup.

`Node::InstancedAttribute { buffer: Rc<InstanceBuffer>, offset, ty }` is the node.
**`Rc` identity is the buffer's identity everywhere**: the builder names
attributes by `( Rc::as_ptr( buffer ), offset )`, `BindingDesc::Buffer` carries
the source node's `id`, and the renderer caches one GPU buffer per id, uploaded
once. So two `range( 0, 1 )` calls are two buffers with two different random
fills, exactly as two `RangeNode`s are in three.js — a cache keyed on the
*values* (`min`, `max`, `count`) would collapse them and hand every instance the
first node's numbers, with no error anywhere.

Buffer identity is deliberately **not** in `cache_key`: the instance matrix's
node is made afresh by every `setup()` and the generated WGSL does not depend
on which one it was.

`NodeProgram::vertex_buffers()` is `WebGPUAttributeUtils.createShaderVertexBuffers()`:
the `@location`-ordered attributes grouped into layouts in first-use order, one
buffer per geometry attribute and one per `InstanceBuffer`. The renderer resolves
*both* bind groups and vertex buffers from the material's own `NodeProgram`
(memoised per material, `docs/scene-graph.md` "Program cache"), never from the
WGSL-keyed program cache, so two materials with identical shaders and different
buffers cannot alias.

Coverage: `tests/nodes_instanced_attributes.rs` pins each branch on both sides of
both limits and the two-`range()` rule; `tests/renderer_instanced.rs` draws 1000,
2000 and 5000 instances headless and counts pixels; `tests/nodes_range_buffers.rs`
pins rung 13's four buffers, fill order included.

### 9.3 A `range()`'s `min` / `max` are `Vector4`s, and they disagree about `w`

`RangeNode.setup()` widens each end to a `Vector4` by three different rules:

| value | `Vector4` |
|---|---|
| a scalar — `range( 0, 1 )` | `setScalar( v )`, i.e. `( v, v, v, v )` |
| a `Color` — `range( new Color( … ), … )` | `( r, g, b, 1 )` |
| any other vector — `range( vec3( -1 ), vec3( 1 ) )` | `( x, y, z \|\| 0, w \|\| 0 )` |

So a `vec3` range has `w` **0 at both ends**, not 1. The fourth draw per instance
is still consumed — the loop is `stride * count` long regardless — it just lands
on a constant. `BufferSource::Range` therefore carries `[f64; 4]` rather than a
`Color`; the `Color` spelling the port shipped at rung 2 forced `w = 1` and would
have shifted rung 13's whole random sequence had it survived.

`RangeNode.getNodeType()` is the value's own type, and the buffer is a `vec4`, so
the node ends in a `convert()` — which for a narrowing is `NodeBuilder.format()`,
i.e. a swizzle: `range( 0, 1 )` reads `….x` and `range( vec3( … ), … )` reads
`….xyz`. `tsl::instanced_range` returns the narrowed node, so callers do not
swizzle again.

## 10. `SpriteNodeMaterial` and the `setupPositionView` seam (rung 13)

`NodeMaterial.setup()` installs three entries on `builder.context` before either
stage is flowed:

```js
builder.context.setupNormal = () => subBuild( this.setupNormal( builder ), 'NORMAL', 'vec3' );
builder.context.setupPositionView = () => this.setupPositionView( builder );
builder.context.setupModelViewProjection = () => this.setupModelViewProjection( builder );
```

`positionView` and `modelViewProjection` are `Fn( … ).once()` accessors that read
the last two. The port mirrors `NORMAL_VALUE` / `with_material_normal` exactly:
`POSITION_VIEW_VALUE` holds the override for the duration of
`materials::setup()`, and `position_view()` / `model_view_projection()` come out
of one cache keyed on that value's `NodeRef::key()`, so two materials in one
process cannot inherit each other's node.

The base class' value is `modelViewMatrix.mul( positionLocal ).xyz` — a `vec3`.
`SpriteNodeMaterial.setupPositionView()` returns a **`vec4`**, which is why
`v_positionView` is declared `vec4<f32>` in this rung's shader and why
`cameraProjectionMatrix.mul( positionView )` needs no padding. Nothing in the
fragment stage reads it, so it is emitted as a `var<private>`, not a varying.

The sprite vertex shader itself (`SpriteNodeMaterial.js:110`), in full:

```js
const mvPosition = modelViewMatrix.mul( vec3( positionNode || 0 ) );
let scale = vec2( modelWorldMatrix[ 0 ].xyz.length(), modelWorldMatrix[ 1 ].xyz.length() );
if ( scaleNode !== null ) scale = scale.mul( vec2( scaleNode ) );
if ( camera.isPerspectiveCamera && sizeAttenuation === false ) scale = scale.mul( mvPosition.z.negate() );
let alignedPosition = positionGeometry.xy;                 // object.center is a Sprite field
alignedPosition = alignedPosition.mul( scale );
const rotation = float( rotationNode || materialRotation );
return vec4( mvPosition.xy.add( rotate( alignedPosition, rotation ) ), mvPosition.zw );
```

Three things fall out of it:

* **`sizeAttenuation` defaults to `true`**, and `true` is the branch that *omits*
  the `mvPosition.z.negate()` factor. The name reads backwards; the dump settles
  it.
* **`positionNode` is read twice** — once by `setupPosition()` as
  `positionLocal.assign( positionNode )`, once here — so it is always a
  `nodeVarN` temp, and the billboard is built around the *node's* value, not
  around `positionLocal` (which instancing has already transformed).
* **`materialRotation`** is a new object-group `f32` uniform
  (`SpriteMaterial.rotation`), landing at offset 96 in this rung's
  `objectStruct`, between `modelWorldMatrix` and the example's `size`.

`rotate()` is `RotateNode`'s `vec2` branch: `mat2( cos, sin, sin.negate(), cos
).mul( position )`, with `cos` and `sin` one node each used twice, so both become
temps. The `vec3`/`vec4` branch (three chained `mat4` rotations) is not ported.

`MaterialKind::Sprite` shares `Basic`'s fragment flow — `SpriteNodeMaterial`
leaves `lights` false, so `setupOutgoingLight()` is `diffuseColor.rgb`. What it
does change is `transparent`, which its constructor sets to `true`; that takes it
out of `isOpaque()`, so the `DiffuseColor.w = 1.0` line is absent and the
per-fragment alpha survives to `Output`.

### Divergences specific to this rung

Only the ones §8 already lists: generated name numbering, attribute `@location`
order (the four instance-matrix `vec4`s take 0–3 here, pushing `position` /
`normal` / `uv` to 4 / 5 / 9), `m[ 0u ]`, the absent `VERTEX_` temps, and
`var<private>` declaration order. Statement for statement the vertex and fragment
flows match `handoff/scouts/rung13/{vertex,fragment}-r186.wgsl`.

## 11. The compute stage (rung 12)

`webgpu_compute_points` is the first example whose work does not happen in a
render pass. Nothing about it is a new kind of node: `Fn().compute()` is the
same flow machinery pointed at a different entry-point template, and the
particle buffer is a `BufferSource` like any other. What is new is a third
stage, a buffer the shader writes, and a frame made of four submits.

### 11.1 `ComputeFlow` and `build_compute()`

`ComputeFlow` is the port of three's `ComputeNode`: a list of statements, the
number of invocations wanted, a workgroup size, an optional name, and an
optional `on_init` — a second `ComputeFlow` the renderer runs exactly once,
the first time it sees this one, which is three's `computeNode.onInit`.
`ComputeFlow::new( statements, count )` is `.compute( count )` with three's
default `[ 64 ]` workgroup; the other three are fields set afterwards.

`NodeBuilder::build_compute()` mirrors `build()`: analyze, generate, assemble.
Three things differ.

* **The entry point.** `@compute @workgroup_size( x, y, z )` over
  `@builtin( global_invocation_id ) globalId : vec3<u32>`, with
  `instanceIndex = globalId.x` assigned in the prologue. `IndexNode.generate()`
  picks the raw builtin in the vertex and compute stages, a flat varying in the
  fragment stage, and an attribute otherwise; this port does the same, and the
  fragment case matters — WGSL has no `instance_index` builtin in a fragment
  entry point at all, so the points material's fragment stage reads
  `nodeVarying0`, declared `@interpolate(flat, either)`.
* **The guard, built last.** `4688` workgroups of 64 is 300 032 invocations for
  300 000 particles, so the kernel opens with
  `if instanceIndex >= object.nodeUniformN { return; }`. Three builds that
  condition *after* the body, so its count uniform takes the last
  `nodeUniformN` rather than the first; this port builds it in the same order
  and prepends the line, so the numbering agrees with the dump.
* **Access.** `WGSLNodeBuilder.getNodeAccess()` returns `read_write` only in
  the compute stage. A `BufferSource::Storage` is therefore declared
  `var<storage, read_write>` in the kernels and `var<storage, read>` in the
  points material's vertex and fragment stages — from the same `StorageArray`,
  which is what lets the material read what the kernel wrote. wgpu enforces
  this at bind-group-layout creation, so a mistake here is a panic rather than
  wrong pixels, for once.

The array itself is runtime-sized — `value : array< vec2<f32> >`, with no
element count, inside a one-field struct, exactly as three emits it. The
element count lives in the dispatch and in the guard, not in the type.

### 11.2 Four submits, in three's order

`Renderer::compute()` creates **one** `GPUCommandEncoder`, opens one compute
pass, dispatches, ends it, and submits — one encoder and one `queue.submit()`
per call, which is what `Renderer.compute()` does in three. It is not batched
into the render's encoder, and the `onInit` flow recurses through the same
function, so it gets its own encoder and its own submit *before* the outer
one. A frame of this example is therefore, in order:

1. the `onInit` precompute submit (first frame only),
2. the update submit,
3. the scene render pass,
4. the output pass.

matching the four command encoders in the scout's `dump-r186.json`. The order
is load-bearing and nothing in the image can see it:
`tests/renderer_compute_points.rs::without_the_precompute_nothing_moves` is the
test that can.

### 11.3 What the image cannot grade

The graded frame is 400x250 and black except for a 2x2 block of lit pixels, so
Three's comparator passes it whether the simulation runs or the compute passes
never dispatch at all. The rung's gates are `tests/nodes_compute_wgsl.rs`,
which diffs both generated kernels against `docs/rung12/*.compute.wgsl`
(three.js r186's own output) whole-file, and
`tests/renderer_compute_points.rs`, which reads the storage buffers back and
checks 300 000 particles against the same arithmetic on the CPU. See
`docs/rung12-progress.md`.

### Divergences specific to this rung

`enable subgroups;`, the `@builtin( subgroup_size )` parameter and the
one-binding-not-two storage layout, all three in §8, plus the generated-name
numbering §8 already lists. Statement for statement both kernels match
`docs/rung12/precompute_velocity.compute.wgsl` and
`docs/rung12/update_particles.compute.wgsl`.

## 12. The fat line (`webgpu_lines_fat`)

A fat line is not a line: `LineSegments2 extends Mesh`, and every segment is one
instance of a fixed eight-vertex quad that the vertex shader expands into a
screen-space ribbon. `WebGPUUtils.getPrimitiveTopology()` reads `object.isLine`,
which a `LineSegments2` never sets, so it draws `triangle-list` like any other
mesh. Two halves, in two places, exactly as three.js splits them:

* `src/materials/line2.rs` — `Line2NodeMaterial`, which three.js ships in
  **core** (`src/materials/nodes/`). `mvpLine`, `trimSegmentAlpha`, `alphaLine`.
* `src/addons/lines.rs` — `LineSegmentsGeometry`, `LineGeometry`,
  `LineSegments2`, `Line2`, which three.js ships in `examples/jsm/lines/`.

### 12.1 `setupPosition` and the round trip that must not be simplified

`Line2NodeMaterial` overrides `setupPosition()`, and what it puts back into
`positionLocal` is the *clip-space* result pushed all the way back down:

```js
const localPosition = modelWorldMatrixInverse
    .mul( cameraWorldMatrix ).mul( cameraProjectionMatrixInverse ).mul( mvpLine );
positionLocal.assign( localPosition.xyz.div( localPosition.w ) );
```

The ordinary MVP tail then re-does the transform the material just undid. That
is not an identity in `f32`, and it is what lets the fat line reuse
`modelViewProjection`, `positionView` and everything downstream of them without
a second seam. Three's dump still shows `v_positionView` and
`v_modelViewProjection` computed after it, and so does the port's. Do not
"optimise" the round trip away; the picture would move.

Three new uniforms fall out of it, all ported in the first sitting:
`cameraProjectionMatrixInverse`, `modelWorldMatrixInverse` and
`materialLineWidth`, plus `viewport()` and `screenDPR()`, which `mvpLine` reads
to turn a pixel width into clip space.

`viewport` is the **pass'** rectangle, not the canvas'. The example's 125-high
inset therefore draws the same 5-pixel line four times wider in clip space than
the 500-high main frame does, and the inset looks like a zoom of the main view
even though both cameras sit at the same place. Getting `viewport()` from the
canvas instead would pass the main frame and quietly thin the inset.

### 12.2 `instanceStart` / `instanceEnd`: one buffer, two views

`LineSegmentsGeometry.setPositions()` wraps the array in
`InstancedInterleavedBuffer( array, 6, 1 )` and takes two
`InterleavedBufferAttribute` views at float offsets 0 and 3. That is **one**
vertex buffer of stride 24 with two attributes at byte offsets 0 and 12 — not
two buffers of stride 12 reading alternate halves. Both feed the shader the same
numbers, so the image cannot tell them apart; `tests/nodes_line2_layout.rs`
asserts the layout instead.

The port carries the pairs on the object, not on the geometry:
`SetupContext::line_segments` is an `Option<LineSegmentsAttributes>` holding
`Rc<Vec<f32>>` arrays, hashed by `Rc` pointer, sitting next to the existing
`morph: Option<MorphEntry>`. `crate::nodes::tsl` gained the split that makes the
sharing work — `instanced_data_buffer( data, item_size )` mints the
`Rc<InstanceBuffer>` and `instanced_buffer_attribute( buffer, offset, ty )` takes
a view of it, because `vertex_buffers()` groups by `Rc::as_ptr`, and the old
single call would have minted a fresh buffer per view.

This is option (a) of the plan. Option (b) — real interleaved instanced
attributes on `BufferGeometry`, which is the end state and lets the material
carry no geometry knowledge at all — is a filed follow-up, deliberately not done
on this rung; `docs/webgpu_lines_fat-progress.md` weighs the two.

### 12.3 `if_else_if` nests, and split assignment

Two shapes the dump forced:

* **`ElseIf` is `Else( () => If( … ) )`.** `StackNode.ElseIf()` is sugar for a
  nested `if`/`else`, so the generated WGSL is `if ( a ) { … } else { if ( b ) {
  … } }`, not `else if`. `mvpLine` uses it twice (the near-plane trim and the
  endcaps), and `if_else_if()` in `tsl.rs` generates the nested form.
* **`needsSplitAssign`.** WGSL has no swizzle assignment, so
  `DiffuseColor.rgb.mulAssign( instanceColor )` cannot be written as one
  statement. `AssignNode.generate()` detects the case, emits a temp var for the
  value and then one assignment per component. The port's
  `split_assign_target()` in `src/nodes/builder.rs` does the same. It is a
  shared-path change, so the gate is the usual one: `dump_wgsl` against `main`
  has **0 removals** — every pre-existing material generates the same bytes.

`AssignNode.generate()` also generates the **target** before the value, which is
what puts `nodeVar0 = clipEnd` ahead of `nodeVar1 = clipStart` in the dump; the
port matches it.

### 12.4 `alphaLine`, and `discard` that is not `setupDiscard`

The quad runs `uv.y` from -2 to 2 with the segment between -1 and 1, so
`abs( uv.y ) > 1` is inside one of the two round caps, and the cap is cut to a
circle:

```js
If( uv.y.abs().greaterThan( 1.0 ), () => { … len2.greaterThan( 1.0 ).discard(); } );
```

That is a plain `If( cond ) { Discard }`. The port's `discard_if()` is
`setupDiscard`'s form, `If( cond.not(), … )`, and using it here would emit a
stray `!` and keep exactly the fragments three throws away. `alpha_line()` uses
`if_then( …, vec![ discard() ] )` instead.

With `alphaToCoverage` the same circle is antialiased by `fwidth` rather than
discarded. Three also requires `renderer.currentSamples > 0`; the port folds
that into the material flag, because a material with `alphaToCoverage` on an
unsampled target is not a case any example makes. `dump_wgsl`'s
`line2_alpha_to_coverage` section keeps that branch honest even though the
graded frame does not take it.

### 12.5 Not ported

`_useDash` (the `instanceDistance*` attributes, `lineDistance`, `dashSize` /
`gapSize` and the `mod`-discard) and `_useWorldUnits` (`closestLineToLine` and
the world-space ribbon). Both are off the graded frame — the example sets
`dashed: false` and leaves world units at their default — and both want a node
shape the port does not have yet (a `varyingProperty` assigned in the vertex
stage before it is read). `LineSegments2.computeLineDistances()` and `raycast()`
are not ported either.

### Divergences specific to this rung

All from §8: generated-name numbering (the port's `nodeAttribute0…3` against
three's `instanceStart` / `instanceEnd` / `instanceColorStart` /
`instanceColorEnd`, and `nodeVarying0…3` against three's `nodeVarying4…7`),
uniform-struct member order (the same six render members at 288 bytes and the
same five object members at 160, at different offsets), and the absent `VERTEX_`
sub-build temps. Plus the one that is *not* cosmetic and is listed above: no
`DiffuseColor.w = 1.0`, because `NoBlending` makes `isOpaque()` false.
Statement for statement the two stages match
`scouts/scouts/webgpu_lines_fat/dump/m00_vertex_vertex.wgsl` and
`m01_fragment_fragment.wgsl`.

## 13. PMREM (`webgpu_pmrem_cubemap`, `webgpu_pmrem_test`, `webgpu_furnace_test`, `webgpu_pmrem_scene`)

`PMREMGenerator` (`src/renderer/pmrem.rs`), the read side
(`src/nodes/pmrem_utils.rs`, `src/nodes/pmrem_node.rs`) and `EnvironmentNode`
(`src/materials/environment.rs`), following
`src/renderers/common/extras/PMREMGenerator.js` as of three.js 2f80402
(#34585), which replaced r186's cubeUV atlas with a mipmapped cube, and
b745e6c (#34645), which simplified `roughnessToMip` to
`maxLod * r * ( 2 - r )` on a clamped `r`. The port moved with it in #146 and
the vendor pin moved to 5f610f5; the atlas, its `_sizeLods` planes, the
ping-pong target and `textureCubeUV` are gone.

**The target.** A PMREM is a `HalfFloatType` cube with
`LinearMipmapLinearFilter`, `max( 256, floorPowerOfTwo( size ) )` wide and
`maxLod + 1` levels deep, `maxLod = log2( size ) - 3` — six levels at 256
(`CubeTexture::pmrem_render_target`, `pmrem::allocate_target`). `fromCubemap`
sizes it from the cube's face width (256 for an empty cube),
`fromEquirectangular` from a quarter of the map's width, `fromScene` at 256;
`PmremSource` stands in for the `texture.mapping` test. The source is copied
(`PMREM_cubemap` or `PMREM_equirect`) or captured into a second, full-chain
cube whose mips are then generated.

**The levels.** `_applyPMREM` fills level `lod` with roughness
`lodToRoughness( lod, maxLod ) = 1 - sqrt( 1 - lod / maxLod )`. The last
`INTEGRATION_LEVELS = 3` levels are `PMREM_integration`: a brute-force sum over
three faces of the source's 16² level (`sourceLod = log2( size / 16 )`, an
`int` loop bound of 16). The others are `PMREM_ggx`: `GGX_SAMPLES = 256` VNDF
importance samples, each read at `max( log2( alpha2 * invQ ) + lodBias, 0 )`
with `lodBias = log2( size ) + 0.5 * log2( 6 / ( 256 r^4 ) ) + 0.5`, and a
straight read of level 0 below roughness 0.001. `tests/pmrem.rs` holds the
level ladder (roughness, material, `lodBias` / `sourceLod`) for 256, 512 and
1024 against values printed by node from three's own class, and
`roughnessToMip` at eight points.

**The faces.** `_renderCube` draws a 5-unit `BoxGeometry` with `BackSide`, no
blending and no depth, through a `CubeCamera( 1, 10 )` whose `fov` is −90
(which flips both screen axes) and whose face table is WebGPU's
(`cube_render_target::FACES`, shared with `CubeRenderTarget`). `fromScene`
captures the scene itself through the same table with `near = 0.1`,
`far = 100`, `autoClear` forced on and `scene.background` set to the clear
colour for the capture when the scene has none; the solid-colour
`BackgroundBox` arm of r186 is gone upstream and here. A non-zero `sigma` —
every `RoomEnvironment` page passes 0.04 — blurs source → PMREM level 0 →
source level 0 with `sphericalGaussianBlur` at `min( sigma, PI ) / sqrt( 2 )`
(`BLUR_SAMPLES = 20`, `GOLDEN_ANGLE = 2.399963229728653`) before the source's
mips are generated.

**The read.** `pmremTexture( env, uv, level )` is
`cubeTexture( env ).sample( materialEnvRotation * uv ).level(
roughnessToMip( level, maxLod ) ).rgb` (`PmremHandle::sample`). The r186 read
negated `y`; the cube read negates `x` like every other cube sample. The
background takes the PMREM only at `backgroundBlurriness > 0` or for an
`isPMREMTexture` — an equirectangular background at blurriness 0 goes through
`CubeMapNode`, which is why `webgpu_deferred` now uses
`cube_render_target::from_equirectangular_texture` for its background.

**The shaders.** Every PMREM program is generated by the node system and
matches three's dump of `webgpu_pmrem_test` at 5f610f5 statement for
statement, up to §8's classes and the divergences below: `PMREM_equirect`
(`m01`), `PMREM_ggx` (`m04`), `PMREM_integration` (`m06`), the background
(`m08`) and the lit sphere (`m10`). `dump_wgsl` prints `pmrem_cubemap`,
`pmrem_equirect`, `pmrem_ggx`, `pmrem_integration`, `pmrem_blur` and the
examples' own materials.

**The gates.** `tests/pmrem.rs` (no GPU) is above. `tests/pmrem_scene.rs`
captures a solid-colour scene with sigma 0 and 0.04 and requires every face of
every level to stay that colour within 1% (it is within 0.06% and 0.22%): a
constant convolved with a normalised kernel is the constant, so a lost energy
term shows up there with no BSDF in the way. `tests/pmrem_equirect.rs` holds
`spot1Lux.hdr`'s one bright texel on the flipped row and requires it to light
exactly one face of level 0 and something on every level. Those run on
environments a permuted or rolled face cannot fail, so `assert_face_tiles` in
`tests/e2e/main.rs` reads each layer of `webgpu_pmrem_scene`'s PMREM back:
layer *i* must be `images[ i ]` upright (the −90° `fov` table is exactly the
inverse of the `vec3( -d.x, d.yz )` lookup; the test's doc comment works it
through) and must be the best of all 6 images × 8 dihedral orientations by
about 20× or more, and its centre must be the colour of the sphere that face's
camera looks at.

### Divergences specific to this rung

* **Each face is drawn into a 2-D target and copied into the cube.** Three
  renders straight into a layer and mip of the cube render target
  (`setRenderTarget( target, face, lod )`). The renderer has no layered
  attachment, so `render_faces` draws each face into a half-float
  `RenderTarget` of `size >> lod` and `copy_to_cube_layer` copies it into
  ( layer, mip ). A copy of an equally sized half-float texture is exact.
* **Materials bake their texture; nothing is repointed.** Three keeps one GGX,
  one integration and one blur material and repoints `envMap.value` between
  targets. A texture node here holds its texture, so the GGX and integration
  materials are built against the source target and rebuilt only when it is
  reallocated, and the blur has two materials, one per direction.
* **No dead `reflectVector` lines.** Three's `cubeTexture( envMap )` in the GGX
  and integration fragments starts from its default uv, so `m04` and `m06`
  compute `reflectVector` / `normalView` and bind uniforms that nothing reads.
  The port passes the direction it samples along and emits neither.
* **Two `let`s are asked for by hand.** Three's `d` in `PMREM_integration`
  and the four normalised taps of `PMREM_equirect` come out as `let`s because
  of how its builder caches them; the port's reuse rule would var them, so
  they are `to_const` explicitly.
* **`int` uniforms are written as `i32` bits.** `uniform( 16, 'int' )` is the
  first `int` value uniform on the ladder; it rides `UniformSource::Value`
  like every baked value, and `programs.rs` writes it as an integer next to
  the existing `u32` case. Written as an `f32` it read back as about 10⁹ and
  the loop hung the device.
* **Upstream changes past 2f80402 that are not ported here.** 92b71a5 drops
  `materialEnvRotation` from `CubeTextureNode` (the port's cube background
  still multiplies by it, the identity, so only the WGSL differs), 43feb74
  emits `let` for cached temporaries where the port emits `var`, and 2d3ca24
  (shared dielectric scattering) and 18e109a (the EON diffuse option) reshape
  the lit sphere's `m10` without changing its arithmetic at the defaults.
  None of them moves a pixel on the ladder.
* **Three's `PI` literal, not `f64::consts::PI`.** `PMREMUtils.js` writes
  `3.14159265359`, one digit short of the constant, and the difference is
  visible in the WGSL. Reproduced literally, with an `#[allow]` for clippy.
* **`updateBefore` became `PmremEnvironment::update`.** In three a `PMREMNode`
  carries `NodeUpdateType.RENDER` and builds the PMREM from inside the node,
  during the render. A node here is an immutable `Rc` graph with no
  back-reference to the renderer, and `Renderer` methods take `&mut self`, so
  the trigger moved out: the application calls
  `PmremEnvironment::update( &mut renderer )` before it renders. It is
  idempotent, and since 2f80402 the PMREM cube is allocated up front (its size
  is known from the source), so the `maxLod` uniform the read needs is set
  before anything samples it. A `PmremEnvironment` built from a scene has no
  source and builds at construction, so its `update()` is free.
* **`flipY` is a CPU row reversal, not two render passes.** `HDRLoader` sets
  `texData.flipY = true`, and three's WebGPU backend honours it for a
  buffer-sourced texture with `WebGPUTextureUtils._flipY()`: two extra render
  passes that bounce the source through a scratch texture. `upload_texture_2d`
  reverses the rows in the staging copy instead. A flip is an exact texel
  permutation, so the results are bit-identical; `tests/pmrem_equirect.rs`
  holds it with one lit texel in a black field that has to come back at row
  `512 - 1 - 213 = 298`.
* **`scene.background = <a PMREM texture>` is a `Background::Pmrem` variant.**
  Upstream the background is the PMREM's texture, flagged `isPMREMTexture`,
  which `NodeManager.updateBackground()` turns into `pmremTexture( background )`
  and `Background.update()` wraps in a node context supplying `getUV`
  (`backgroundRotation.mul( normalWorldGeometry )`) and `getTextureLevel`
  (`backgroundBlurriness`). The variant carries a `PmremHandle` — which is
  what the `maxLod` uniform travels on — and the renderer builds the same
  graph with the two accessors passed as arguments
  (`materials::background_pmrem_color_node`).
* **`fromScene` takes the renderer *and* the scene.** `PMREMGenerator` does not
  hold a renderer in this port, and `fromScene` assigns `scene.background` for
  the capture when there is none and puts it back afterwards, so
  `from_scene( &mut renderer, &mut scene, … )` does the same to the same field.
  `tests/pmrem_scene.rs` asserts the restore.

## 14. The previous frame (`webgpu_postprocessing_difference`)

Three builder rules this rung pinned. None of them is a divergence — each one
moves the port onto three.js's behaviour — but each was invisible until a
shader needed it.

* **`dot` builds its operands at the *input* type.**
  `MathNode.generate()`'s generic branch builds every operand at the node's
  input type — the widest of the operands — and only `dot` has a result type
  narrower than that. `luminance( vec4 )` is the case that matters: the `vec3`
  coefficients widen to `vec4<f32>( vec3<f32>( 0.2126, 0.7152, 0.0722 ), 1.0 )`
  and the alpha difference is weighted 1.0 rather than silently dropped.
  `tests/nodes_dot_widening.rs`.
* **An inlined `Fn()` call is transparent to `analyze()`.**
  `ShaderCallNodeInternal.build()` in the analyze stage is
  `outputNode.build( builder, output )` — it neither counts itself nor stops
  the walk — so two call sites sharing one memoised body count *the body*
  twice and it becomes a var. The port used to count the call node and early
  out, which inlined the body once per use. `saturation()` read as a vec3 and
  again for its `.w` is this rung's case; `webgpu_rtt`'s `hue( saturation( … ) )`
  is the pre-existing one, and its quad fragment now hoists
  `max( mix( … ) )` into a var exactly as three does. It is the only
  `dump_wgsl` section this rung moved.
* **A swizzle past the end of its source expands the source.**
  `SplitNode.generate()` builds its input at a type long enough for the
  components asked for (`getVectorLength()`), so `renderOutput()` taking the
  alpha of a `vec3` output node emits `vec4<f32>( nodeVar2, 1.0 ).w`. The port
  emitted `nodeVar2.w`, which is not WGSL.

### Divergences specific to this rung

* **`toggleTexture()` swaps GPU textures, not `Texture` objects.** A `NodeRef`
  is immutable and holds its texture handle for good, so the pair alternates
  behind two fixed handles (`Texture::swap_gpu`) and every bind group,
  pipeline and cache key keyed on them stays valid. See
  `docs/postprocessing.md`, "The previous frame".
* The scene fragment has no divergence left. It used to fold the fog's
  colour, near and far in as constants (the old §8 entry); since `scene.fog`
  (§28) the page's `new THREE.Fog( 0x0487e2, 7, 25 )` is ported as written,
  and the fog statement, uniform names included, is three's r186 `m02` line
  for line: `nodeVar1 = vec4<f32>( mix( Output.xyz, render.nodeUniform4,
  smoothstep( render.nodeUniform5, render.nodeUniform6, ( - v_positionView.z )
  ) ), Output.w );`.

## 15. A context hook on the material output (`webgpu_postprocessing_direct`)

`builder.context.getOutput( materialOutputNode, builder )` is the one seam
`DirectRenderPipeline` uses, and it is inside `NodeMaterial.setup()` — the
function every material in the crate goes through. The port's shape:

* [`OutputContext`](crate::materials::OutputContext) is a field of
  `SetupContext`, so it is part of the program cache key by construction
  rather than by remembering to hash it.
* `MaterialFlow::output_assign` carries the hook's *own*
  `output.assign( materialOutputNode )`, which is why a direct-pipeline
  fragment shader assigns the `Output` property twice in a row. That is
  three's output, not a port artefact.
* The gate for a change on this path is `dump_wgsl`: 244 sections before, 250
  after (the rung's own `direct_scene` / `direct_background`), **zero changed**.
  A material with `output: None` generates the byte-identical shader it
  generated before.

### Divergences specific to this rung

* **The hook is chosen on the renderer, not inside the closure.** three.js's
  closure tests `renderer.isOutputTarget` / `getRenderTarget()` per material;
  the port filters once in `Renderer::render()` — the hook travels only when
  the render goes to the canvas — and passes `output: None` from the shadow
  passes. Same materials end up hooked.
* **The scene fragment's divergences are the existing §8 ones**: named
  lighting temporaries, hoisted accumulator zeros and the inlined
  `faceDirection`, plus uniform renumbering. The tail from the doubled
  `Output =` through `sRGBTransferOETF` is statement for statement three's.
* **The background quad** matches `m00` / `m01` statement for statement; what
  differs is uniform order inside the two structs, the `// codes` order with
  `fn0` / `fn1` swapped, and the order of two `var<private>` declarations —
  all §8 entries already.

## 16. `webgpu_postprocessing_bloom` — the glTF scene under the bloom

This rung adds no node type. `BloomNode`, `mrt()` and the pass plumbing all
landed with `webgpu_postprocessing_bloom_selective`; what is new is the
*input*, a real glTF scene, and it turned up exactly one gap in the node
system and one in the renderer.

**`COLOR_0` at its declared item size.** `vertexColor()` built
`vec4( attribute( 'color', 'vec3' ), 1.0 )` unconditionally. Every one of
`PrimaryIonDrive.glb`'s six primitives carries a four-component `COLOR_0`, and
three.js reads the attribute whole: `m00_vertex_vertex_constant1` declares
`color : vec4<f32>` at `@location( 0 )` and assigns it straight to the varying.
`vertex_color( item_size )` now picks between a widening and a whole-read
accessor, and `SetupContext.vertex_color_size` carries the item size into the
program cache key, because it changes the program's shape. The port's `m00`
signature is three's, attribute for attribute and location for location.

**A full-screen quad is never multisampled.** See `docs/postprocessing.md`;
this is a renderer fact rather than a node one, but it is the whole of this
rung's image.

### Divergences specific to this rung

None new. The two scene materials (`constant1`, `HoloFillDark`) are
`MeshStandardMaterial`s, so their dumps differ from `m00`/`m01`/`m02` in
exactly the classes §8 already lists for `webgpu_lights_physical` and
`webgpu_skinning` — generated names, render-struct member order, builtins
before varyings, named lighting temps, hoisted accumulator zeros, the inlined
`faceDirection` and the `VERTEX_` sub-build. `m04` (the single-texture high
pass) and `m13` (the `RenderPipeline` quad under `ReinhardToneMapping`) match
the selective rung's `bloom_high_pass` and `bloom_render_pipeline_quad`
line for line apart from declaration order.

One thing is missing rather than divergent: **a loaded material has no name.**
`Material.name` is a `&'static str` here, so `GLTFLoader` cannot copy
`materialDef.name` onto it and three's `constant1` / `HoloFillDark` module
names have no counterpart. Nothing generated reads the name — it is not in the
WGSL, the cache key or the bindings — so the dump sections pick the materials
out by the mesh they sit on instead.

## 17. Environment cube maps without the node system (`webgpu_materials_envmaps`, `webgpu_materials_cubemap_mipmaps`)

Two rungs that add no divergence class, and the reason is worth writing down:
neither page reaches the node system at all.

`webgpu_materials_envmaps` is graded on its *first* frame, which is its GUI
defaults — `Type: 'Cube'`, `Refraction: false` — so the frame is a
`CubeTexture` background and one `MeshBasicMaterial` sphere on the
`CubeMapNode` reflection path. `webgpu_materials_cubemap_mipmaps` is two
`MeshBasicMaterial` spheres on that same path. The vertex and fragment modules
three.js dumps for all three of those spheres (`m03` / `m04` of the one,
`m00` / `m01` of the other) are byte-for-byte identical to each other and to
what `examples/dump_wgsl.rs`' `basic_envmap` has printed since rung 3;
`webgpu_materials_envmaps`' background matches `background_cube`. Everything
these rungs added is on the upload side.

**`CubeRefractionMapping` and `EquirectangularReflectionMapping` are not
ported.** `Mapping::CubeRefraction` exists as a constant and nothing reads it:
`setupEnvironment()` would have to pick `refractVector()` over
`reflectVector()` and thread `material.refractionRatio`, and an equirect env
map would need `EquirectUVNode` and a `Texture` rather than a `CubeTexture` in
`material.env_map`. Both are only reachable by moving the page's GUI, which the
graded frame never does.

### A three.js mip-count quirk, reproduced on purpose

`CubeTexture::mip_level_count()` is `mipmaps.len() + 1` when the levels were
supplied by hand. That `+ 1` is not arithmetic the port chose: three.js'
`Textures.getMipLevels()` returns `texture.mipmaps.length` for *every* texture,
which is right for a 2D texture (whose `mipmaps` array holds level 0 too) and
one short for an uncompressed cube (whose `mipmaps` array holds the mips only,
level 0 living in `images`). Rather than fix `getMipLevels()`, three.js
corrects it at the call site:

```js
// TODO: Uniformly handle mipmap definitions
if ( texture.isCubeTexture && texture.mipmaps.length > 0 ) options.levels ++;
```

The port carries the same shape and the same comment, because the count is
observable: `webgpu_materials_cubemap_mipmaps`' 256² cube with eight
hand-authored mips has to be a nine-level GPU texture, which is what three's
own texture descriptor says, and an eight-level one would put the sampler's
`lodMaxClamp` a level short and drift the far side of the sphere.

`needsMipmaps()` comes with it: `generateMipmaps === true || mipmaps.length > 0`,
so a texture with `generateMipmaps = false` and hand-supplied levels is still
mipmapped — and generation is skipped only because
`Textures.updateTexture()` guards it with `texture.mipmaps.length === 0`, not
because `generateMipmaps` is false.

## 18. `webgpu_postprocessing_bloom_emissive` — the emissive attachment

The page draws the scene once into two attachments and blooms only the second,
which makes it the smallest statement of what an MRT is for:

```js
const mrtNode = mrt( { output: output, emissive: vec4( emissive, output.a ) } );
mrtNode.setBlendMode( 'emissive', new THREE.BlendMode( THREE.NormalBlending ) );
scenePass.setMRT( mrtNode );
scenePass.getTexture( 'emissive' ).type = THREE.UnsignedByteType;
```

**`emissive` is the `EmissiveColor` var, not a node of its own.** `m10`'s tail
is `output.m0 = Output; output.m1 = vec4( EmissiveColor, Output.w )`, and the
skybox material — `m04`, drawn into the same two attachments — *declares*
`EmissiveColor` and never assigns it, so attachment 1 gets WGSL's
zero-initialised `vec3` for every background pixel. Nothing special marks the
background; the sky does not bloom because a `MeshBasicNodeMaterial` has no
emissive term to write.

**A colour target per attachment.** `emissiveTexture.type = UnsignedByteType`
makes attachment 1 `rgba8unorm` beside attachment 0's `rgba16float`, and
`setBlendMode` gives it a blend state where attachment 0 has none —
`_getBlending()` reads an MRT attachment's blend mode whatever
`material.transparent` says. `RenderState` grew
`extra_color_targets: [Option<ExtraColorTarget>; 3]`, a format and a blend
state each, and they are part of the pipeline cache key because they are part
of the pipeline.

**`materialAO`.** `MaterialNode.AO` is `tex.r.sub( 1 ).mul( aoMapIntensity )
.add( 1 )` assigned to the `AmbientOcclusion` *property*, written by
`setupAmbientOcclusion()` right after `DiffuseColor`; the `AONode` that
`setupLightsNode()` appends then does `ambientOcclusion.mulAssign(
AmbientOcclusion )`. The `ambientOcclusion` var's `float( 1 )` initialiser is
emitted at its first read, which with an `aoMap` is that `mulAssign` — so
`PhysicalLightingModel::ambient_occlusion()` takes a `has_ao_node` flag and
skips its own declaration rather than emitting a second `= 1.0`.

`aoMap` reads `uv` here where three reads `uv1`: the dumped vertex shader has a
single uv varying and `DamagedHelmet.gltf` has only `TEXCOORD_0`, so the two
are the same attribute. A `TEXCOORD_n, n > 0` asset would need the loader work
the `GLTFLoader` scout note lists as item 6.

### Divergences specific to this rung

**The equirectangular → cube conversion is a copy, not a layered attachment.**
`CubeRenderTarget.fromEquirectangularTexture` renders the `BoxGeometry( 5, 5,
5 )` six times, once per array layer of the cube texture. This renderer has no
layered colour attachment, so `src/renderer/cube_render_target.rs` draws each
face into a plain 2-D render target of the same size and format and then
`copy_texture_to_texture`s it into its layer. Same format, same extent, no
sampling — the texels are three's — but the command buffer is a draw plus a
copy where three's is a draw. `m02`, the conversion's fragment module, matches
three's line for line.

**`scene.environment` has no field yet.** The page's one line becomes a
`PmremEnvironment` and a traversal that puts its handle on each loaded
material. The generated WGSL is the same, because `EnvironmentNode` is reached
through the material either way.

**A loaded material still has no name** (§16): `Material_MR` in three's module
names has no counterpart, which is why `examples/dump_wgsl.rs` builds the
helmet material by hand to diff `m09`/`m10`.

## 19. A uniform that is read per object (`webgpu_instance_uniform`)

Twelve teapots over a `GridHelper`, sharing **one** `MeshBasicNodeMaterial`
whose `colorNode` and `emissiveNode` are built from the same custom node:

```js
class InstanceUniformNode extends THREE.Node {
    constructor() {
        super( 'vec3' );
        this.updateType = THREE.NodeUpdateType.OBJECT;
        this.uniformNode = uniform( new THREE.Color() );
    }
    update( frame ) { this.uniformNode.value.copy( frame.object.color ); }
    setup() { return this.uniformNode; }
}
```

The graph has exactly one uniform node. What makes the twelve teapots twelve
colours is `updateType = OBJECT`: three's `Bindings.updateBindings()` calls
`nodeFrame.updateNode()` for the render object whose object-group buffer it is
about to fill, so `uniformNode.value` is rewritten between the draws and the
program, the pipeline and the bind-group layout are shared.

### What the port has

The object group is already per render object (`UpdateType::Object`), and
`UniformSource::Settable` is already read at the moment the bytes are written
rather than at build time. The only missing piece was *who* gets to write the
value, so `UniformSource::ObjectUpdate` carries the callback and
`UniformContext` carries `frame.object`:

| three.js | three-rs |
|---|---|
| `Node.updateType = NodeUpdateType.OBJECT` + `uniform()` | [`tsl::uniform_object( ty, \|object\| … )`](../src/nodes/tsl.rs) |
| `update( frame ) { … frame.object … }` | the callback, run from `UniformContext::bytes()` |
| `frame.object` | `UniformContext::object`, set from `Renderable::object` |

The callback runs once per draw, inside the same window three runs `update()`
in, and it is identity-compared and identity-hashed exactly as `SettableValue`
is: a value that moves between draws must never reach a cache key, and two
callbacks spelled alike are still two uniforms.

### `mesh.color` has nowhere to live

The page hangs an ad-hoc `.color` on each `Mesh`. `Object3D` is a struct here,
so there is no such property and adding one for a single example would be API
invented for a page rather than ported from three. Instead the callback
receives the `Object3D` and the *application* decides what to answer from —
`examples/webgpu_instance_uniform.rs` keys a `HashMap` on `Object3D.id`. That
is the same graph, the same single uniform and the same twelve values; only the
storage moved from the object to the closure.

### One material, twelve materials

Three's page passes one `Material` object to all twelve `Mesh`es, so
`RenderObjects` builds two programs (the teapot material and the grid) plus the
output pass. A `MeshBasicNodeMaterial` is a **value** here and `Material.clone()`
gets a fresh `MaterialId` (`src/materials/mod.rs`), so each mesh owns its own
material and the node builder runs fourteen times. All twelve teapot runs
generate the same WGSL, so the program cache holds three entries and the
pipeline cache three — the GPU sees what three's does. The divergence is
twelve first-frame `NodeBuilder::build()` calls and nothing at all on a steady
frame; `tests/e2e/main.rs::webgpu_instance_uniform` pins the numbers (14 built,
3 resident, 3 pipelines) so that a future change to material identity shows up
here rather than as a frame-time regression.

### `emissiveNode` on an unlit material

`NodeMaterial.setupLighting()`'s EMISSIVE tail runs for any material with an
`emissiveNode`, lit or not — `MeshBasicMaterial` has no `emissive` colour, so
the node is the only way in. `setup_diffuse_color()` is untouched; the addition
is two statements at the end of the unlit branch of
`materials::node_material::setup_inner()`:

```wgsl
EmissiveColor = ( vec4<f32>( object.nodeUniform0, 1.0 ) * nodeVar1 ).xyz;
nodeVar2 = max( vec4<f32>( ( DiffuseColor.xyz + EmissiveColor ), DiffuseColor.w ), vec4<f32>( 0.0 ) );
```

### `cubeTexture( map )` with no uv

`CubeTextureNode.getDefaultUV()` is `reflectVector` for a
`CubeReflectionMapping`, and `setupUV()` then multiplies by `materialEnvRotation`
(a `mat4`, the identity unless the material or the scene rotates its
environment) and negates `x` for the WebGPU coordinate system. That is exactly
what `MeshBasicNodeMaterial.envMap` already builds in
`setup_inner()`, so the example composes the existing
`material_env_rotation().mul( vec4( reflect_vector(), 1.0 ) )` and
`tsl::cube_texture()` rather than adding a third spelling of it.

### Divergences specific to this rung

None new. The port's `m01`/`m02` differ from three's in the classes §8 already
lists: generated uniform and var numbering, render-struct member order
(`cameraWorldMatrix` first here, last there), and the absent `VERTEX_` sub-build
temps. The grid's two modules are byte-identical to `webgpu_materials`' `m13` /
`m14`, which §8 already covers.

## 20. Hand-written WGSL beside TSL (`webgpu_tsl_interoperability`)

The page draws the same CRT shader twice: once out of two `wgslFn()` blocks and
once out of TSL nodes. The WGSL half is the interesting one, because the node
system never looks inside it — `WGSLNodeFunction` parses far enough to learn the
name, the parameters and the return type and copies the rest through verbatim.
Everything the port had to add is about the shader *around* that body.

| Three | Port | |
|---|---|---|
| `varyingProperty( 'vec2', 'vUv' )` | `tsl::varying_property( "vUv", Type::Vec2, false )` | already there, from `webgpu_mesh_batch` |
| `wgslFn( source, [ vUv ] )` | `wgsl_fn( source, vec![ v_uv ] )` | `CodeDef.includes` is a node list now |
| a nested `wgslFn` in `includes` | `tsl::code( &def )` — `Node::Code` | the same list, the other kind of member |
| `sampler( map )` | the texture node in the `sampler` parameter | already there, from `webgpu_materials` |
| `material.fragmentNode` returning a `vec3` | widened at the entry point | new |
| `renderer.outputColorSpace = LinearSRGBColorSpace` | `Renderer::set_output_color_space` | new |

### `includes` is a list of nodes, not of functions

Three's `CodeNode.includes` holds nodes and `generate()` builds each of them
before its own code. Until this rung the port had it as a list of other
`wgslFn`s, which is what the one case on the ladder — `webgpu_materials`'
`someFn` calling `desaturate` — needs, and the builder emitted them recursively.

That is not what this page uses it for. `crtVertex` assigns to a varying:

```wgsl
fn crtVertex( position: vec3f, uv: vec2f ) -> vec3<f32> {
	varyings.vUv = uv;
	return position;
}
```

Nothing in the graph reads `vUv` in the vertex stage — the assignment is inside
a string — so without the include the varying is never declared and
`VaryingsStruct` has no member for the body to write. Passing the
`varyingProperty` node in `includes` is how the page says so, and building it is
what declares it. `CodeDef.includes` is therefore `Vec<NodeRef>`, a nested
`wgslFn` reaches it through `tsl::code()`, and `emit_code_fn()` *generates* each
include rather than recursing on it. `tests/nodes_wgsl_varying.rs` pins both
halves, including that dropping the include drops the declaration.

### The entry point writes a `vec4`

`fragmentNode` replaces the whole fragment flow: no `DiffuseColor`, no
`Output` property, just `output.color = <the node>`. `crtFragment` returns a
`vec3`, and three builds the output node with `vec4` as its output type, so its
dump ends

```wgsl
output.color = vec4<f32>( crtFragment( vUv, nodeUniform0, … ), 1.0 );
```

The port was assigning the node's own snippet, which for any `fragmentNode`
narrower than a `vec4` is WGSL that does not compile. It formats to `vec4` now,
which is a no-op for every other material on the ladder.

### A join converts its components

`JoinNode.generate()` runs each input through `format()` when the input's
*primitive* type is not the join's, which is how

```js
vec3( ind.equal( 0.0 ), ind.equal( 1.0 ), ind.equal( 2.0 ) )
```

becomes `vec3<f32>( f32( ( nodeVar7 == 0.0 ) ), … )`. The port's
`wgsl::convert()` deliberately leaves the equal-length arm out (§8: reaching it
from `Node::Op` would put an `f32()` around every comparison), so the conversion
lives in the join's own generation, where three has it. It changes no other
shader on the ladder — nothing else joins components of mixed primitive type.

### `outputColorSpace` and the canvas

`Renderer.needsFrameBufferTarget` is `isOutputTarget && ( toneMapping !==
NoToneMapping || outputColorSpace !== workingColorSpace )`. The port had no
`outputColorSpace`, so the second term was always true and the predicate was
`neutral_output` alone. This page sets the output space *to* the working space,
which makes it false: the scene is drawn straight into the canvas and there is
no colour-transform pass behind it — three's dump for the page has three render
pipelines, one of which is the mipmap chain, and no output quad.

That uncovered a real bug in the port, and not in the node system:
`Renderer::read_canvas_pixels()` opened with `prepare_canvas( false, 1 )`, and
`prepare_canvas()` rebuilds the canvas whenever the sample count differs from
the one it has. Every page until now ends its frame with the single-sampled
output quad, so asking for a single-sampled canvas was a no-op. Here the last
pass is the scene itself, multisampled, and the readback was *discarding* the
frame it was about to read — a black PNG out of a render that had worked. It
only prepares a canvas now when there is not one already.

### Divergences specific to this rung

* Three's `uv()` is `attribute( 'uv' )`; the port's is that attribute already
  routed through a varying, which is the fragment stage's reading of it. The TSL
  half assigns `vUv` in the *vertex* stage, so the example writes
  `attribute( "uv", Type::Vec2 )` — three's own definition — rather than
  `tsl::uv()`.
* The usual §8 classes: generated uniform and var numbering (three's
  `nodeUniform13`/`14` for the model matrix against the port's `11`/`12`) and the
  absent `VERTEX_` sub-build temps. Everything else in all four modules is
  statement for statement three's, including the whole of both copied bodies and
  the eighteen-statement TSL fragment.

## 21. `webgpu_pmrem_equirectangular` — the UltraHDR loader

The node graph in this example is §13's. `scene.backgroundNode = pmremTexture(
map, normalWorldGeometry, uniform( 0.5 ) )` generates the module that
`examples/dump_wgsl.rs`'s `pmrem_background` prints, and it matches three's
`m05`/`m06` line for line once the uniform numbering is normalised. The grid's
`MeshPhysicalNodeMaterial` generates `m07`/`m08`, whose only differences from
the port are the multi-scattering and `NORMAL_normalView` entries §8 already
records from earlier rungs. Nothing shader-side is new.

What is new is the decode. `royal_esplanade_2k.hdr.jpg` is an UltraHDR file: a
baseline sRGB JPEG with a second JPEG (the *gain map*) appended after it, an
MPF APP2 index giving the second image's offset, and per-image XMP describing
how to recombine them. `UltraHdrLoader` ports
`examples/jsm/loaders/UltraHDRLoader.js`, and the divergences below are the
ones that could move a pixel.

**`SRGB_TO_LINEAR` truncates its argument.** Upstream builds a 1024-entry table
and indexes it with `value | 0`, so an input of 512.9 reads entry 512 rather
than interpolating. That is not a rounding convenience, it is what produced the
reference image, so `srgb_to_linear` reproduces it:

```rust
if value < 10.31475 { return value * 0.000303527; }
if value < 1024.0 { return srgb_to_linear_table()[value as usize]; }
```

and `srgb_to_linear_truncates_in_the_table_range` pins it.

**The JPEG decoder is zune-jpeg, not libjpeg-turbo.** The browser decodes both
JPEGs through Chromium's decoder; the port uses `decode_jpeg_bytes` from
`texture_loader.rs`. The two IDCTs disagree by at most one unit in the last
place on some blocks. That is the whole of this example's diff: **1 pixel of
100000**, on a specular highlight where a one-unit difference in the gain map
crosses a rounding boundary after the half-float conversion. It is not fixable
without shipping a second JPEG decoder, and it is a decoder difference, not a
port bug.

**The ICC profile is ignored.** Upstream's own feature list says "ICC profile
(not implemented)" and every UltraHDR asset in `three.js/examples` carries a
plain sRGB profile, so Chromium's canvas conversion is the identity. The port
skips the APP2 `ICC_PROFILE` segment rather than parsing one it would then not
apply. An asset with a wide-gamut profile would decode wrong in both.

**`resize_bilinear` is dead code against the in-tree assets.** `applyGainMap`
draws the gain map onto a canvas sized to the SDR image, which rescales it when
the two differ. Both SOF0s in this asset are 2048x1024, so the draw is a 1:1
copy. The resize is kept because the format permits a half- or quarter-scale
gain map and a future asset will use one; it is untested against a reference
until such an asset lands.

**There is no placeholder texture.** `UltraHDRLoader` is a `Loader`, not a
`DataTextureLoader`: it returns a 0x1 `DataTexture` immediately and fills it in
the fetch callback. The port's `load()` is synchronous and returns the finished
texture, so the frame where three has a 0x1 environment does not exist here.
The graded frame is after the callback either way.

**`generateMipmaps` is set and never read.** Upstream's texture asks for
mipmaps and three's dump duly contains twelve mipmap passes, but
`_getEquirectMaterial` samples at an explicit level 0, so no pixel depends on
them. The port sets the flag anyway so the pass structure keeps matching the
dump.

The metadata parser handles both containers the format allows — the legacy
Adobe `hdrgm:` XMP attributes and the binary ISO 21496-1 APP2 block, including
its common-denominator and per-value-denominator encodings — and has unit tests
for each, because eight further examples (`webgpu_loader_gltf`, `_anisotropy`,
`_sheen`, `webgpu_mrt`, `webgpu_materials_transmission`, `webgpu_deferred`,
`webgpu_performance`, `webgpu_custom_fog_background`) load UltraHDR files and
will exercise paths this one does not.

## 22. The room, the RTT and the aberration (`webgpu_postprocessing_ca`)

`webgpu_postprocessing_ca` is the cheapest example that exercises
`RoomEnvironment` as a capability: the page's whole lighting is
`scene.environment = pmremGenerator.fromScene( new RoomEnvironment(), 0.04 )`,
so every reflective shape in the graded frame is a readout of the PMREM cube.
Three programs come from the room itself (`room_box`, `room_boxes`,
`room_panel` in `dump_wgsl`), two from the post chain (`ca_rtt_quad`,
`ca_render_pipeline_quad`).

`chromaticAberration()` calls `convertToTexture()` on the `renderOutput( pass )`
it is handed, which is an `RTTNode`: the effect samples its input at four
different uvs, so the input must be a texture and not a graph evaluated four
times. The page then sets `renderPipeline.outputColorTransform = false`,
because the output transform is already inside the RTT pass.

The green channel of the effect is sampled at `greenScale = 1.0` with zero
offset, so the green channel of the graded image is exactly the scene render —
a free way to separate "the aberration is wrong" from "what it samples is
wrong". It was what said the residual lived in the environment, not in the
effect.

### Divergences specific to this rung

* **The three room materials** (`m02`..`m07`) match three's statement for
  statement; what differs is the `// varyings` order, `var` hoisting and the
  duplicated zero-initialisations — all §8 entries already. None of the three
  has a `uv` attribute: `geometry.deleteAttribute( 'uv' )`.
* **`ca_rtt_quad`'s `main` is byte-identical to `m17`**; only the order the
  three helper functions are emitted in differs (`fn0` / `sRGBTransferOETF` /
  `fn1` here, `fn1` / `sRGBTransferOETF` / `fn0` in the dump) — the `// codes`
  ordering entry of §8.
* **`ChromaticAberrationShader` hoists two subexpressions three inlines.**
  `( scale * 0.02 ) * strength` and `offset * aberration` each become a
  `nodeVar` here and are repeated three times in the dump, and each
  `textureSample` gets a second `nodeVar` for the `.toVar()` the addon puts on
  its result where three folds the two together. Twelve vars against six; the
  returned `vec4` is the same four swizzles of the same four samples.
* **The body arrives as function parameters, not uniforms.** Three declares it
  with `setLayout( { name: 'ChromaticAberrationShader', … } )`, so `strength`,
  `center` and `scale` are WGSL parameters and the texture is the only thing
  the body closes over. The port does the same.

## 23. `webgpu_loader_gltf` and `webgpu_mrt` — the scene environment, and MRT as a pass property

Two examples, one scene: an UltraHDR equirectangular map as both
`scene.background` (converted to a 512² cube, drawn as the skybox) and
`scene.environment` (PMREM-filtered), with DamagedHelmet in front of it.
`webgpu_loader_gltf` renders it to the canvas; `webgpu_mrt` renders it once into
four colour attachments and composites the four side by side.

### 23.1 `scene.environment` is a field on the scene, not on the material

`NodeMaterial.setupEnvironment()` reads the material's `envNode` first and falls
back to `builder.context.environment`, which the renderer fills from
`scene.environmentNode`. Up to this rung every graded example put the PMREM
handle on the material by hand
(`MeshBasicNodeMaterial::pmrem_env`), because `webgpu_pmrem_*` and
`webgpu_postprocessing_bloom_emissive` build their own materials. The helmet's
`Material_MR` comes out of `GLTFLoader` and carries no `envMap`, so the fallback
is the only path to it.

[`Scene::environment`] is the field, and `SetupContext::environment` carries it
into the build:

```rust
let env = material.pmrem_env.as_ref().or(ctx.environment.as_ref());
```

Because it sits in `SetupContext`, which is the render object's *dynamic* cache
key, `PmremHandle` grew a `Hash` keyed on the PMREM cube's id alone — the
`maxLod` beside it is a uniform and changes no code.

`dump_wgsl`'s `loader_gltf_helmet` section exists to prove the two paths are the
same program: its fragment shader is byte-identical to
`bloom_emissive_helmet`'s but for the MRT tail, although one got the handle from
the material and the other from the scene.

**Dedupe note for the integrator.** The `rung-room-environment` branch adds
`Scene::environment` with the same shape and the same doc comment, and the same
`impl Hash for PmremHandle`. They are meant to collapse to one; take either
side.

`scene.backgroundBlurriness` and `backgroundIntensity` stay at their GUI
defaults of 0 and 1 in the graded frame, so the skybox is a sharp cube read and
not a PMREM one. The port has no knob for either yet — see §23.5.

### 23.2 An MRT output can depend on the material, so it cannot be an eager node

`mrt( { normal: packNormalToRGB( normalView ) } )` is set on the *pass*, once,
in the page's `init()`. Upstream that is harmless: `normalView` is a node
object, and a node object's `setup( builder )` runs once per material, so the
helmet's `normalView` is its normal map's and the skybox's is
`normalViewGeometry * - 1` because `Background.material` is `BackSide`.

This port's TSL is eager. `normal_view()` reads the thread-locals
`with_material_normal()` installs — the material's normal node, its
`flatShading` and its `side` — at the moment it is *called*, and an example's
`init()` is outside any material setup, so it would freeze the defaults
(no normal map, `FrontSide`) into every draw. The symptom was exact: the skybox
filled the `normal` band with `1 - reference` everywhere, the missing
`negateOnBackSide()`.

[`MrtValue::Deferred`] is the shim. `MrtNode::set_deferred( name, closure )`
stores a closure instead of a node, and `MRTNode.setup()`'s port
(`MrtNode::members`) calls it — which happens inside
`NodeMaterial.setup()`, where the material state is installed:

```rust
scene_mrt.set_deferred("normal", || pack_normal_to_rgb(normal_view()));
```

`MrtNode`'s `Hash` takes the closure's `Rc` address, not its result: resolving
it to hash it would build nodes outside any material's setup, the very thing it
exists to avoid.

This is a **deliberate divergence in API shape, not in generated code**. The
`mrt_background` and `mrt_helmet` sections of `dump_wgsl` match
`dump-mrt/m04` and `dump-mrt/m10` statement for statement, including
`normalView = ( normalViewGeometry * vec3<f32>( -1.0 ) )` in the skybox and the
normal-mapped `normalView` in the helmet.

Only `normal` needs it on this ladder; `output`, `diffuseColor` and
`emissive` are property reads, resolved by name at codegen, and stay plain
nodes.

### 23.3 A `vec3` MRT member is written as `vec4( value, 1.0 )`

`normal` and `emissive` are `vec3`s. `OutputStructNode` converts each member to
the attachment's `vec4` by appending 1.0 — *not* the fragment's alpha:

```
output.m1 = vec4<f32>( ( ( normalView * vec3<f32>( 0.5 ) ) + vec3<f32>( 0.5 ) ), 1.0 );
output.m3 = vec4<f32>( EmissiveColor, 1.0 );
```

`webgpu_postprocessing_bloom_emissive` looks like a counter-example and is not:
its page writes `vec4( emissive, output.a )` out by hand, so the `vec4` is in
the graph and the conversion has nothing to do.

### 23.4 The skybox is an ordinary draw, so it writes every attachment

`NodeMaterial.setup()`'s MRT branch runs for `Background.material` like any
other material, because the MRT is a property of the pass. The renderer used to
push the background `Renderable` with a default `SetupContext` — `mrt: None` —
and `webgpu_postprocessing_bloom_emissive` never noticed, because its sky wrote
`EmissiveColor` (zero) to attachment 1, which is the clear value. `webgpu_mrt`
notices immediately: the environment is the whole picture of the `normal` and
`diffuse` bands. The background now carries the pass's `mrt_context`, which is
computed before the render list rather than after it.

### 23.5 Divergences and gaps

| item | status |
| --- | --- |
| `mrt( { normal: packNormalToRGB( normalView ) } )` | `set_deferred` with a closure; generated code identical (§23.2) |
| `NORMAL_normalView` sub-build temp, inlined `nodeVarN` temps | pre-existing, §7 and §8 |
| `scene.backgroundBlurriness` / `backgroundIntensity` | not ported; both are at their defaults in every graded frame |
| `requiredLimits: { maxColorAttachments: 5 }` | a WebGPU device request; wgpu's default adapter limit is 8 |
| `renderer.compileAsync()` | not ported; it only warms the pipeline cache and this port compiles on first draw |
| `MRTNode.setBlendMode` per attachment | ported, but `NoBlending` and `NormalBlending` agree bit-for-bit on an opaque draw — `docs/postprocessing.md` |

### 23.6 `isUnfilterable()`: `NearestFilter` on both sides removes the sampler

`pass( scene, camera, { minFilter: NearestFilter, magFilter: NearestFilter } )`
is the other half of `webgpu_mrt`, and it changes the *generated code* of the
composite rather than any pixel of the scene.

`WGSLNodeBuilder.isUnfilterable( texture )` is true when
`minFilter === NearestFilter && magFilter === NearestFilter`. Such a texture is
bound with a `non-filtering` sample type and **no sampler at all**, and every
tap on it becomes a `textureLoad` against `textureDimensions` instead of a
`textureSample`. Three's `dump-mrt/m12` has four bare `texture_2d<f32>`
bindings and not one `_sampler`.

The port's four pieces:

* `Texture::is_unfilterable()` — the predicate.
* `tsl::texture_uv()` picks `SampleMode::Load` over `SampleMode::Sample` for
  one.
* `NodeBuilder`'s texture slots bind it as `TextureKind::FloatData2D`, which is
  the `non-filtering` sample type with no companion sampler.
* The uv goes through `generateWrapFunction()`'s
  `tsl_coord_<s>S_<t>T_2d`, named after the texture's `wrap_s` / `wrap_t`
  (`repeat`, `clamp`, `mirror`) and calling three's `tsl_*Wrapping_float`
  helpers (`wgsl::wrap_function_2d`). A repeated `NearestFilter` map, like
  `webgpu_postprocessing_pixel`'s checker, tiles instead of smearing its
  edge texels.

`PassNode::new_with_options( PassOptions { min_filter, mag_filter } )` is how the
filters reach the pass's attachments; `PassNode::new()` delegates to it with
`Linear` / `Linear`.

### 23.7 MSAA and MRT meet for the first time

Every colour attachment of a WebGPU render pass must share a sample count.
`webgpu_mrt` is `antialias: true` *and* four attachments, which the renderer had
never seen: the comment where the two paths crossed said outright that MSAA and
MRT never meet on this ladder. wgpu says so as a validation error rather than
wrong pixels —

> Attachments have differing sample counts: the color attachment at index 0's
> texture view has count 4 but is followed by the color attachment at index 1's
> texture view which has count 1

`RenderTargetInner` grew `msaa_extra: Vec<wgpu::Texture>`, one multisampled
texture per extra attachment at that attachment's own format (the three LDR ones
are `rgba8unorm` where attachment 0 is `rgba16float`), and `PassTarget::extra_colors`
became `Vec<(TextureView, Option<TextureView>)>` — the view drawn into and the
resolve target — so each extra attachment resolves like attachment 0 always has.

## 24. `webgpu_custom_fog_background` — a pass's depth as a value

The scene is §23's, minus `scene.background` and minus the renderer's tone
mapping. Everything new is in the `RenderPipeline` quad:

```js
const scenePass     = pass( scene, camera );
const scenePassViewZ = scenePass.getViewZNode();
const fogFactor     = rangeFogFactor( 2.7, 4 ).context( { getViewZ: () => scenePassViewZ } );
const compose       = fogFactor.mix( scenePass.toneMapping( ACESFilmicToneMapping, 1 ), color( 0x4080cc ) );
```

Three's `m08_fragment_fragment_RenderPipeline.wgsl` is 40 lines of flow, and
the port reproduces all of it; the four pieces it needed are below.

### 24.1 `pass.getViewZNode()` — the depth attachment as a bound texture

`PassNode.getViewZNode( name = 'depth' )` is
`perspectiveDepthToViewZ( getTextureNode( name ), cameraNear, cameraFar )`, and
with `reversedDepthBuffer` off that is

```
near * far / ( ( far - near ) * depth - far )
```

([`tsl::perspective_depth_to_view_z`]). `getTexture( 'depth' )` is the pass's
own `DepthTexture` — the constructor seeds `_textures[ 'depth' ]` with it — so
the composite quad binds the very attachment the scene pass wrote, with no copy
and no resolve. [`PassNode::view_z_node`] memoises the graph the way
`_viewZNodes` does, and [`PassNode::depth_texture`] is `getTexture( 'depth' )`.

`cameraNear` / `cameraFar` are `uniform( 0 )`s the pass owns and writes from its
camera in `updateBefore()`. They are **object**-group uniforms of whatever
material samples the pass, which is why the composite reads
`object.nodeUniform1` / `object.nodeUniform2` and not the camera block. The port
holds them as [`uniform_settable`] pairs and writes them at the top of the
pass's `updateBefore()`, exactly where three does.

### 24.2 `texture_depth_multisampled_2d`

The page is `antialias: true`, so `PassNode.setup()`'s
`renderTarget.samples = renderer.samples` makes the pass target 4×MSAA. WebGPU
resolves colour attachments and **never** depth ones, so the depth texture the
composite binds is still multisampled. Three's dump declares it

```wgsl
@binding( 3 ) @group( 0 ) var nodeUniform3 : texture_depth_multisampled_2d;
```

and reads sample 0 of the fragment:

```wgsl
nodeVar3 = textureDimensions( nodeUniform3 );
nodeVar2 = textureLoad( nodeUniform3, vec2<u32>( … ), u32( 0 ) );
```

Three pieces of the port carry that:

* [`TextureKind::DepthMultisampled2D`] — the declared WGSL type, no companion
  sampler, and `multisampled: true` on the bind-group layout entry. A
  `multisampled: false` entry against a 4-sample view is a wgpu validation
  error, not wrong pixels.
* `DepthTextureInner::multisample`, three's
  `texture.isMultisampleRenderTargetTexture`. `RenderTarget::set_samples` keeps
  it in step with the target's sample count, and `RenderTarget::set_depth_texture`
  seeds it, so nothing outside the render target ever sets it by hand.
  `NodeBuilder`'s texture slots read it to pick the kind.
* `wgsl::texture_dimensions` drops its level argument for this kind. WGSL gives
  a multisampled texture no `textureDimensions( t, level )` overload at all —
  the same `u32( 0 )` every other `textureLoad` carries is a compile error here.
  The sample index inside `textureLoad` stays.

### 24.3 `rangeFogFactor( … ).context( { getViewZ } )` — a divergence in shape

`Fog.js`' `getViewZNode( builder )` reads `builder.context.getViewZ` and falls
back to `positionView.z`, then negates whichever it got. Upstream the choice is
made **while the material is built**, because `rangeFogFactor` is an `Fn()` and
its body runs against the builder; `.context( … )` is a `ContextNode` wrapped
round it.

This port's TSL is eager — the same reason §23.2 needed `MrtValue::Deferred` —
so there is no builder in scope when `rangeFogFactor( 2.7, 4 )` is written, and
no context to read. The port makes the choice by which function the caller
calls:

* [`tsl::range_fog_factor`] — `positionView.z`, what `scene.fogNode` uses;
* [`tsl::range_fog_factor_with_view_z`] — the explicit override, what this page
  uses.

The generated WGSL is identical either way; this is an **API-shape divergence,
not a code one**. A general `ContextNode` would be the upstream shape, and it is
what a page that overrode `getViewZ` for a *material* would need; nothing on the
ladder does, and §8's rule is to add only what a rung needs.

§45 added that `ContextNode`, and the page now uses the upstream shape:
`range_fog_factor( 2.7, 4.0 ).context( … )`. The argument form stays and
builds the same WGSL.

### 24.4 `.toneMapping( mode, exposure )` on a node, and `outputColorTransform`

`ToneMappingNode` is `vec4( toneMappingFn( color.rgb, exposure ), color.a )`,
with `NoToneMapping` returning the colour untouched. The port had the four
functions already, but only inside `render_output()` and only ever with the
renderer's `toneMappingExposure` uniform. [`materials::tone_mapping_node`] is
that step lifted out and given an explicit exposure node; `render_output()` now
calls it. The page passes the literal `1`, so the shader reads
`acesFilmicToneMapping( nodeVar1.xyz, 1.0 )` with no uniform at all.

`renderPipeline.outputColorTransform = true` is the **default** and the port
already had it (`webgpu_postprocessing_ca` is the one that sets it to `false`).
What makes it interesting here is that it is paired with
`renderer.toneMapping = NoToneMapping`: `renderOutput()` around the composite
comes out as the alpha clamp, the unpremultiply, the sRGB OETF and the
premultiply back, and nothing else. The tone map that *is* applied is the one
inside the composite, on the scene pass alone — the fog colour is never tone
mapped.

### 24.5 Why the empty pixels are fog

The page sets no `scene.background`. The pass target is cleared to
`( 0, 0, 0, 0 )` at depth 1.0, so outside the helmet
`perspectiveDepthToViewZ( 1, 0.25, 20 )` is exactly `-far`, `-20`; negated that
is 20, and `smoothstep( 2.7, 4, 20 )` is 1. The composite is then the fog colour
alone, at alpha 1 — which is why the background of the graded frame is a flat
`0x4080cc` and not the clear colour. Get the near/far uniforms, the sample index
or the multisample flag wrong and it is the whole image that moves, not an edge.

### 24.6 Divergences

None new. The composite quad differs from three's `m08` only in the classes §8
already lists: generated var numbering (three numbers the `textureLoad` result
before the `textureDimensions` temp, the port the other way round), the order
the `// codes` helpers are emitted in, and the splat form
`vec3<f32>( 0.0, 0.0, 0.0 )` where three prints `vec3<f32>( 0.0 )` inside
`acesFilmicToneMapping`. The scene program is §23's `Material_MR`, unchanged.

## 25. `webgpu_loader_gltf_sheen` — the sheen lobe, and a glTF asset's uv transforms

§23's environment with SheenChair in front of it. The page adds **no lights**
(its one `DirectionalLight` is commented out upstream), so every term in the
frame is indirect and the sheen shows as a rim rather than a highlight. Three
things are new, and they are independent of each other: the sheen half of
`PhysicalLightingModel`, `KHR_texture_transform`, and a second uv set.

### 25.1 `useSheen`, and the two properties it turns on

`MeshPhysicalNodeMaterial` sets `useSheen = this.sheen > 0`, so *the float*
decides whether the lobe is built at all. The material carries both halves of
three's shape — `Material::sheen` (a `f64`, 0 by default) and
`Material::sheen_color` (a `Color`, black) — and `setup_standard()` gates on the
first:

```rust
let use_sheen = material.kind == MaterialKind::Physical && material.sheen > 0.0;
if use_sheen {
    fragment.push(sheen().assign(material_sheen_color().mul(material_sheen())));
    fragment.push(sheen_roughness().assign(material_sheen_roughness().clamp(0.0001, 1.0)));
}
```

which is `MaterialNode.SHEEN` (`sheenColor.mul( sheen )`) and
`MaterialNode.SHEEN_ROUGHNESS` (`sheenRoughness.clamp( 0.0001, 1.0 )`), in
three's order, between `DiffuseContribution` and `EmissiveColor`. The multiply
stays in the shader rather than being folded into the uniform, because the GUI
slider the page adds writes `material.sheen` and nothing else — three's
`sheenColor` uniform keeps the asset's value.

The lower clamp is not cosmetic: `D_Charlie`'s `invAlpha` is `1 / r²`, so a
sheen roughness of 0 is a division by zero.

### 25.2 The lobe: `D_Charlie`, `V_Neubelt`, `IBLSheenBRDF`

`src/materials/physical.rs` ports all four functions from `BRDF_Sheen.js` /
`PhysicalLightingModel.js`. The split between what becomes a WGSL `fn` and what
is inlined is three's, and it is decided by `setLayout`:

| three | here | shape |
| --- | --- | --- |
| `D_Charlie` (`setLayout`) | `d_charlie()` | a real `fn D_Charlie( roughness : f32, dotNH : f32 ) -> f32` |
| `V_Neubelt` (`setLayout`) | `v_neubelt()` | a real `fn V_Neubelt( dotNV : f32, dotNL : f32 ) -> f32` |
| `BRDF_Sheen` (plain `Fn`) | `brdf_sheen()` | inlined — `sheen * D * V` |
| `IBLSheenBRDF` (plain `Fn`) | `ibl_sheen_brdf()` | inlined, three times |

`IBLSheenBRDF` is the analytic fit of the Charlie BRDF integrated over the
hemisphere, and its three readers — the `irradiance` sheen term, the
`iblIrradiance` one and the energy compensation — each rebuild it in full. The
port produces the same three copies for a different reason (three separate
`NodeRef`s, and the builder caches by `Rc` identity); §8 records it.

`brdf_sheen` — the *direct* lobe — is unreachable on this page, because there
are no lights. It is ported anyway, and the fact that no dump pins it is stated
in its doc comment: the first sheen page that does light something would
otherwise find a lighting model quietly missing half of itself.

### 25.3 Where the sheen terms sit in the flow

`Physical` gained a `sheen: bool` and five insertion points, one per hook in
three's model. With `sheen` false every one of them is skipped and the emitted
WGSL is byte-identical to what it was before this rung — which is how the nine
green physical-material examples stayed at their exact pixel counts.

| three's hook | what the port pushes |
| --- | --- |
| `start()` | `sheenSpecularDirect = vec3( 0 ); sheenSpecularIndirect = vec3( 0 );` |
| `direct()` | `sheenSpecularDirect += irradiance * BRDF_Sheen(…)`, then `irradiance *= sheenEnergyComp( max( albedoV, albedoL ) )` |
| `indirectDiffuse()` | `sheenSpecularIndirect += irradiance * Sheen * albedo / π`, then `diffuse *= sheenEnergyComp( albedo )` |
| `indirectSpecular()` | `sheenSpecularIndirect += iblIrradiance * Sheen * albedo / π` **first**, then one shared `sheenEnergyComp` multiplying *both* accumulators |
| `ambientOcclusion()` | `sheenSpecularIndirect *= ambientOcclusion`, before `indirectDiffuse` |
| `finish()` | `outgoingLight = ( outgoingLight + sheenSpecularDirect ) + sheenSpecularIndirect` |

Two orderings in that table are load-bearing and were taken from the dump, not
from reading the JS:

* **`indirectSpecular()` pushes the `iblIrradiance` sheen term before the
  multiscattering block**, because three's `indirectSpecular()` starts with it.
  Push it after and `sheenSpecularIndirect` is still right, but every
  `nodeVarN` moves and the reader loses the correspondence.
* **The energy compensation there is one value, not two.** Three builds
  `sheenAlbedo` and `sheenEnergyComp` once and calls `mulAssign` on
  `indirectSpecular` and then `indirectDiffuse`; both must be `toVar`s for that
  to be expressible, so the port wraps both in `to_var()` in this branch only.

`direct()` has the mirror of that last point: `irradiance` is a `.toVar()` in
three unconditionally, and the port promotes it **only when sheen is on**, so
that the lit examples already on the ladder keep their inlined form.

### 25.4 `KHR_texture_transform`, and why one case needs the matrix written

Every map in SheenChair carries a transform: the fabric's base colour is tiled
seven times (`offset ( -3, 3 ), scale ( 7, 7 )`), its normal map twice, and the
wood's colour and normal maps are also **rotated**.

The port already emits a per-texture uv matrix — `TextureNode.getTransformedUV`
is `matrixUniform * vec3( uv, 1 )` whenever the node has no explicit uvNode —
so offset and repeat alone need nothing new in the node system:
`Texture::set_offset` / `set_repeat` feed the same uniform three's do.

The rotation does not, and the reason is a composition order:

* glTF composes the transform **`T * R * S`** (`KHR_texture_transform`).
* three.js' `Texture.updateMatrix()` composes **`T * S * R`** about `center`.

They agree only when the rotation or the scale is the identity. Three's own
`GLTFTextureTransformExtension` handles it by writing `texture.matrix` directly
and setting `matrixAutoUpdate = false`; `assign_texture()` does the same through
the new `Texture::set_matrix`, and nothing in the port recomputes a texture
matrix after load, so the flag has no counterpart here — the written matrix is
simply the last word. The offset and repeat fields are still set, so anything
that reads them back (the debug view, a future `updateMatrix`) sees the asset's
own numbers.

`assign_texture()` also does three's cloning rule, which is easy to get wrong:
a glTF *texture* is shared between materials, but a `texCoord` or a transform
belongs to the *reference*. So the loader clones the `Texture` when the
reference asks for either and leaves the cached original alone — the same
reason three's extension calls `texture.clone()`.

### 25.5 `TEXCOORD_1`

All four occlusion maps are `texCoord: 1`. `Texture` gained a `channel`
(`Texture.channel` in three, 0 or 1 here — the assert names the limit), and
`tsl::texture()` resolves its default uv through it, which is
`TextureNode.getDefaultUV()`'s `uv( this.value.channel )`. The attribute side is
`tsl::uv1()`, an `attribute( 'uv1', vec2 )` through a varying, and it appears in
the fabric's attribute list exactly where three's vertex dump has it:
`uv`, `uv1`, `normal`, `position`.

### 25.6 Promoting a glTF material to physical

`build_material()` now produces a `MeshPhysicalNodeMaterial` when the material
carries `KHR_materials_ior`, `KHR_materials_specular` or `KHR_materials_sheen`,
and a standard one otherwise. That is what three's per-extension
`getMaterialType()` comes to, and the dump pins it: only the fabric is a
physical material here. Its `SpecularColor` comes out of the IOR and the
specular factor —

```wgsl
	SpecularColor = ( min( ( vec3<f32>( ( nodeVar3 * nodeVar3 ) ) * object.nodeUniform12 ), vec3<f32>( 1.0, 1.0, 1.0 ) ) * vec3<f32>( object.nodeUniform13 ) );
	SpecularF90 = mix( object.nodeUniform13, 1.0, Metalness );
```

— where the label, the wood and the metal compile the standard material's
constant, `SpecularColor = vec3<f32>( 0.04, 0.04, 0.04 )`, with `SpecularF90 =
1.0`. Promote all four and three of them change colour.

### 25.7 Divergences

Nothing new beyond the two bullets §8 gained for this rung (the indirect-diffuse
block emitted above the environment's, and `IBLSheenBRDF` inlined three times).
Everything else between the port's fabric fragment and three's
`m10_fragment_fragment_fabric_Mystere_Mango_Velvet.wgsl` is in classes §8
already lists: generated `nodeVarN` numbering, the hoisted accumulator zeros,
"Named lighting temps" (three's `dfg`, `multiScatteringCompensation`,
`singleScatteringDielectric` and friends are `let`s there and inlined or
numbered here), and property-assignment temps. The arithmetic of every sheen
statement — the `-1.9362 / 1.0678 / 0.4573 / 0.8469 / -0.6014 / 0.5538 / 0.467
/ 0.1255` fit, the `1 / π`, the `max( max( Sheen.x, Sheen.y ), Sheen.z )` — is
term for term three's.

## 26. `webgpu_loader_gltf_anisotropy` — anisotropy, a clearcoat, and a frame read back through glass

The Anisotropy Barn Lamp is three glTF materials in one draw list, and each of
them turns on a different branch of `PhysicalLightingModel`:

| material | extensions | what it gates |
| --- | --- | --- |
| `lamp metal` | `KHR_materials_anisotropy`, `KHR_materials_clearcoat` | the bent normal and the coat |
| `lamp filament` | `KHR_materials_emissive_strength` | `emissive * 25` |
| `lamp glass` | `KHR_materials_transmission`, `KHR_materials_volume` | the second pass and `getIBLVolumeRefraction` |

The page has **no lights at all**. Everything lit in the frame comes from the
PMREM of `royal_esplanade_2k.hdr.jpg`, which is both `scene.environment` and —
at `backgroundBlurriness = 0.5` — the background. That is what makes the rung
worth grading and also what bounds it: see §26.5.

### 26.1 `materialAnisotropyVector` and the bent normal

`MeshPhysicalNodeMaterial.setupAnisotropy()` turns the scalar strength and
rotation into a vector, optionally rotated again by the anisotropy texture's
`rg`, and the lighting model normalises it:

```
anisotropyV = mat2( aV.x, aV.y, -aV.y, aV.x ) * normalize( anisotropyMap.rg * 2 - 1 )
Anisotropy  = length( anisotropyV )        // If( Anisotropy == 0 ) { anisotropyV = vec2( 1, 0 ) } Else { anisotropyV /= Anisotropy }
AlphaT      = mix( roughness², 1, Anisotropy² )
AnisotropyT = TBNViewMatrix[ 0 ] * anisotropyV.x + TBNViewMatrix[ 1 ] * anisotropyV.y
AnisotropyB = TBNViewMatrix[ 1 ] * anisotropyV.x - TBNViewMatrix[ 0 ] * anisotropyV.y
```

With no lights, `D_GGX_Anisotropic` and `V_GGX_SmithCorrelated_Anisotropic`
are never reached — they live in `direct()`, and `direct()` is called once per
light. The only thing anisotropy does to this frame is the **bent normal**,
which is what `indirect()` hands to the radiance reflect vector:

```
bentNormalView = normalize( cross( cross( AnisotropyB, positionViewDirection ), AnisotropyB ) )
```

So the anisotropic streak on the lamp's shade is an environment reflection read
along a normal that has been bent towards the anisotropy bitangent, not a
specular lobe. §26.5 says what that leaves unverified.

### 26.2 The tangent frame comes from the attribute, not from the uv derivative

`AnisotropyT/B` are built from `TBNViewMatrix`, which with a `TANGENT`
attribute present is `mat3( tangentView, bitangentView, normalView )` — three's
`Tangent.js` and `Bitangent.js`, not the screen-space derivative frame a normal
map would otherwise synthesise. `with_tangent_attribute()` is the switch; the
shade carries `TANGENT`, so a wrong frame here shows as a streak pointing the
wrong way rather than as an error. The `NORMAL_v_bitangentView` varying is the
part that has to be named right for the dumps to line up.

### 26.3 Transmission needs the frame behind the glass

`getIBLVolumeRefraction` samples the *already drawn* opaque frame along the
refracted ray. Three does this by splitting the frame in two, and the dump of
`webgpu_loader_gltf_anisotropy` shows it exactly:

* pass 0 draws the background, `lamp filament` and `lamp metal` into an MSAA
  attachment that resolves into texture 0;
* the resolved texture is copied into texture 349 (800×500, 10 mips,
  `rgba16float`, single-sampled);
* passes 81–89 blit the nine mip levels;
* pass 90 draws `lamp glass` alone and reads texture 349;
* pass 91 is the output colour transform.

The port does the same in [`Renderer::draw`]: `transmission_split` is the index
of the first item whose material has `transmission > 0`, the draws before it go
in one pass, the encoder is submitted, `copy_framebuffer_to_opaque_frame()`
copies and re-mips, and the draws from the split on go in a second pass that
loads rather than clears. Three things fall out of that:

* **The copy source is the resolve target, not the MSAA attachment.** A
  multisampled texture cannot be sampled as a plain `texture_2d`, so
  `PassTarget` gained `color_texture: Option<wgpu::Texture>` holding the
  single-sample side. The MSAA attachment survives the first pass
  (`StoreOp::Store`), so the second pass loads it and resolves once at the end.
* **Bind groups may be built before the copy.** A bind group references the
  texture object, not its contents; building every draw up front and copying in
  between is correct, and it keeps one `Draw` list for both passes.
* **No double pass.** `needsDoublePass()` is `hasTransmission && side ===
  DoubleSide && forceSinglePass === false`. The lamp's glass is single-sided,
  so `transparentDoublePass` is empty and the port does not implement it.

`Renderer::opaque_frame_texture()` mirrors `viewportOpaqueMipTexture()`: a
`FramebufferTexture` with `generateMipmaps: true` and
`MinFilter::LinearMipmapLinear`, cached and reused while the size and format
hold.

### 26.4 A transmissive material sorts with the transparent list

`RenderList.push()` reads

```js
if ( material.transparent === true || material.transmission > 0 || … )
```

— the transmission test is an **or**, not a refinement of `transparent`. The
glTF sets no `alphaMode` on the glass, so `material.transparent` is `false` and
the object would otherwise sort among the opaques. It cost 1411 px before the
port matched it: the split landed ahead of `lamp filament`, the copy caught a
frame with no filament in it, and the bulb came out an even milky white with
the glow missing. §26.6 lists the pixel counts.

### 26.5 What the frame cannot check

* **The anisotropic GGX.** `D_GGX_Anisotropic` / `V_GGX_SmithCorrelated_Anisotropic`
  are behind `direct()`, and this scene has no lights. They are deliberately
  left out of the lighting model rather than wired blind: nothing on this
  ladder would grade them, and an unverified lobe in the lighting model is
  worse than a missing one. The functions themselves now exist as standalone
  TSL, with their WGSL gated against three's (§78.1). The rung that adds a
  light to an anisotropic material wires them into `BRDF_GGX`.
* **`anisotropyMap`'s rotation.** The barn lamp's anisotropy texture is read and
  its `rg` rotate the vector, but the strength-only path (no texture) is not
  separately graded here.
* **Double-pass transmission.** See §26.3.
* **Dispersion, iridescence, sheen, retroreflection.** Other flags of the same
  lighting model; none is in this glTF.

### 26.6 What the pixels found

| state | different pixels (of 100000) |
| --- | --- |
| glass opaque (no transmission at all) | ~2400 |
| transmission, glass sorted among the opaques | 1411 |
| transmission, glass in the transparent list | **27** |

### 26.7 Divergences

None new beyond the classes §8 already lists, and one fix that was a real bug:

* **`refract`'s eta.** `MathNode.REFRACT` builds its third operand as a
  `float`; the port was widening it to the input type and emitting
  `refract( vec3, vec3, vec3<f32>( … ) )`, which naga rejects. Fixed in
  `Node::Math`'s arm rather than worked around in the caller.
* **Uniform slot numbering.** `lamp glass`'s object struct has the same members
  in the same order and types as three's `m12`, but the `nodeUniformN` indices
  differ (three's run `0–3, 5–14, 17, 19, 23, 24, 26, 27, 29`; the port's
  `0–15, 19, …`) because the gaps are the texture uniforms, numbered by each
  builder's own traversal. §8, "Generated names".
* **The backdrop is a var on purpose.** Three keeps `getIBLVolumeRefraction`'s
  result in `nodeVar42` and reads it twice — once for `DiffuseColor.w`, once
  for `totalDiffuse`. The port does the same with an explicit `to_var`; without
  it the whole inlined bicubic expression is emitted twice, which is correct
  but doubles the fragment.
* **`getVolumeTransmissionRay`, `applyIorToRoughness` and `volumeAttenuation`
  are real `fn`s; `getTransmissionSample`, `getIBLVolumeRefraction` and
  `textureBicubicLevel` are inlined.** That is three's own split: the first
  three carry a `setLayout()`, the rest are plain `Fn()`. Reproduced
  deliberately so the two dumps line up statement for statement.

## 27. `webgpu_deferred` — a G-buffer, a resolve quad and a shared depth buffer

The page renders four times per frame:

1. **the opaque pass** — the teapot into a three-attachment render target
   (`output` = albedo, `position` = `vec4( positionView, metalness )`,
   `normal` = `vec4( normalView, roughness )`), with the scene's lighting
   switched off and the light layer excluded;
2. **the resolve quad** — a full-screen `MeshStandardNodeMaterial` on layer 2
   whose `positionView`, `positionViewDirection` and `normalView` are
   *overridden* to read the G-buffer, so three's ordinary physical lighting
   flow runs once per pixel against eight point lights and the environment;
3. **the transparent pass** — the six `DoubleSide` planes and the light
   spheres, sharing the opaque pass's depth attachment and not clearing it;
4. **the composite** — `opaque.rgb * ( 1 - transparent.a ) + transparent.rgb`
   through the `RenderPipeline`'s output transform.

Everything new here is a *pass* property or a *material* property that three
sets on the fly; no new node type was needed.

### 27.1 `lighting: false` is not just "no lights"

`PassNode`'s `lighting` option reaches `RenderList.finish()` as
`lightsNode.setLights( this.lighting.enabled ? this.lightsArray : _emptyArray )`,
so the obvious reading is "build the materials with an empty light list". That
is not what three's G-buffer fragment (`m12`) shows: it has no lighting chain at
all, and `outgoingLight` is `DiffuseColor.xyz`. The gate is in
`NodeMaterial.setupLighting()`:

```js
const sceneLighting = this.lights === true && builder.renderer.lighting.enabled;
const materialLightings = sceneLighting ? this.setupMaterialLightings( builder ) : [];
const lightsNode = lights ? ( this.lightsNode || builder.lightsNode ) : null;
if ( lightsNode && ( materialLightings.length > 0 || lightsNode.getScope().hasLights ) ) { … }
```

`setupMaterialLightings()` is where the **environment** lives (with the light
map and the AO node), so a pass with lighting disabled drops `scene.environment`
too — and with no lights and no environment the whole `lightingContext` is
skipped and `setupOutgoingLight()` stands. The teapot's G-buffer program
therefore computes albedo, metalness and roughness and nothing else, which is
the point: a lit colour in the `output` attachment would be lit twice.

The port carries this as [`SetupContext::lighting_disabled`] — inverted so that
`Default` stays "lighting enabled" — set by the renderer from its own
`lighting_enabled` flag, which [`PassNode::set_lighting_enabled`] saves, sets
and restores around the pass's render the way three's `renderer.lighting` is a
renderer-level object. `setup_standard()` reads it for both halves of the gate:
no `materialLightings` (so no environment) and no chain.

This was found by diffing the dump, not by the pixels: with the chain present
the extra statements write to `Output`, which an MRT material never reads, so
the frame was already correct. It is still a real fix — a deferred page that
kept `scene.environment` on the G-buffer pass would bind the PMREM textures and
the BRDF LUT to a program that cannot use them.

### 27.2 `overrideNodes()` — three properties replaced for one sub-build

```js
const resolveMaterial = new THREE.MeshStandardNodeMaterial();
resolveMaterial.overrideNodes( [
  [ positionView, positionAttachment.xyz ],
  [ positionViewDirection, positionAttachment.xyz.negate().normalize() ],
  [ normalView, normalAttachment.xyz ],
] );
```

`OverrideContextNode` swaps the three node singletons for the duration of the
material's build and hands the replacement back **as-is** — no `toVar` — so
every use inlines. Three's `m14` is the proof: `nodeVar3.xyz` appears eleven
times, `normalize( ( - nodeVar3.xyz ) )` nine, and no var holds either.

The port's TSL is eager, so there is no builder context to swap. The overrides
travel on the material as [`MeshBasicNodeMaterial::context_overrides`] (an
[`OverrideNodes`]), and `NodeMaterial::setup()` installs them in a thread-local
for the duration of the build; `normal_view()`, `position_view()` and
`position_view_direction()` return the replacement when one is installed. The
memo key for `normal_view()` was widened so the same material built with and
without an override cannot share a cached node.

The resolve fragment matches three's `m14` statement for statement modulo the
§8 classes — including the `nodeVar4.w` roughness read and the two
`mix( singleScatteringDielectric, … , Metalness )` blends.

### 27.3 `depthNode` — `@builtin( frag_depth )`, written first

```js
resolveMaterial.depthNode = depthAttachment;
resolveMaterial.colorNode = Fn( () => { If( depth.greaterThanEqual( 1.0 ), () => { Discard(); } ); return outputAttachment; } )();
```

`NodeMaterial.setupDepth()` runs *before* `setupDiffuseColor()`, so the depth
write is the first statement in the fragment flow, ahead of the discard that
reads the same value. The port added `MaterialFlow::depth`, analysed with the
fragment stage and generated first, and the fragment output struct gained the
shape

```wgsl
struct OutputStruct {
	@location( 0 ) color: vec4<f32>,
	@builtin( frag_depth ) depth : f32
};
```

which is what `assemble_with_mrt( …, depth: true )` emits. Copying the G-buffer
depth into the resolve quad's fragment depth is what lets the *transparent*
pass, which reuses that same depth attachment, occlude the planes against the
teapot even though the teapot was never drawn into the transparent pass.

### 27.4 One depth texture, two render targets — and `depthInitialized`

```js
const transparentPass = pass( scene, camera, { depthTexture: opaquePass.getTexture( 'depth' ), autoClearDepth: false } );
```

Two `PassNode`s, two render targets, one `DepthTexture`. The port's
[`PassOptions::depth_texture`] hands the texture over and marks the borrower as
not owning it, so the pass's `updateBefore()` resizes through
[`RenderTarget::set_size_keeping_depth`] and does not drop the shared depth
allocation on a resize.

`autoClearDepth: false` then runs into a quirk that is worth naming, because it
is the difference between a plane hiding behind the teapot's spout and not:

> `Renderer._renderScene()` keeps `renderTargetData.depthInitialized`, and the
> **first** time it renders into a target that has a depth buffer with
> `autoClear === false || autoClearDepth === false` it clears the depth anyway,
> once. The flag lives on the *render target*, not on the depth texture — so
> the transparent pass, a second target over the same texture, wipes the depth
> the opaque pass just wrote, on frame one only.

The port reproduces this bit-for-bit ([`RenderTarget::depth_initialized`], and
the gate in `Renderer::render`). It is a three quirk, not a design: on frame two
onwards the depth survives. The graded frame is frame one, and without it 557
pixels differ.

### 27.5 `opaque`, `transparent`, and the two-draw `DoubleSide` split

`renderer.opaque` / `renderer.transparent` gate the two halves of the render
list. Two details the page depends on:

* **`opaque = false` also drops the background.** `_background.update()`
  unshifts the skybox mesh into `renderList.opaque`, so the transparent pass,
  which has `opaque: false`, does not draw a second copy of the environment
  behind the planes. The port gates the background node on the same flag.
* **a transparent `DoubleSide` object is drawn twice, back then front, per
  object.** This is `Renderer._renderObjectDirect()` — `material.side =
  BackSide`, draw, `material.side = FrontSide`, draw, restore — not
  `RenderList.transparentDoublePass`, which batches all back sides before all
  front sides and only applies when `transmission > 0`. The two halves
  interleave per object, which is what makes six overlapping planes come out in
  three's order.

  The port clones the material for each half (`Side::Back` / `Side::Front`) and
  keys the program on a [`MaterialKey`] *variant*. The key is taken from the
  **original** material: `MaterialId::clone()` mints a fresh id by design, so
  keying on the clone would have minted a new program key every frame — the
  `steady_frame_builds_nothing` assertion catches exactly that.

`PassNode::set_layers` is the third gate: `camera.layers.disable( 2 )` /
`.set( 2 )` is how the page keeps the resolve quad out of the G-buffer pass and
the eight lights' sphere meshes out of the resolve.

### 27.6 Two small three behaviours the pixels found

* **`getGeometryRoughness()` is `float( 0 )` with no normal attribute.** The
  resolve quad's geometry has `position` and `uv` only, so three's
  `builder.geometry.attributes.normal === undefined` branch returns a constant
  instead of the `dFdx`/`dFdy` term, and the dump shows
  `Roughness = min( ( max( nodeVar4.w, 0.045 ) + 0.0 ), 1.0 )`. The port
  carries it as [`SetupContext::geometry_missing_normal`].
* **`Color.setHSL()` defaults to the *working* colour space.** The eight light
  colours are `new THREE.Color().setHSL( i / 8, 1.0, 0.5 )`, and
  `ColorManagement.workingColorSpace` is linear-sRGB, not sRGB. Treating them as
  sRGB moved 167 pixels.

### 27.7 Divergences

Both of the rung's programs match three's dump modulo the §8 classes (varying
order, uniform numbering and member order, `VERTEX_` / `NORMAL_` sub-build
temps, inlined single-use temps). The one new class is listed in §8: **MRT
member values are not promoted to a var**, so the G-buffer fragment ends

```wgsl
output.m1 = vec4<f32>( v_positionView, Metalness );
normalView = normalViewGeometry;
output.m2 = vec4<f32>( normalView, Roughness );
```

where three writes each through a `nodeVarN` first. The resolve quad's vertex
stage (`m13`) is byte-identical apart from the var number.

### 27.8 What was left out

* **`OrbitControls`.** Emulated as `camera.lookAt( 0, 0, -0.2 )`, as on every
  earlier rung.
* **A general `overrideNodes()`.** The port takes the three overrides the page
  uses as named fields rather than an arbitrary `[ node, node ]` list; an
  arbitrary list would need node identity in the memo keys.
* **`PassNode` options beyond `depthTexture` / `autoClearDepth` /
  `setLayers` / `opaque` / `transparent` / `lighting`.** Nothing else on the
  ladder sets one.
* **`renderer.lighting` as an object.** It is a bool on the renderer and on the
  pass; three's `Lighting` class also owns the lights node itself, which this
  port builds per draw.

[`Scene::environment`]: ../src/objects/scene.rs
[`SetupContext::lighting_disabled`]: ../src/materials/node_material.rs
[`SetupContext::geometry_missing_normal`]: ../src/materials/node_material.rs
[`MeshBasicNodeMaterial::context_overrides`]: ../src/materials/mod.rs
[`OverrideNodes`]: ../src/nodes/tsl.rs
[`PassNode::set_lighting_enabled`]: ../src/renderer/pass.rs
[`PassOptions::depth_texture`]: ../src/renderer/pass.rs
[`RenderTarget::set_size_keeping_depth`]: ../src/renderer/render_target.rs
[`RenderTarget::depth_initialized`]: ../src/renderer/render_target.rs
[`MaterialKey`]: ../src/renderer/mod.rs
[`MrtValue::Deferred`]: ../src/nodes/mrt.rs
[`tsl::perspective_depth_to_view_z`]: ../src/nodes/tsl.rs
[`tsl::range_fog_factor`]: ../src/nodes/tsl.rs
[`tsl::range_fog_factor_with_view_z`]: ../src/nodes/tsl.rs
[`uniform_settable`]: ../src/nodes/tsl.rs
[`PassNode::view_z_node`]: ../src/renderer/pass.rs
[`PassNode::depth_texture`]: ../src/renderer/pass.rs
[`TextureKind::DepthMultisampled2D`]: ../src/nodes/wgsl.rs
[`materials::tone_mapping_node`]: ../src/materials/node_material.rs
[`Texture::set_matrix`]: ../src/textures/texture.rs
[`Texture::set_channel`]: ../src/textures/texture.rs
[`tsl::uv1`]: ../src/nodes/tsl.rs
[`materials::physical::brdf_sheen`]: ../src/materials/physical.rs

## 28. `scene.fog` — `Fog`, `FogExp2` and their render-group uniforms

Issue #140. Until this section, the port had only `scene.fogNode`, so every
page that says `scene.fog = new THREE.Fog( … )` was ported as a
`fog( color, rangeFogFactor( near, far ) )` with the numbers folded in.

### 28.1 What three does

`NodeManager.updateFog( scene )` runs every render. When `scene.fog` is set,
it builds (and caches per fog object) one node whose parameters are
`reference( 'color' | 'near' | 'far' | 'density', …, sceneFog ).setGroup(
renderGroup )` uniforms:

```js
fog( color, rangeFogFactor( near, far ) )   // Fog
fog( color, densityFogFactor( density ) )   // FogExp2
```

and `getFogNode()` is `scene.fogNode || sceneData.fogNode`: an explicit fog
node wins. `NodeMaterial.setupFog()` then mixes the output towards the fog
colour: `vec4( mix( output.rgb, color, factor ), output.a )`.

### 28.2 The port

* [`Fog`] / [`FogExp2`] are the two classes, and [`SceneFog`] the enum
  `scene.fog` holds, so `isFog` / `isFogExp2` is a `match`.
* [`SceneFog::node`] is `updateFog()`'s node. Its uniforms name *where* the
  value comes from — `UniformSource::FogColor` / `FogNear` / `FogFar` /
  `FogDensity`, render group — rather than holding the fog object, and
  `Renderer::render` writes the scene's current values into the render group
  each frame. So the node does not depend on the values and there is one per
  fog kind, built once per thread: its identity, and with it the program
  cache key, is the same across frames and across fog objects of one kind. A
  new `near` is a uniform write; switching `Fog` for `FogExp2` is a new
  program, as in three.
* `Renderer::render` picks `scene.fog_node` first, then `scene.fog`'s node —
  `getFogNode()`'s `||`.
* [`tsl::density_fog_factor`] and [`tsl::exponential_height_fog_factor`] are
  `Fog.js`' other two factors, each with a `_with_view_z` twin for the
  `.context( { getViewZ } )` form (§24.3). `viewZ` is wrapped in `to_const`
  by hand because the builder does not promote a negation on usage count
  (§8, "`toConst` on the shadow filter"); three's `let` comes from the usage
  count.

### 28.3 Checked against

No three.js example renders a lit material under plain `Fog` or `FogExp2`
alone, so two minimal pages do it: `tools/dump-pages/fog_standard_linear.html`
and `fog_standard_exp2.html` (a `MeshStandardNodeMaterial` sphere, one
directional light). `tools/dump-webgpu.mjs --html FILE` serves such a page in
place of the checkout's. Against the r186 build, the fog statement is line
for line the port's (`dump_wgsl`'s `fog_standard_linear` /
`fog_standard_exp2`), and the fog members sit in the render struct after the
light members in both; `tests/nodes_fog.rs` holds that shape. The dumps of
`webgpu_postprocessing_difference` and `webgpu_shadowmap` now match on the fog
line too. The rest of the standard fragment differs only in the classes §8
already lists.

`webgpu_materials_texture_manualmipmap` is the graded rung: two scenes under
`new THREE.Fog( 0x000000, 1500, 4000 )`, and a floor whose eight mip levels
the page paints by hand (`Texture::set_mipmaps`: three uploads
`texture.mipmaps` level by level and generates nothing).

### 28.4 Divergences

* **Uniforms name a source, not an object.** Three's `reference()` reads
  `sceneFog.color` from the fog it was built for; the port's uniforms read
  whichever fog the scene being rendered holds. The same node therefore serves
  every scene, where three builds one per fog object. The WGSL is the same.
* **`webgpu_instance_sprites`, the issue's first choice of rung, is not
  ported.** It needs the `Sprite` object (issue #143, in progress on its own
  branch), `alphaMap`, and `alphaTest`. Building `Sprite` here would collide
  with #143, so the rung is `webgpu_materials_texture_manualmipmap`.

[`Fog`]: ../src/objects/fog.rs
[`FogExp2`]: ../src/objects/fog.rs
[`SceneFog`]: ../src/objects/fog.rs
[`SceneFog::node`]: ../src/objects/fog.rs
[`tsl::density_fog_factor`]: ../src/nodes/tsl.rs
[`tsl::exponential_height_fog_factor`]: ../src/nodes/tsl.rs

## 29. KTX2 and compressed textures (`webgpu_textures_2d-array_compressed`, issue #172)

`Ktx2Loader` (`src/loaders/ktx2_loader.rs`) is `KTX2Loader.js` on three pure
Rust crates: `ktx2` for the container, `basisu` (Basis Universal v2.1) for
ETC1S / UASTC / UASTC HDR transcoding, and `ruzstd` for Zstandard
supercompression. `tests/ktx2_loader.rs` checks it against three's own loader
under node (`tools/ktx2_reference.mjs`), byte for byte, on every `.ktx2` in
the examples, two zstd repacks and the Basis images of the three basisu GLBs,
for each of the four device profiles a WebGPU adapter can present (no
compression, BC, ASTC, ETC2).

A compressed texture is a [`Texture`] with `mipmaps` and, for an array, a
`depth` (`src/textures/compressed_texture.rs`); the renderer uploads the
levels as given with a block-counted row stride and never generates mips for
it. A texture with `depth > 0` binds as `texture_2d_array<f32>`
(`TextureKind::Sampled2DArray`) and `texture_array( map, uv, layer )` samples
it as `textureSample( t, s, uv, i32( layer ) )`, which is three's
`texture( map, uv ).depth( layer )`.

### Divergences

* **ETC1S → BC7 turns Basis v2's chroma filtering off.** Three ships the
  v1.16 transcoder; `basisu` is v2.1, whose ETC1S → BC7 path smooths chroma
  by default. `transcode_flags()` passes `NO_ETC1S_CHROMA_FILTERING` for that
  one pair, which makes it bit-exact with three again (the test fails on
  `2d_etc1s` mips 0–3 under the `bc` profile without it). Every other path
  already matched.
* **`GLTFLoader` without `setKTX2Loader`.** Three refuses a
  `KHR_texture_basisu` texture unless a `KTX2Loader` was set. `GltfLoader::load`
  / `parse` use `Ktx2Loader::new()` instead, which transcodes to uncompressed
  RGBA; `load_with_ktx2` / `parse_with_ktx2` take a loader that has run
  `detect_support`, which is three's call.
* **`ruzstd` 0.7, not 0.9.** `basisu` depends on 0.7; using the same version
  keeps one Zstandard decoder in the build.
* **`CompressedCubeTexture` and `Data3DTexture` load but do not render.**
  `Ktx2Loader::parse` returns them (the eight PMREM cubes are in the oracle
  test), but `Ktx2Texture::into_texture` returns an error for both, because the
  renderer has no compressed-cube or 3-D upload path yet.
* **Display P3 has no gamut conversion.** `parse_color_space` reports
  `display-p3` / `display-p3-linear` like three; `into_texture` maps it to
  `ColorSpace::Srgb` / `ColorSpace::LinearSrgb` by transfer function only,
  since the port has no P3 working space. No graded page uses a P3 file.
* **An unfilterable (`NearestFilter`) array texture is not supported.** Three
  would `textureLoad` it; the builder asserts instead. `KTX2Loader` only
  makes arrays of compressed (linear-filtered) textures, so only a hand-built
  array with both filters set to `Nearest` reaches the assertion.

[`Texture`]: ../src/textures/texture.rs
## 30. WebP and AVIF glTF textures (issue #179)

Three has no image decoders: `GLTFLoader` hands a texture's bytes to the
browser's `createImageBitmap` (with `premultiplyAlpha: 'none'`,
`colorSpaceConversion: 'none'`) and the renderer uploads the bitmap with
`copyExternalImageToTexture`. The port decodes in Rust instead, in
[`TextureLoader`](../src/loaders/texture_loader.rs), and a decoder is only
taken when it gives the texels Chromium gives.

**WebP** goes through `image-webp`. `tests/loaders_webp.rs` runs Chromium's own
decode and upload (`tools/image_reference.mjs`, in the headless Chrome three's
`npm ci` downloads) over every WebP image in the examples — 64 images in eight
GLBs: lossy, lossy with an `ALPH` plane, and lossless — and requires every
texel to be equal. They are, with no tolerance. `EXT_texture_webp` is in
`SUPPORTED_EXTENSIONS`, and a texture carrying it samples the extension's
`source`, never its own fallback `source`, as `GLTFTextureWebPExtension` does.

### 30.1 Divergences

* **AVIF is not decoded.** `EXT_texture_avif` is not in `SUPPORTED_EXTENSIONS`,
  so a file that *requires* it (`AVIFTest/forest_house.glb`, the only one in
  the examples) is refused with `UnsupportedRequiredExtension`, where Chrome
  would decode it. A file that only *uses* it gets the texture's fallback
  `source`, which is what three does in a browser without AVIF. An AVIF image
  reached any other way is an error that names AVIF, not a JPEG error. No
  pure-Rust AV1 decoder is fit yet: `rav1d` (and its `re_rav1d` fork) do not
  compile for wasm32-unknown-unknown; `avif-rust` 0.0.7 compiles everywhere
  but refuses 2 of forest_house's 12 images ("too many padding bits"), which
  dav1d decodes; `rav1d-safe` and `zenavif` are AGPL; `avif-decode` is `rav1d`
  underneath and needs Rust 1.98; `oxideav-av1` is a scaffold.
* **An animated WebP gives its first frame**, which is what `createImageBitmap`
  gives too; no three.js asset is animated, so this is untested.

## 31. `Data3DTexture` and storage textures — `webgpu_compute_texture`, `webgpu_volume_perlin`

Issue #166. Two texture kinds and the node plumbing around them:

* `Texture::storage( w, h )` is three's `StorageTexture`: no image, written by
  a kernel through `textureStore()`, sampled afterwards like any texture.
* `Data3DTexture` (`src/textures/data3d_texture.rs`) is three's
  `Data3DTexture`, and `Data3DTexture::storage( w, h, d )` its
  `Storage3DTexture`. They share a type because a `Storage3DTexture` *is* a
  3-D texture with `isStorageTexture` set, and the renderer path is the same.

`webgpu_compute_texture` grades the 2-D storage path and
`webgpu_volume_perlin` the sampled 3-D path. `webgpu_compute_texture_3d`
grades the compute-written volume. `tests/nodes_texture_wgsl.rs` builds a kernel that writes one
and a material that samples it, and validates both modules with naga.

### 31.1 A storage binding is a different binding

`storageTexture( t )` and `texture( t )` of the same texture are two bindings
in three: `NodeStorageTexture` versus `NodeSampledTexture`, with different
layout entries and, in `WebGPUBindingUtils`, different views. The port keys a
texture binding by `(texture id, is_storage_binding)` in the builder and by
`(texture id, view dimension, storage)` in the renderer's view cache, so a
material that samples the texture a kernel writes gets its own view and
sampler.

The declaration is `texture_storage_2d<format, access>` (or `_3d`), with the
format from the texture (`wgsl::storage_format()`, which panics on a format
WGSL cannot store) and the access from the node. Outside a compute stage
three's `getNodeAccess()` forces `read` whatever the node says, and so does
the port (`TextureKind::declaration`), because a fragment or vertex stage cannot
declare a writable storage texture without a feature the ladder does not ask
for.

`textureStore( t, uvec2( posX, posY ), value )` is a statement, not a value:
`Node::TextureStore` pushes `textureStore( t, vec2<u32>( … ), … );` and
returns nothing to its reader. The coordinate is converted to `vec2<u32>` /
`vec3<u32>` as `generateTextureStore()` does.

### 31.2 The storage view has one mip, and a store makes the chain stale

A `StorageTexture` keeps `generateMipmaps = true`, so it is allocated with its
full chain (a 512² texture has ten levels), but WebGPU only binds one level as
a storage texture: `WebGPUBindingUtils` gives a storage binding a view with
`mipLevelCount: 1`. The port does the same (`mip_level_count:
storage.then_some(1)`).

The kernel writes level 0 only. Three then rebuilds the chain from it:
`Bindings._update()` marks a storage texture `needsMipmap` when it is bound
for a store, and the next time the texture is bound as an ordinary sampled
texture it generates the mips first. The port carries the same flag on its
2-D texture entry (`needs_mipmap`), set when a `Storage` binding is built and
cleared by `update_storage_mipmaps()` when a sampled binding next asks for the
view. This is the whole of `webgpu_compute_texture`'s frame: the plane is
minified, `LinearFilter` picks the nearest mip, and without the rebuild it
reads a zero-filled level 1 (15876 of 100000 pixels, most of the plane black).

A storage texture is created with `STORAGE_BINDING` added to its usages and is
never uploaded, and it is checked against
`format.guaranteed_format_features( device.features() )` before it is created
(`assert_storage_format`), with a panic that names the format. That is the
wasm32 concern the issue raises: Vulkan adapters report storage support for
formats a browser's WebGPU does not guarantee (`r8unorm`, and `bgra8unorm`
without a feature, among others), so a check against the adapter would pass
on the desktop and fail as a validation error on the web. The guaranteed set
is what wgpu promises on every backend, so a format that passes here passes
in the browser too. Both rungs use `rgba8unorm`; the pingpong page's
`rgba16float` is in the set as well.

Compute bind groups now take textures and samplers as well as buffers, through
the same `texture_view()` the render path uses.

### 31.3 `Data3DTexture` and `texture3D()`

`Data3DTexture` defaults to `NearestFilter` and `ClampToEdgeWrapping` on all
three axes, as three's does, and uploads its bytes as one `D3` texture with
`mipmaps` never generated (three's `generateMipmaps = false`). Its sampler key
adds the `r` wrap.

`texture3D( t, null, level )` is `Texture3DNode`: `sample( uv )` is
`textureSampleLevel( t, s, uv, level )`, and `.r` on it builds the node as a
`float`, which the builder writes as a `.x` on the sample, as three does.
`normal( uv )` is `Texture3DNode.normal()`: the central difference over six
taps at `±0.01`, emitted as three emits it — six nested `If`s, each tap a
var, and a normalised difference. Three has a second path for an
unfilterable volume (`textureLoad` against `textureDimensions`, no sampler);
no page on the ladder samples a `NearestFilter` volume, so the builder asserts
instead of porting it. A sampler-less `textureSampleLevel` would be a shader
compile error, not a wrong picture, so the assertion is the honest failure.

`webgpu_volume_perlin` sets `LinearFilter` on both filters, which makes it
filterable: `texture_3d<f32>` with a filtering sampler.

### 31.4 `Loop( { type: 'float' } )`, `Break()` and `bool` uniforms

`RaymarchingBox` (`src/addons/raymarching.rs`) needs three things the node
system did not have:

* **a float loop with a step.** `loop_float( name, start, end, update, body )`
  is `Loop( { type: 'float', start, end, update } )`: `for ( var i : f32 =
  start; i < end; i += update )`. `update` is a node, here the step size var.
* **`Break()`**, as `break_loop()`: a statement that emits `break;`.
* **a `bool` uniform.** `uniform( true )` is `refine` in the page. WGSL has no
  host-shareable `bool`, so three stores it as a `u32` member of the object
  struct and reads it back as `bool( object.nodeUniformN )`, into a var at the
  first read. The port does the same, and `programs.rs` writes the member
  through its existing `u32` path, as `0` / `1`.

`boolean( v )` is `bool( v )` of a literal, for the `false` / `true` the
raymarcher assigns to its hit flag.

### 31.5 What the WGSL gate compares

`tests/nodes_texture_wgsl.rs` compares:

* `webgpu_compute_texture`'s kernel as a whole module;
* its material's uniform block and flow;
* `webgpu_volume_perlin`'s fragment uniform block and flow (the slab test,
  the float loop, the bisection with its two `select`s, `normal()`'s nested
  `If`s, `break`);
* the vertex stage's two ray varyings, by expression.

Three §8 entries come from these dumps: "Usage-promoted temps",
"Whitespace-only lines" and the two unread `vec3` privates. The same file pins
`ImprovedNoise`'s volume: a checksum over all 2 097 152 bytes, computed by
running the page's fill under Node against three's `ImprovedNoise.js`. That
fill writes into a `Uint8Array`, whose `ToUint8` wraps rather than clamps, so a
noise value of exactly 1 becomes 0, not 255. `volume_data()` wraps the same
way (`trunc` then `rem_euclid( 256 )`).

### 31.6 What was left out

* **`webgpu_compute_texture_pingpong`** now runs both compute passes.
  The original grader freezes the clock and seeds `Math.random()`, but the
  noise hash still amplifies differences in GPU `sin`. On M4 both ports
  missed the same 11,169 reference pixels. Their scaled RGB frames agreed
  exactly. The [readback test](verification.md#check-the-gpu-blur) checks
  the blur and frame order without assuming a portable noise pattern.
* **`webgpu_compute_texture_3d`.** The [cloud example](verification.md#compute-generated-clouds)
  combines a compute-written `Storage3DTexture`, MaterialX noise and a
  raymarch over an sRGB sky. Its 125,000 workgroups span two rows on
  devices with a limit of 65,535. The dispatch uses the device limit and
  the shader checks the flattened index against an exact `u32` count.
* **The unfilterable 3-D sample** (§31.3) and **`RenderTarget3D`** and
  **KTX2** volumes, the last two out of the issue's scope.

## 32. Shadow filters, `filterNode` / `shadowNode`, and VSM (`webgpu_shadowmap_vsm`, `webgpu_shadowmap_pointlight`)

`ShadowNode.setupShadow()` picks the filter as `shadow.filterNode ||
_shadowFilterLib[ renderer.shadowMap.type ]`, over `[ BasicShadowFilter,
PCFShadowFilter, null, VSMShadowFilter ]`. The port spells that
`ShadowFilter::of( type, filter_node )` in `src/lights/shadow_filter.rs`, with
`Renderer::shadow_map_type` (`ShadowMapType::{Basic, Pcf, PcfSoft, Vsm}`,
where `PcfSoft` resolves to `Pcf` as `Renderer.render()` rewrites it) and
`LightShadow::{filter_node, shadow_node}`.

### 32.1 What each type changes besides the filter

* **The depth texture's filtering.** Linear for PCF (the compare sampler
  interpolates), Nearest for Basic and VSM. The cube depth texture follows
  the same rule, which is why the `CubeDepth` sampler now reads the texture's
  own filters instead of a hard-coded Linear.
* **VSM (non-point lights).** There is no compare sampler. Two `RGFormat` /
  `HalfFloatType` targets with no depth buffer (`VSMVertical`,
  `VSMHorizontal`) get one `QuadMesh` pass each (`vsm_pass_vertical`,
  `vsm_pass_horizontal`), and the lit material's `VSMShadowFilter` reads the
  second target's `( mean, stdDev )`. The passes read `radius`,
  `blurSamples` and `mapSize` through the same `Shadow*( index )` render
  uniforms the lit material uses.
* **VSM's shadow pass.** The override material keeps `material.side` instead
  of `_shadowSide[ side ]`. `receiveShadow` objects are drawn into the map too
  (the `renderObject` function `ShadowNode` installs). Both apply to point
  lights under VSM as well, because the shadow pass does not know the light
  kind.
* **Point lights** use `BasicPointShadowFilter` when the type is Basic and
  `PointShadowFilter` otherwise, **VSM included**: `PointShadowNode` has no
  VSM path, so a VSM renderer gets PCF on its point lights. Reproduced.

### 32.2 An `RGFormat` texture is a `vec2` node

`NodeUtils.getTextureType()` types a texture node by its format's component
count. The port now does this for two-channel formats (`tsl::texture`,
`tsl::texture_uv`): the node is `Type::Vec2`, and the builder appends `.xy` to
the fetch, so the value is cached as `nodeVarN : vec2<f32> = textureSample(
… ).xy`, as in three's `VSMHorizontal` module and in `VSMShadowFilter`'s
`distribution`. The DFG LUT is `Rg16Float` too, so every physical material's
`dfg` sample moved from a `vec4` var read as `nodeVarN.xy.x` to three's own
`vec2` var read as `nodeVarN.x`. The arithmetic is identical and no rung moved.
Red-only formats stay `vec4` until a rung needs three's `float` typing.

### 32.3 `NodeBuilder.getOutputType()` for an RG target

A pass into an RG target declares `@location( 0 ) color : vec2<f32>` and
writes a `vec2` (`NodeBuilder::with_output_components`). The renderer keys the
program on the target's component count, because the same material drawn into
an RGBA target is a different module.

### 32.4 `alphaMap` and `alphaTest`

`webgpu_shadowmap_pointlight` needed both. `MaterialNode.OPACITY` with an
`alphaMap` is `opacity * texture( alphaMap )`, a `vec4` product, which the
`DiffuseColor.w` assign narrows to `.x`. Three's dump reads `( vec4<f32>(
DiffuseColor.w ) * ( vec4<f32>( opacity ) * texel ) ).x`, and so does the
port's. `alphaTest > 0` discards against the `materialAlphaTest` object
uniform, with `alphaTestNode` still taking precedence. The shadow pass copies
both onto its override material (`overrideMaterial.alphaTest` /
`.alphaMap`), so the cut-away bands cast no shadow. The override keeps its own
`opacity` of 1.

### 32.5 Divergences

* **`filterNode`'s signature.** Three calls `filterNode( { depthTexture,
  shadowCoord, shadow, depthLayer } )`, and for point lights `{ depthTexture,
  bd3D, dp, shadow }`. The port's hook is a Rust closure
  (`ShadowFilterFn`) over `ShadowFilterInputs { index, map, shadow_coord, dp
  }`. `index` stands in for `shadow`, because the light's shadow uniforms
  (`radius`, `mapSize`, …) are addressed by light index. A point light's
  `bd3D` arrives as `shadow_coord`. There is no `depthLayer`, because array
  and CSM shadows are out of scope.
* **`shadowNode`** is a `NodeRef` that replaces the whole `ShadowNode` for
  that light. It is still gated on `castShadow`, `receiveShadow` and
  `shadowMap.enabled`, no map is rendered, and no shadow position is pushed,
  exactly as `AnalyticLightNode` does it.
* **No `material.shadowSide`.** The override side is `_shadowSide[ side ]`,
  or `side` under VSM. A material that sets `shadowSide` would need the field.
* **`PCFSoftShadowMap` resolves silently.** Three logs a deprecation warning.
* **Var numbering in `VSMVertical`.** Three numbers the `textureLoad` result
  before the `textureDimensions` temp, and the port the other way round. This
  is the §24.6 class.
* **Fog in `webgpu_shadowmap_vsm`.** `new THREE.Fog()` is spelt as the
  constant `fog( color, rangeFogFactor( near, far ) )` node, as in
  `webgpu_shadowmap`. The colour and range are literals where three reads
  uniforms.
* Everything else in the lit modules is §8's `toConst` / var class and the
  uniform-slot numbering. The filter bodies line up statement for statement:
  `VSMShadowFilter`'s `step`, the `!= 1.0` branch, and the Chebyshev bound
  remapped by `( p - 0.3 ) / 0.65`.

## 33. Indirect draws, struct storage, atomics and workgroup memory (`webgpu_struct_drawindirect`, `webgpu_particles`)

Issue #167. The compute stage of §11 wrote flat arrays over a flat index. This
section adds what the rest of three's compute examples build on: a buffer the
GPU both computes into and draws from, typed views of it, atomics, and memory
shared inside a workgroup.

### 33.1 `IndirectStorageBufferAttribute` and the indirect draw

`IndirectStorageBufferAttribute::new( words, item_size )` is a `u32` array
with its own `BufferId`. The renderer creates one GPU buffer for it, with
`STORAGE | INDIRECT | COPY_SRC | COPY_DST` usage, keyed by that id. A kernel
that binds the attribute as storage and a draw that reads it as arguments
therefore use the same buffer, which is the whole point of the class.

`BufferGeometry::set_indirect( attr )` is `geometry.setIndirect( attr )`. A
draw whose geometry has one calls `draw_indexed_indirect` (indexed geometry)
or `draw_indirect` at offset 0, in place of the direct draw. The arguments
are WebGPU's: `[ vertexCount, instanceCount, firstVertex, firstInstance ]`,
or `[ indexCount, instanceCount, firstIndex, baseVertex, firstInstance ]`
when indexed.

`renderer.info()` records the CPU-side counts for an indirect draw, as
three's `WebGPUBackend.draw()` does (`info.update( object, vertexCount,
instanceCount )` after the indirect branch). What the GPU actually drew is
not known on the CPU, so neither counts it. `Renderer::read_indirect_buffer()`
reads the arguments back, for tests.

`Renderer::compute_indirect( flow, attr )` is `computeIndirect`: the dispatch
size comes from the attribute's first three words.

Two smaller pieces ride along:

* **`BufferGeometry::instance_count`** and
  **`BufferAttribute::new_instanced()`** (`InstancedBufferGeometry` and
  `InstancedBufferAttribute`). An instanced attribute's vertex buffer steps
  per instance. The program's cache key includes which attributes are
  instanced, because the same material on a plain geometry needs a
  per-vertex layout.
* **`Mesh.count`**. `SpriteNodeMaterial` draws `count` instances of a plain
  mesh with no `InstancedMesh`, as `webgpu_particles` does.

### 33.2 `struct` storage

`struct_type( name, members )` is `struct( { … }, name )`, and
`storage_struct( &attr, layout )` is `storage( attr, structType )`.
`.get( member )` reads one member.

```wgsl
// structs

struct DrawBuffer {
	vertexCount : u32,
	instanceCount : atomic< u32 >,
	firstVertex : u32,
	firstInstance : u32,
	offset : u32
};


// uniforms
@binding( 0 ) @group( 0 ) var<storage, read_write> NodeBuffer_0 : DrawBuffer;
```

These are three's spellings, reproduced exactly: the `// structs` section
of a compute module, a struct binding declared on one line, and
`atomic< u32 >` with spaces for a struct member. (An array of atomics is
`array< atomic<u32> >`, without them.) The layout has to be all 4-byte
members whose count matches the attribute's `item_size`; `storage_struct`
asserts both, because a mismatch would be a buffer the kernel reads past.

### 33.3 Atomics

`atomic_store`, `atomic_add`, `atomic_sub`, `atomic_max`, `atomic_min`,
`atomic_and`, `atomic_or`, `atomic_xor` and `atomic_load` take a pointer node:
an atomic struct member, an element of `StorageArray::to_atomic()`, or an
element of `WorkgroupArray::to_atomic()`. `AtomicFunctionNode` has two
spellings, and the port follows its rule:

* a call that is itself a statement of the flow, and is not used anywhere
  else, is a bare `atomicAdd( &…, 1u );`. This is three's
  `parents[ 0 ].isStackNode` test, which the builder answers with the key of
  the statement it is generating (`generate_statement`);
* anything else is a `let nodeConstN = atomicAdd( … );` whose name is the
  value.

A float value stored into a `u32` atomic is wrapped in `u32( … )`, as three's
`AtomicFunctionNode` does.

### 33.4 Workgroup memory and the compute builtins

`workgroup_array( ty, count )` is `workgroupArray( type, count )`. It declares
`var<workgroup> WorkgroupArray_N: array< u32, 64 >;` under `// locals`, and
`.element( i )` indexes it. `workgroup_barrier()` and `storage_barrier()` are
the bare statements. `invocation_local_index()`, `workgroup_id()`,
`local_id()`, `global_id()` and `num_workgroups()` are the compute builtins.
A kernel that reads `invocationLocalIndex` gets
`@builtin( local_invocation_index ) invocationLocalIndex : u32` first among
its entry point's parameters, where three puts it. Reading any of them
outside a compute kernel is a panic that names it.

The storage buffers of a stage are now declared before its uniform structs,
which is three's order (`m04` above has the struct binding, then
`objectStruct`). Every earlier WGSL gate still passes with it.

### 33.5 The varying a vertex stage reassigns

`positionLocal` is a varying (§1), and `setupPosition()` assigns
`positionNode` to it. Three's vertex stage writes every assignment to a
varying straight into `varyings.positionLocal`. The port's vertex stage holds
the value in a private var until the fragment stage asks for the varying. It
then wrote `varyings.positionLocal = position`, the unmoved geometry position.
It now writes the var's current value when the vertex stage has assigned to
it (`reassigned_varyings` in the builder). `webgpu_particles`' smoke colour
reads `positionLocal.y`, which is how this came up.

### 33.6 What the images cannot grade

Both rungs graded here have frames that do not show the feature.
`webgpu_struct_drawindirect` draws before its kernels run, so its graded
frame is the background. `webgpu_particles` is pinned to a time at which
every sprite's opacity is 0. Their progress notes list the WGSL and GPU
gates that stand in for the image. `tests/renderer_compute_indirect.rs` also
checks atomics, workgroup memory and an indirect dispatch in small kernels
whose answers are known in closed form.

`webgpu_compute_reduce`, the issue's third candidate, is not a rung. Its page
runs two renderers on two half-width canvases under a DOM thread display, and
its later reductions use `subgroupAdd`, which #167 leaves out with the rest
of the subgroup functions. Its workgroup-memory kernels are the source of
the spellings §33.4 asserts.

`texture.sample( uv ).offset( o ).gather( c )` is `SampleMode::Gather {
component, offset }` (`tsl::texture_gather`), and the same on a
`DepthTexture` with `.compare( z )` is `SampleMode::GatherCompare { compare,
offset }` (`tsl::depth_texture_gather_compare`), emitted as
`generateTextureGather()` / `generateTextureGatherCompare()` write them:
`textureGather( c, t, t_sampler, uv, offset )` and `textureGatherCompare( t,
t_sampler, uv, z, offset )`, the component built as an `int`, the offset as
an `ivec2` and the reference as a `float`. Both read mip level 0 and ignore
the texture's filters. Three drops the space before the closing parenthesis
when there is no offset, and so does the port. The depth form binds the
comparison sampler `shadow_map_compare` binds (`LessEqualCompare`), the one
`compareFunction` `webgpu_texturegather` sets; the port's `DepthTexture`
carries no `compareFunction` of its own.

One quirk kept: `TextureNode.generate()` types a gather's snippet from
`texture.type`, and a `DepthTexture` is `UnsignedIntType` by default, so three
takes the compare's result for a `uvec4` and formats it into the node's
`vec4`, writing `vec4<f32>( textureGatherCompare( … ) )` — a no-op cast. The
port writes the same cast when the depth texture's type is `UnsignedInt`.
`webgpu_texturegather`'s `m04` fragment matches from `// flow` to
`DiffuseColor = ` after renumbering
(`tests/nodes_texture_wgsl.rs::texturegather_fragment_matches_three`).

### Divergences specific to this section

The two new classes are in §8: one flat `instanceIndex` varying per
`range()`, and `varyings.positionLocal` written once from the var. Compute
modules also have the subgroup omission and the banner that §8 already
lists. Apart from those, both of `webgpu_struct_drawindirect`'s kernels
match three's dump line for line once generated names are renumbered.

[`Renderer::draw`]: ../src/renderer/mod.rs
[`materials::transmission`]: ../src/materials/transmission.rs
[`tsl::with_tangent_attribute`]: ../src/nodes/tsl.rs
[`tsl::bent_normal_view`]: ../src/nodes/tsl.rs
[`Scene::background_blurriness`]: ../src/objects/scene.rs

## 34. `webgpu_clearcoat` — the direct clearcoat lobe, and the coat's own normal

Four `MeshPhysicalMaterial` spheres with `clearcoat = 1`, the Pisa HDR cube as
background and (PMREM-filtered) environment, and one `PointLight` of intensity
30. It is the first graded page that lights a clearcoat: every earlier
clearcoat on the ladder (the barn lamp, §26) sat in a scene with no lights, so
only the coat's indirect half had ever run. Issue #171.

| sphere | base | coat normal | three's program |
| --- | --- | --- | --- |
| car paint | blue, metalness 0.9, `FlakesTexture` normal map at 0.15 | none | `m10` |
| fibers | carbon colour map and normal map, tiled 10× | none | `m12` |
| golf | golf-ball normal map | `Scratched_gold` normal map, scale `( 2, -2 )` | `m14` |
| red | water normal map at 0.15, metalness 1 | the same `Scratched_gold` map | `m14` |

### 34.1 `direct()`'s clearcoat branch

`PhysicalLightingModel.direct()` runs, between the sheen block and the base
lobes,

```js
const dotNLcc = clearcoatNormalView.dot( lightDirection ).clamp();
const ccIrradiance = dotNLcc.mul( lightColor );
this.clearcoatSpecularDirect.addAssign( ccIrradiance.mul( BRDF_GGX( { lightDirection,
    f0: clearcoatF0, f90: clearcoatF90, roughness: clearcoatRoughness,
    normalView: clearcoatNormalView } ) ) );
```

with `clearcoatF0 = vec3( 0.04 )` and `clearcoatF90 = 1`. The port's
`BRDF_GGX` used to read `roughness` and `normalView` directly; it is now
`physical::brdf_ggx_on( L, f0, f90, roughness, normal )`, with `brdf_ggx` the
default-argument call. `finish()` already blended `clearcoatSpecularDirect` in
through `Fcc`; the accumulator had simply never been written.

`irradiance` is a var (`nodeVar4` in `m10`) whenever clearcoat is on, as it is
with sheen: in three it is always `.toVar()`, and the port keeps it inline only
where no dump shows the var.

### 34.2 `clearcoatNormalView` without a clearcoat normal map is the *geometric* normal

`MaterialNode.CLEARCOAT_NORMAL` is `normalView` when the material has no
`clearcoatNormalMap`, but it is evaluated inside the `NORMAL` sub-build, where
`normalView` is `NORMAL_normalView` — the normal *before* the material's own
normal map. So the coat is smooth over a bumpy base: `m10` and `m12` both read
`clearcoatNormalView = NORMAL_normalView;`. The port had it as the outer,
normal-mapped `normalView`, which was invisible until a sphere had a normal
map and a coat without one; on this page it put the carbon weave into the
coat's reflection and highlight (141 pixels over the limit). Fixed in
`tsl::clearcoat_normal_view`. The barn lamp has a clearcoat normal map, so it
never took this branch.

### 34.3 `FlakesTexture`

`examples/jsm/textures/FlakesTexture.js` paints 4000 random round flakes on a
2D canvas. The port rasterises the same fills into RGBA8
(`addons::textures::FlakesTexture`), drawing from the grader's seeded
`Math.random()` after the inspector's five draws — the flakes are made in the
HDR loader's callback, after `init()` has built the inspector. The fill colour
is CSS-rounded, as the canvas parses it. The flake rim is antialiased with a
one-pixel distance ramp, the only approximation: against the canvas Chrome
paints (read back from the page, not from the screenshot) every flake interior
is exact and the mean difference is 0.7 levels in 255.

### 34.4 What the pixels found

| state | different pixels (of 100000) |
| --- | --- |
| direct lobe, coat normal = normal-mapped `normalView` | 141 |
| direct lobe, coat normal = `NORMAL_normalView` | **4** |

### 34.5 Divergences

* **Where `clearcoatNormalView` is assigned.** Three assigns it at its first
  read, inside the light loop after `irradiance`; the port assigns it right
  after `normalView`, before the loop. Both are straight-line assignments of
  the same value ahead of every read. Listed in §8.
* **`irradiance` after the clearcoat statement.** The port emits the
  `irradiance` var's assignment after `clearcoatSpecularDirect +=` rather than
  before it; nothing in the clearcoat statement reads it.
* Otherwise `m10`, `m12` and `m14` match `dump_wgsl`'s `clearcoat_car_paint`,
  `clearcoat_fibers` and `clearcoat_golf` statement for statement, modulo the
  naming classes §8 lists (`let nodeConstN` vs `nodeVarN`, uniform numbering).

## 35. Curves, shapes and `Flow` (`webgpu_modifier_curve`, issue #170)

`src/extras/` ports three's `Curve` family, `Path` / `Shape` / `ShapePath`,
`ShapeUtils` and Earcut. `src/geometries/` adds `ShapeGeometry`,
`ExtrudeGeometry` and `TubeGeometry`. On top of those sit `FontLoader` /
`TextGeometry` and `CurveModifierGPU`'s `Flow`. The geometry side is all `f64`,
in three's expression order, and `tests/geometries_shape_oracle.rs` checks it
against three's own output (from `tools/geometry_reference.mjs`) to 1e-6. The
spline texture is checked half-float for half-float. The node side adds only
`NodeRef::remap` (a `RemapNode` without `doClamp`, unfolded as three emits it)
and `Mesh::count`.

### 35.1 `Flow`'s shader

`positionNode` is three's `Fn()`, written as a `block` that assigns `mt` and
the `curveNormal` varying and then yields the bent position. `normalNode` is
`varyingProperty( 'vec3', 'curveNormal' )`. The generated WGSL matches three's
dump apart from `var` placement: the port declares `worldPos` inside the
`select` branch and again later. It is cosmetic and changes no value, like
§8's "Declaration order" and "Property-assignment temps". The texture reads are `textureSampleLevel( …, 0 )` in both.

### Divergences specific to this section

* **No arc-length cache on the leaf curves.** `Curve.getLengths()` memoises
  into `cacheArcLengths`. The port's leaf curves take `&self` and recompute
  on every call. The result is identical and only the cost differs.
  `CurvePath` keeps both of three's caches (see the next item).
* **`CurvePath`'s stale arc lengths, reproduced.** `cacheArcLengths` survives
  adding a curve, in three as here. `getPointAt` after a later `lineTo`
  therefore maps through the old path's lengths until `updateArcLengths()` is
  called.
* **`CurvePath::get_point` panics past the end** where three returns `null`.
  `ShapePath` likewise panics where three would throw on a `null`
  `currentPath`.
* **Frenet frames of a 2D curve are planar (`z = 0`).** three copies a
  `Vector2` tangent into a `Vector3`, which leaves `z` `undefined`, and the
  frames come out `NaN`. Nothing depends on them.
* **`TubeGeometry` takes 3D paths only.** Given a 2D path, three fills its
  buffers with `NaN`.
* **`UvGenerator` has no geometry argument.** three passes the half-built
  geometry first. `WorldUVGenerator` ignores it, and the port has nothing to
  read from it.
* **`Mesh::count`.** In three this is not a `Mesh` property. A page sets it
  ad hoc, and `RenderObject.getInstanceCount()` reads it off any object. Here
  it is an `Option<usize>` field, where `None` is `undefined`.
* **`Flow`'s `wrapY` typo, reproduced.** Upstream sets `wrapS` and then
  `wrapY` (not a `Texture` property), so the spline texture repeats in `s` and
  clamps in `t`. The port does the same.
* **`Flow` bends one mesh.** Upstream clones an `Object3D` and patches every
  `Mesh` / `InstancedMesh` under it. The port has no generic scene-graph
  clone, so `Flow::new` takes a geometry and a material and builds the single
  mesh. That covers every use the examples make of it.
* **`arcLengthDivisions` through an adapter.** `updateSplineTexture` mutates
  the caller's `curve.arcLengthDivisions`. The port's curves have no such
  field (`CatmullRomCurve3` has the trait default of 200), so a private
  `ArcLengthDivisions` wrapper presents the curve with 512 divisions instead.
  The caller's curve is left unchanged afterwards, where three's keeps 512.
* **A glyph the font lacks, with no `?` to fall back on, is skipped.** three
  logs and then throws on `ret.offsetX`.
* **No `TransformControls` on the page.** `webgpu_modifier_curve`'s handles
  cannot be dragged: `addons::controls::TransformControls` exists but the page
  does not wire it up yet. The graded frame never shows the gizmo.

## 36. `NodeCache`: one parent-chained cache for per-build data (issue #156)

Two rungs taught the builder the same rule on their own. The display nodes
(#148) found that a `Block` read twice, as `renderOutput()` reads its colour's
`.xyz` and `.w`, emitted its statements twice. They also found that each
nearest `textureLoad` declared its own `textureDimensions` var where three
shares one per texture per scope. MaterialX (#151) found the first of these
again in the raging sea's `elevation`, one inlined `Fn()` read by
`emissiveNode` and by `normalNode`. Both fixes wrote into the var cache,
which was a `Vec<HashMap<usize, String>>` per stage and another per layout
`fn`. The texture-size entry was keyed by hashing `("textureDimensions",
name)` into the same `usize` space as node addresses.

The builder now has three's shape instead. `NodeCache` (`NodeCache.js`) is a
map with an optional parent: `get` falls through to the parent, and `set`
writes only to the cache it is called on.

* **What it holds.** The key is a `CacheKey` enum. `Node(key)` is a node's
  generated snippet: the var, `let`, `if` result or block result it left.
  `TextureDimensions(name)` is `generateTextureDimension()`'s
  `textureData.dimensionsSnippet` for one texture binding. The two can no
  longer collide.
* **Where it lives.** Each stage owns one, and so does each layout `fn` body.
  A `fn` body's cache has no parent, because it sees nothing of its caller.
* **Scopes are children.** Opening a block (an `If` arm, a loop body, a
  `select` arm) makes the current cache a child of itself, and closing the
  block restores the parent. A snippet built before the arm is visible inside
  it. One built inside the arm is visible to the rest of the arm and not
  after it. A sibling arm builds its own. This is what the scope stack did
  before; the change is only in the shape.

This is step (1) of #155's plan. `isolate( node )` will be a node that swaps
in a child with or without a parent (`getCacheFromNode( node, parent )`),
and `subBuild` layers will join the key. Neither is added here, because no
rung needs them yet.

Nothing generated changed. `dump_wgsl`'s output is byte-identical before and
after, apart from one pointer printed in a `Debug` of an `ObjectUpdate`
closure. Every `tests/nodes_*` gate passes unchanged, and so does the full
ladder.

## 37. View offsets on both cameras, and render-pipeline hooks (issue #164)

The groundwork TRAA (#165) needs, from #154 decisions 2 and 3. No rung.

* **`set_view_offset` / `clear_view_offset` on `RenderCamera`.** Both of
  three's cameras have them, so a hook or pass node can jitter whichever
  camera it holds. `OrthographicCamera` gains `view: Option<CameraView>` and
  three's `updateProjectionMatrix()` branch: `scaleW = ( right - left ) /
  fullWidth / zoom`, then the window's planes. Unlike the perspective camera,
  the orthographic one leaves `aspect` alone because it has none.
  `tests/cameras_orthographic_camera.rs` ports three's QUnit file. That file
  has no view-offset case, so the offset tests compare against matrices three
  printed under node, and they match bit for bit.
* **`RenderPipeline::on_before_render` / `on_after_render`.** These are
  three's `OnBeforeRenderPipeline` / `OnAfterRenderPipeline`, typed
  `Box<dyn FnMut(&mut Renderer)>`. Before-hooks run after the output node is
  reassigned and before the renderer's tone mapping is neutralised.
  After-hooks run once it is restored. Within each list, hooks run in the
  order they were added. `tests/renderer_pipeline_hooks.rs` (GPU) checks the
  order against the draw count.
* **Divergence: hooks outlive a rebuild.** three collects the callbacks from
  `EventNode`s while the quad material builds, into a context that
  `_updateContext()` recreates, so a new `outputNode` drops them. The port has
  no builder context to collect into. The node that needs a hook adds it when
  it is built, and it stays for the pipeline's life.
* **`SsaaPassNode` is unchanged.** It jitters once per sample inside its own
  `render`, not once per pipeline render, so the hooks do not fit it. It
  still reads `PerspectiveCamera.view` directly.

## 38. `BuildContext`: one stack for `builder.context` (issue #160)

Eight thread-locals in `tsl.rs` held `builder.context` one key at a time.
Each had its own `with_…` function that swapped a value in and restored the
old one afterwards. #155 §2 lists them: `SUB_BUILD`, `OVERRIDE_NODES`,
`NORMAL_VALUE`, `FLAT_SHADING`, `MATERIAL_SIDE`, `HAS_TANGENT`,
`POSITION_VIEW_VALUE` and `CLEARCOAT_NORMAL_VALUE`. They are now fields of
one struct, `BuildContext` in `src/nodes/builder.rs`, kept on one stack.

| was | `BuildContext` field | three |
|---|---|---|
| `SUB_BUILD` | `sub_build` | `builder.subBuildLayers` (one layer deep) |
| `OVERRIDE_NODES` | `override_nodes` | `context.overrideNodes` (§27) |
| `NORMAL_VALUE` | `setup_normal` | `context.setupNormal` (§7) |
| `FLAT_SHADING` | `flat_shading` | `builder.isFlatShading()` |
| `MATERIAL_SIDE` | `material_side` | `builder.material.side` |
| `HAS_TANGENT` | `has_tangent` | `builder.geometry.hasAttribute( 'tangent' )` |
| `POSITION_VIEW_VALUE` | `setup_position_view` | `context.setupPositionView` |
| `CLEARCOAT_NORMAL_VALUE` | `setup_clearcoat_normal` | `context.setupClearcoatNormal` |

Core keys are typed fields. Addon keys will go in `extra`, a
`HashMap<&'static str, NodeRef>` (#155 decision 6), which nothing reads yet.
Three of the fields are not `builder.context` keys in three: the layer, the
flat-shading flag and the tangent flag live on the builder, its material and
its geometry. They are here because they have the same lifetime and the same
readers.

`push_context( |cx| … )` is `ContextNode`'s setup. It copies the top entry,
lets the caller change the keys it sets, pushes the copy and returns a
`ContextGuard`, which pops it when dropped. `current_context( |cx| … )` reads
the top entry, or the default one when nothing has been pushed. The `with_…`
functions keep their signatures and are each a push and a call now. The
change is that one stack holds all the keys, so a scope restores all of them
in one pop, and #161's `context( node, { … } )` has a place to push to.

**The stack is a thread-local beside the builder, not a field of it.** Three
calls `NodeMaterial.setup()` from inside `builder.build()`, so the context
object can live on the builder. The port builds the flow in
`materials::setup()` first and creates the `NodeBuilder` afterwards
(`Renderer::node_builder_state`), so there is no builder to hold it while the
keys are being read. Merging the two phases is a bigger change than this
issue. The stack is empty between material setups, and because the guard
pops on drop, a panic inside one setup can no longer leave its keys
installed for the next build on that thread.

**Not moved.** The accessor memo maps (`NORMAL_VIEW`, `TANGENT_VIEW`,
`NORMAL_WORLD`, `POSITION_VIEW`, `CLEARCOAT_NORMAL_VIEW`, …) and the
singleton `Lazy` cells stay thread-locals. They are process-wide
memoisation keyed on context values, not context: they give two builds with
the same context the same node, as three's per-build `nodeData` gives one
build one node. #155 proposes keying them on a hash of the context; that is
left for when `context()` can install arbitrary keys.

Nothing generated changed. `dump_wgsl`'s output is identical after each of
the eight migrations, apart from the one `ObjectUpdate` pointer noted in §36.
Every `tests/nodes_*` gate passes unchanged, and so does the full ladder.

## 40. A user `LightingModel` and `ArrayCamera` (`webgpu_lights_custom`, `webgpu_camera_array`)

### 40.1 `LightingModel` as a trait

`webgpu_lights_custom` subclasses `THREE.LightingModel` and hands the instance
to a material through `lights( [ … ] ).context( { lightingModel } )`.
`src/materials/lighting_model.rs` ports the base class as a trait:

* `start()`, `direct()`, `indirect()` and `finish()` default to three's base
  bodies. `start()` runs `builder.lightsNode.setupLights()`, which calls
  `direct()` once per direct light, and then calls `indirect()`.
* three's methods append to the builder's current stack implicitly. The
  port's methods push onto `LightingBuilder::stack` instead, and that stack is
  spliced into the material's fragment statements.
* `ReflectedLight`'s four accumulators are `vec3().toVar( name )`, as in
  `LightingContextNode`. Each one is therefore declared where it is first
  read, which is why `indirectDiffuse` is zeroed only in `totalDiffuse`'s
  line in three's dump as well as ours.
* `lights_node()` is `LightsNode.setup()`: `start()`, then the
  `totalDiffuse` / `totalSpecular` / `outgoingLight` tail, then `finish()`.

The material field `lighting_model` is the `lightingModel` from the
context. `LightingContextNode.setup()` reads `this.lightingModel ||
builder.context.lightingModel`, so it only takes effect on kinds with no model
of their own (Points, Sprite, and Basic standing in for a bare
`NodeMaterial`). The built-in models stay the `match` on `MaterialKind`. The
trait is how a model the port does not ship gets in; it does not replace the
built-in path.

Not ported: `directRectArea()`, because the port has no `RectAreaLight`, and
`ambientOcclusion()`, which is never called on a user model.

### 40.2 `ArrayCamera`: how three does it

With an `ArrayCamera`, `Camera.js` turns `cameraViewMatrix` and
`cameraProjectionMatrix` into
`uniformArray( matrices ).setGroup( renderGroup ).element( cameraIndex )`.
`cameraIndex` is a `u32` uniform in its own `sharedUniformGroup(
'cameraIndex' )`, read in the fragment stage through a flat `v_cameraIndex`
varying. That group takes `@group(1)`, and the object group moves to
`@group(2)`.

`WebGPUBackend.draw()` then loops over the sub-cameras for every object. For
each one it calls `setViewport( floor( vp * dpr ) )`, binds that
sub-camera's prebuilt `cameraIndex` bind group, and issues the draw. `dpr` is
the renderer's pixel ratio for the canvas and 1 for a user render target.
Culling goes through a `FrustumArray`: an object is drawn if any sub-camera's
frustum holds it, and it is then drawn for every sub-camera.

### 40.3 `ArrayCamera`: the port

* **Substitution at build time.** `NodeBuilder::with_array_cameras( n )`
  swaps the `CameraViewMatrix` / `CameraProjectionMatrix` uniform nodes for
  `BufferElement` nodes in `analyze()` and `generate()`. It does not rebuild
  them in `tsl`: the TSL singletons (`camera_view_matrix()` and the nodes
  built on it, such as `positionView` and `modelViewMatrix`) are cached
  process-wide and already hold the plain uniform. The element is
  `BufferSource::CameraViewMatrices[ v_cameraIndex ]`, where the varying wraps
  a `UniformGroup::CameraIndex` uniform.
* **Bind groups.** `UniformGroup::ORDER` is `[Render, CameraIndex, Object]`.
  Group numbers count the groups in use, so pages without an array camera
  keep `Render = 0, Object = 1` byte for byte. The two matrix arrays sit in
  the render group under three's fixed names `cameraViewMatrices` and
  `cameraProjectionMatrices`, not `NodeBuffer_N`.
* **The cache key.** `SetupContext::array_cameras` is the sub-camera count,
  so a material drawn through both kinds of camera builds two programs. The
  shadow passes set it to 0.
* **Draws.** `Renderer::sub_camera_draws()` makes one 16-byte slot buffer and
  bind group per sub-camera index (`SlotOwner::CameraIndex(i)`). `record_pass`
  sets the pipeline, bind groups and vertex buffers once. Then, for each
  sub-camera, it sets the viewport, rebinds the `cameraIndex` group and calls
  `issue_draw()` (the old draw body).
* **Culling.** `ProjectCamera::sub_frustums` is `FrustumArray`: an object is
  kept if any sub-frustum holds its bounding sphere.
* **`camera.viewport`.** `PerspectiveCamera::viewport` is
  `Option<Vector4>`, in CSS pixels with a top-left origin as in three.
  `ArrayCamera` is a base `PerspectiveCamera` (`Deref`) plus `cameras`.
  `RenderCamera::sub_cameras()` defaults to `&[]`.

### 40.4 Divergences

* **Binding numbers of the matrix arrays.** Three gives each stage its own
  `cameraViewMatrices` binding (the fragment's at 1, the vertex's at 2 and
  3). The port declares each array once per program. The WGSL indexes them
  the same way.
* **`v_cameraIndex` in the vertex stage.** Three reads
  `varyings.v_cameraIndex` back in the vertex stage. The port reads a private
  `v_cameraIndex` it assigned from the same uniform, which gives the same
  value. Varying locations are ordered differently, as in §8.
* **`subcamera.copy( camera )` is reproduced as the page wrote it.** It
  copies the `ArrayCamera`'s own defaults (fov 50, far 2000), not the sub-camera's
  constructor's 40 / 10. The example does the same, and the frame is
  pixel-identical to three's `actual_full.png`.
* **No XR, bundles or layer textures.** `WebGPUBackend`'s array-texture
  (multiview) path and its render-bundle path are not ported.
  `object.layers.test( subCamera.layers )` always passes, because the port
  has no layers.

## 41. Sprites: `userData`, `Sprite.count`, and fog in the material's scope (`webgpu_sprites`, `webgpu_instance_sprites`)

Both pages draw `SpriteNodeMaterial`, which the port already had for the
galaxy and the particles (§33). What they add is small, but one piece of it
is a correction to how every fog node was built.

### 41.1 `userData( name, type )`

`webgpu_sprites` gives two hundred `Sprite`s one material and sets
`material.rotationNode = userData( 'rotation', 'float' )`. Each sprite's
`userData.rotation` grows by a different step each frame. `UserDataNode` is a
`ReferenceNode` whose reference is `frame.object.userData`, with
`updateType = OBJECT`: an object-group `uniform()` rewritten before each draw.
The port already had that shape as `uniform_object` (§19), so
`tsl::user_data( name, ty )` is `uniform_object( ty, |object| … )` reading
`object.user_data[ name ]`. `Object3D.user_data` is three's open `userData`
object, a `serde_json::Map`. It is deep-copied on clone, as three's
`JSON.parse( JSON.stringify( … ) )` copies it. All two hundred draws share one
program and one pipeline, and each writes its own float into
`object.nodeUniform4` (`nodeUniform3` in the port's numbering).

### 41.2 Fog is built inside the material

`Fog.js`' factors are `Fn()`s. `rangeFogFactor( near, far )` reads
`getViewZNode( builder )`, which is `positionView.z` read **while the
material is being built**. `positionView` is
`builder.context.setupPositionView()`, and for a sprite that is
`SpriteNodeMaterial.setupPositionView()`, the billboarded `vec4`. Three's
sprite fragment therefore fogs by `v_positionView.xyz.z` of the one sprite
varying.

The port built the fog graph eagerly, when `scene.fogNode` (or `scene.fog`'s
cached node) was made. That is outside any material, so the factor held the
base class' `modelViewMatrix * positionLocal` varying. A sprite then carried
a second `v_positionView` (a `vec3`, of the un-billboarded quad corner), and
fogged by it. At `webgpu_sprites`' pinned time the group is not rotated, so
the two depths agreed and the frame was already at 0 pixels. They part as
soon as the group turns.

`range_fog_factor`, `density_fog_factor` and `exponential_height_fog_factor`
now return an inline, argument-less `Fn()` call. `NodeMaterial` setup runs
its body, through `tsl::resolve_fog_factor`, inside the material's
`with_material_position_view` scope, where `position_view()` is the
material's own. For a mesh, the scope's `positionView` is the base class' pair,
cached per context, so the node is the one it always was. The ladder's fog
rungs are unchanged to the pixel. A factor used anywhere else is inlined by
the builder with the base class' `positionView`, which is what it read
before. The `_with_view_z` forms (§24) are unchanged: their view z is
explicit.

### 41.3 `Sprite.count`

`webgpu_instance_sprites` draws ten thousand snowflakes as one `Sprite` with
`count = 10000`. `positionNode` is an `instancedBufferAttribute` and
`rotationNode` is `time.add( instanceIndex ).sin()`. `Sprite` gains three's
`count` (default 1), and `Payload::count()` returns it, which is
`RenderObject.getInstanceCount()`. The rest was in place: the instanced
attribute's `stepMode: 'instance'` buffer, `instanceIndex` cast to `f32` in
the add, `alphaMap` with its `vec4` product (§32.4), and `FogExp2`'s render-group
uniforms (§28).

### Divergences specific to this section

* **`userData` reads a flat key on the render object.** three's
  `ReferenceNode` walks a dotted path and also accepts an explicit
  `userData` object in place of the render object's. The ladder uses neither.
  A number or numeric array is read as the uniform's components. Anything
  else, or a missing key, reads as zero, where three would write `undefined`.
* **One uv-matrix uniform per texture, not per `texture()` node.**
  `webgpu_instance_sprites` samples the snowflake twice, as `map` and as
  `alphaMap`. Three's dump has two `mat3` members, `nodeUniform3` and
  `nodeUniform5`, one per `TextureNode`. The port's `transformed_uv` keys the
  member on the texture, so both samples read one member. The values are the
  same matrix, so no pixel can differ.
* The rest of the two pages' WGSL differs from the dumps only in §8's
  classes: `let nodeConstN` against `var nodeVarN`, uniform numbering and
  member order, and `@location` order. `dump_wgsl`'s `sprites` and
  `instance_sprites` sections print it.

## 42. `MeshToonNodeMaterial` and `toonOutlinePass` (`webgpu_materials_toon`)

**The lighting model.** `ToonLightingModel` extends `LightingModel` directly,
but its `indirect()` is Lambert's line for line: ambient irradiance times
`BRDF_Lambert`, multiplied by AO. The port therefore runs `MaterialKind::Toon`
through `setup_phong()`'s Lambert arm (`specular = false`). Only the per-light
term changes. `toon::direct_light()` replaces Lambert's `saturate( dotNL )`
with `getGradientIrradiance()`:

* **With a `gradientMap`.** The irradiance is `vec3( gradientMap.r )`,
  sampled at `vec2( dotNL * 0.5 + 0.5, 0 )`. Three reaches the map with
  `materialReference( 'gradientMap', 'texture' ).context( { getUV } )`.
  `getUV` replaces only the default `uv()`, and the texture node's
  `updateMatrix` stays on, so the coordinate still goes through the map's uv
  matrix. `tsl::texture_with_uv()` is that `.context( { getUV } )`: it is
  `texture()` with the uv argument given, and it uses the same
  `transformed_uv` and the same one uniform per texture.
* **Without one.** It is the two-step ramp `mix( vec3( 0.7 ), vec3( 1 ),
  smoothstep( 0.7 - fw.x, 0.7 + fw.x, coord.x ) )` with `fw = fwidth( coord )
  * 0.5`. No rung draws this branch yet.

**The gradient maps.** The page builds each ramp as `new DataTexture( colors,
n, 1, RedFormat )`. `Texture::data_r8()` is that texture: `R8Unorm`,
`flipY` false, no mipmaps, and `NearestFilter` for both min and mag. The last
of these makes it unfilterable, so its tap is a `textureLoad` with the
`tsl_coord_clampS_clampT_2d` helper, as three's dump has it. The page's loop
writes one byte past the end of the array, and that store is dropped. The
port simply builds `n` bytes.

**`toonOutlinePass`.** Three's `ToonOutlinePassNode` is a `PassNode`. Its
`updateBefore()` swaps the renderer's render-object function for one that
draws a toon object with its outline material, then with its own material.
The port's `ToonOutlinePassNode` wraps a `PassNode` and makes the same swap
through the renderer's `toon_outline` field. The render loop checks that
field at the point where three calls the function. For every draw whose
material is `MaterialKind::Toon`, it pushes a copy of the draw with the
outline material immediately before it. The outline material is three's
`_createMaterial()`: a back-side node material whose `vertexNode` pushes each
clip-space vertex along `normalize( pos - mvp * ( positionLocal -
normalLocal ) )` by `thickness * pos.w`, with `colorNode = vec4( color, alpha
)`.

The divergences:

* **One outline material, not one per toon material.** Three caches one
  outline material per source material (`_materialCache`). Every one of them
  is built from the same three nodes, so they differ only in identity. The
  port keeps the one template. Each outline draw's program key is the source
  material's key with a `VARIANT_TOON_OUTLINE` variant hashed with the
  template's id, which is the way shadow materials are keyed. This keeps the
  steady frame building nothing.
* **No wireframe case.** Three skips the outline for a
  `material.wireframe` toon material. The port's materials have no wireframe
  mode, so there is nothing to skip.
* **The outline is a `Basic` material.** Three's is a bare `NodeMaterial`
  with `lights = false`. The port's `Basic` kind with its default `lights =
  false` emits the same fragment flow (`m03`).
## 39. Occlusion queries and `frame.renderer.isOccluded()` (`webgpu_occlusion`)

A green Phong plane in front of a yellow Phong sphere. The sphere carries
`occlusionTest = true`, and the plane's `colorNode` is a custom node with
`updateType = NodeUpdateType.OBJECT`, as §19's is, whose `update( frame )`
asks the renderer:

```js
async update( frame ) {
    const isOccluded = frame.renderer.isOccluded( this.testObject );
    this.uniformNode.value.copy( isOccluded ? this.occludedColor : this.normalColor );
}
```

### What three does

`RenderList.push()` counts the runs of consecutive pushes of an object with
`occlusionTest`, and `beginRender()` creates an occlusion `GPUQuerySet` of that
size for the render context's pass. `WebGPUBackend.draw()` walks the draws with
`lastOcclusionObject`: where the object changes it ends the open query (if the
last object was tested, bumping `occlusionQueryIndex`) and begins one if the new
object is tested, recording the object at that index. `finishRender()` ends the
last one, resolves the set into a `QUERY_RESOLVE` buffer (cached by size),
copies it into a fresh `MAP_READ` buffer and calls `resolveOccludedAsync()`,
which maps **the previous `finishRender()`'s buffer**, not this one. When the
map lands, every object whose query counted zero samples goes into a `WeakSet`,
`renderContextData.occluded`, and `isOccluded( object )` reads that set for
`_currentRenderContext`.

So an answer reaches `update()` two frames after the draw it measured, at the
earliest. The graded frame is the first, and the plane is blue on it. Three's
screenshot shows exactly that, and so does the port.

### What the port has

| three.js | three-rs |
|---|---|
| `object.occlusionTest` (ad hoc) | `Object3D::occlusion_test` |
| `renderContextData.occlusionQuerySet` / `occlusionQueryBuffer` / `occluded` | `renderer::occlusion::OcclusionContext` |
| `occludedResolveCache` | `Occlusion::resolve_buffers` |
| `lastOcclusionObject` walk in `draw()` / `finishRender()` | `record_pass()`, counted by `occlusion::query_objects` |
| `resolveOccludedAsync()` | `Occlusion::finish()` issues the map; `Occlusion::collect()` reads it |
| `frame.renderer.isOccluded( object )` | [`NodeFrame::is_occluded`](../src/nodes/node.rs) |
| `Node` with `updateType = OBJECT` reading more than `frame.object` | [`tsl::uniform_frame( ty, \|frame\| … )`](../src/nodes/tsl.rs) |

`ObjectUpdate` now calls its callback with a `NodeFrame` (the object, plus the
render context's occlusion results) rather than a bare `&Object3D`.
`uniform_object` is unchanged for its callers: it wraps its closure to read
`frame.object`.

The render context is set by `render()` just before `render_list()`, and the
next `draw()` takes it, which is the scene pass. The shadow passes and the
output blit are draws of their own and never see it, as in three, where each is
its own render context.

The map's callback cannot touch the renderer, because natively it runs from
inside `device.poll()` and must be `Send`. It sets an atomic, and `render()`
polls without blocking whenever a map is outstanding and folds whatever has
landed into `occluded` before any draw is built. A renderer with no query in
flight never polls, so no other rung sees any of this.

`tests/renderer_occlusion.rs` checks what the graded frame cannot: the plane is
blue on frames one and two and green from frame three on, and it stays blue
for six frames once the sphere is moved in front of it.

### Divergences specific to this section

* **`occlusion_test` is a field.** §19 declined to add `mesh.color` because
  only the page reads it. `occlusionTest` is different: it is ad hoc in three
  too, but the renderer reads it (`RenderList`, `WebGPUBackend`), so it is
  renderer API. Being ad hoc, `Object3D.copy()` does not carry it, and the
  port's `Clone` does not either.
* **The render context has no camera.** three keys `RenderContexts` on the
  scene, the camera, the render target, the MRT and the call depth. The port
  keys occlusion on the scene and the render target only: `RenderCamera` is a
  trait over owned camera structs with no shared identity. Two cameras
  rendering one scene into one target share their occlusion results here.
* **The query set is reused.** three creates a query set in every
  `beginRender()` and destroys the previous one. The port keeps one per render
  context and makes a bigger one only when the count outgrows it. By the time
  it is reused, the previous frame's resolve has been submitted, so the queries
  are the same. The `MAP_READ` buffer is still fresh per frame, as in three.
* **Queries are counted in draw order.** three sizes the set by
  `RenderList.occlusionQueryCount`, which counts runs in push order, and then
  indexes it in the sorted draw order, which can have more runs. The port
  counts in draw order, so the index cannot overrun the set.
* **A split pass records queries only in its first segment.** When a
  framebuffer copy (transmission's, or a viewport node's, §61) splits the
  scene pass, three records into every part. No page on the ladder puts an
  occlusion test on a split pass.
* **Answers land on a poll, not on the event loop.** Natively the map
  callback fires on the next `render()`'s non-blocking poll, which on this
  machine is always in time for the next frame. That is the soonest three
  could have it too.
* **No queries in the browser.** wgpu 30's WebGPU backend never copies
  `occlusion_query_set` into the `GPURenderPassDescriptor`, so the first
  `beginOcclusionQuery()` invalidates the encoder ("The occlusionQuerySet in
  RenderPassDescriptor is not set") and the frame is never submitted.
  `occlusion::supported()` turns the queries off on
  `Backend::BrowserWebGpu`, so `isOccluded()` is always false there. That is
  three's answer until the first query lands, so the graded frame is the same.
  In the browser, `webgpu_occlusion`'s plane stays blue. It comes back once
  wgpu forwards the set.

## 43. `webgpu_fog_height` and `webgpu_shadowmap_opacity` — height fog under a lit, instanced material; transmitted shadows and AgX

36.1–36.3 are `webgpu_fog_height`, 36.4–36.8 `webgpu_shadowmap_opacity`.


The page is the first graded use of `exponentialHeightFogFactor` (§28.2). It
needed nothing new in `src/`: the factor, `scene.fogNode`, a `color()`
background node, a lit `InstancedMesh` and damped `OrbitControls` were all
in place. The rung is here so that it stays that way.

### 43.1 What three does

`Fog.js`' height factor is

```js
const distance = height.sub( positionWorld.y ).max( 0 ).toConst();
const m = distance.mul( viewZ ).toConst();
return density.mul( density, m, m ).negate().exp().oneMinus();
```

so the fog is zero above the world height `height` and thickens with the
depth below it times the view distance. `density` and `height` are the page's
`uniform( 0.04 )` / `uniform( 2 )`: plain `uniform()`s, so object group, after
the material's own members. That differs from `scene.fog`'s factors, whose
`reference()` uniforms are set to the render group (§28.1).

### 43.2 Checked against

`dump_wgsl`'s `fog_height` section (an instanced Phong material, one
directional and one ambient light, the page's fog node) against three's `m02`
/ `m03`. The fog lines match three's exactly, including the two `let` constants
and where the uniforms sit. The rest matches up to the naming classes in §8.

### 43.3 Divergences specific to this section

* **The GUI's uniforms are plain values.** The page's `Inspector` writes
  `density.value` / `height.value` from sliders. The port builds them with
  `uniform_value`, which has no handle to write through, because nothing in
  the graded frame or the viewer writes them. `uniform_settable` is the
  writeable form if a host ever wants the sliders.

### 43.4 `webgpu_shadowmap_opacity`: what three does

Two transmissive dragons (`DragonAttenuation.glb`, the second a clone with
`attenuationColor = 0xff0000`) cast coloured shadows onto the cloth backdrop.
Three pieces were missing from the port:

* **`renderer.shadowMap.transmitted`.** `ShadowNode.setupShadow()` samples
  `shadowMap.texture`, the shadow pass's `rgba8` colour target, which is
  cleared to `( 0, 0, 0, 0 )`, at the receiver's shadow coordinate. It then
  tints the filtered factor by it:

  ```js
  const shadowColor = texture( shadowMap.texture, shadowCoord );
  shadowOutput = mix( 1, shadowNode.rgb.mix( shadowColor, 1 ), shadowIntensity.mul( shadowColor.a ) );
  ```

  In three's WGSL the colour is sampled before the frustum branch, and the
  PCF filter keeps its five vogel-disk taps inside it. The port is
  `ShadowMap::Transmitted { map, color }`, wrapping the planar or filtered
  map the light would have had. `phong::shadow_factor_transmitted` builds the
  receiver side. `Renderer::render_shadows` wraps each spot or directional map
  in it when `shadow_map_transmitted` is set.
* **`material.castShadowNode`.** `Renderer._getShadowNodes()` makes the
  override material's colour `vec4( castShadowNode.rgb, castShadowNode.a )`.
  That alpha is then multiplied by the map's and the `colorNode`'s alphas, as
  before. For a `vec3` node, `.a` is `vec4( node, 1 ).w`, which is what three
  emits. The port has `MeshBasicNodeMaterial::cast_shadow_node` and
  `shadow_material_for`.
* **`AgXToneMapping`.** `ToneMappingFunctions.js`' `agxToneMapping` is
  `tsl::agx_tone_mapping`, statement for statement: the Rec.2020 matrices,
  the log2 encoding and the polynomial contrast approximation. The matrices
  are written column-major, so their constants read like three's.

The page also needed `MeshPhysicalMaterial.thicknessMap`: the dragon's
`KHR_materials_volume.thicknessTexture`. `MaterialNode.THICKNESS` is
`thickness * thicknessMap.g`, and the glTF loader now reads the texture as a
data map.

### 43.5 `webgpu_shadowmap_opacity`: checked against

`dump_wgsl`'s `dump_shadowmap_opacity()` was checked against three's dump:

* **`shadowmap_opacity_cast_shadow` against `m01`.** It is three's line for
  line: the constant `mix`, the `vec4( c, vec4( c, 1 ).w )` join, then opacity.
* **`shadowmap_opacity_backdrop` against `m05`.** The colour sample comes
  before the branch, there are five taps, and it is the same double `mix`.
* **`shadowmap_opacity_output_agx` against `m09`.** It differs only in how
  the constant is spelled: `mat3x3( 9 scalars )` where three writes
  `mat3x3( vec3, vec3, vec3 )`. The values are identical.

The dragon's transmission shader (`m07`) is not in `dump_wgsl`, because it
needs the transmission pass's context. The graded pixels cover it.

### 43.6 Divergences specific to `webgpu_shadowmap_opacity`

* **The tinted factor is `.xyz`'d.** Three's `mix` above is a `vec4`, which
  makes the light's `vec3` colour widen to `vec4( color, 1 )`. Its direct
  lighting then runs in `vec4` and ends in `.xyz`, which is visible in `m05`.
  The port takes `.xyz` of the tinted factor and keeps the light path in
  `vec3`. The rgb values are the same.
* **Point-light shadows ignore `transmitted`.** Three would sample the cube
  target's colour. The port's `ShadowMap::Cube` hands receivers only the
  depth cube, and nothing on the ladder asks for more.
* **No `shadow.autoUpdate`.** The page renders the shadow map once
  (`autoUpdate = false`, `needsUpdate = true`). The port renders it every
  frame. Nothing in the scene moves, so every frame renders the same map.

## 52. `renderer.setMRT()` on a user render target (`webgpu_multiple_rendertargets`, `webgpu_multiple_rendertargets_readback`)

Both pages draw a hardwood-textured torus knot into a two-attachment
`RenderTarget` of their own, `{ output, normal: normalWorld }`, and composite
the two attachments side by side at `screenUV.x = 0.5`. Before them, every
MRT on the ladder went through a `pass()` node (`webgpu_mrt`, `webgpu_deferred`,
the bloom pages), which names its attachments itself. Here the page does.

### 52.1 What three does

* **`count`.** `new RenderTarget( w, h, { count: 2 } )` clones
  `renderTarget.texture` once; the clone has the target's size, type and
  filters and an empty `name`. The page then sets `textures[ 0 ].name =
  'output'` and `textures[ 1 ].name = 'normal'`.
* **The names are the whole contract.** `MRTNode.setup()` looks every output
  name up in `renderer.getRenderTarget().textures` by `name`
  (`getTextureIndex()`), and skips a name it does not find ("Ignore if the
  output exists in the MRT but has never been used"). The readback page's
  512² `readbackTarget` is `{ count: 2 }` and its textures are never named.
  The graded frame is `'mrt'` and never renders into that target, so the dump
  does not show what three writes to it.
* **The clear value per attachment.** `WebGPUBackend.beginRender()` clears
  attachment 0 to `renderContext.clearColorValue` and every other attachment
  to `( 0, 0, 0, 1 )`, unless `MRTNode.setClearColor()` names one. The
  `normal` half of both pages is black off the knot for this reason: the
  scene's `0x222222` is only ever written into attachment 0.
* **What lands in `normal`.** `vec4( normalWorld, 1.0 )` into `rgba8unorm`,
  so every negative component clamps to 0. The attachments are the default
  `UnsignedByteType`, whatever the page's "Float buffers" comment says, and
  single-sampled: `antialias` does not reach a user render target.
* **`NearestFilter` both ways** makes both attachments unfilterable: the
  composite has no sampler and reads them with `textureLoad` (§23).
* **Where the canvas transform runs.** The first page composites through a
  `RenderPipeline`, so the sRGB transform is inline in the quad's shader
  (three's `m04_fragment_fragment_RenderPipeline`). The readback page uses a
  `QuadMesh` with a bare `NodeMaterial`, so under `antialias: true` the quad
  draws into the 4x `rgba16float` framebuffer target and a separate
  `outputColorTransform` pass follows (`m05` / `m06`).

### 52.2 What the port adds

* `RenderTarget::set_count()` and `RenderTarget::set_texture_name()`. They
  are setters, like `set_rg_format()`, so that `RenderTargetOptions` literals
  across the tree do not change. Attachment 0 is always `output` in this port,
  because the name lives on the target and not the texture. Naming it anything
  else panics, where it would otherwise silently leave `mrt( { output } )`
  unwritten.
* `record_pass()` now clears the extra attachments to `( 0, 0, 0, 1 )` rather
  than to the pass's clear colour. That was wrong since MRT first landed, and
  no rung could see it: `webgpu_mrt` has a skybox over every pixel, and the
  bloom and deferred passes clear to black or read only where geometry is.
  Without it the first page was at 42120 pixels, the whole right half.
* `Renderer::read_render_target_pixels( target, x, y, width, height,
  texture_index )` is `readRenderTargetPixelsAsync`. It blocks, as every
  native readback here does. It copies the whole attachment and cuts the
  rectangle out on the CPU, which costs more but gives the same bytes.
  `faceIndex` is not taken.
* `Texture::data_rgba8()` is `new DataTexture( Uint8Array, w, h )` with its
  own defaults: `flipY = false`, no mipmaps, `NearestFilter` both ways. The
  readback page's `pixelBufferTexture.image.data = …; needsUpdate = true` is
  `Texture::set_data()`.

### 52.3 Checked against

`dump_wgsl`'s `multiple_rendertargets_knot` against three's `m02`, and
`multiple_rendertargets_composite` against `m04_fragment_fragment_RenderPipeline`.
Both pages dump the same `m01` / `m02`. The composite matches line for line up
to the naming classes in §8 (`let nodeConstN` against `nodeVarN`, member
order). The two `textureLoad`s, the clamp-wrapping helpers, the
`fragCoord.xy / render.nodeUniform4` screen UV and the inline sRGB tail all
match exactly.

### 52.4 Divergences specific to this section

* **The knot's `NORMAL_normalView`.** Three's `m02` reads `normalWorld`
  through `normalViewGeometry → NORMAL_normalView → normalView`. The port's
  unlit material, which stands in for the bare `NodeMaterial` as in
  `webgpu_textures_2d-array_compressed`, goes `normalViewGeometry →
  normalView` without the `NORMAL` sub-build's copy. It is the same value,
  one private var shorter.
* **The readback branch is not graded,** and neither is the Inspector
  dropdown that reaches it. `App::options` is the dropdown. The example's
  `main()` takes `THREE_RS_SELECTION=diffuse|normal`, so the branch can be
  looked at. In the port, `'diffuse'` shows the knot, because attachment 0
  answers to `output` whatever the page calls it. `'normal'` is black: the
  unnamed attachment 1 gets only its `( 0, 0, 0, 1 )` clear, which is what
  `getTextureIndex()` implies. Whether three's attachment 0, whose name is
  empty, also stays unwritten there has not been checked against a dump of
  that mode.
## 44. Explicit-gradient and gathered taps, and two canvases on one (`webgpu_texturegrad`, `webgpu_texturegather`)

`textureNode.grad( gradX, gradY )` is `SampleMode::Grad( grad_x, grad_y )`,
emitted as `WGSLNodeBuilder.generateTextureGrad()` writes it for a 2-D
texture in the fragment stage: `textureSampleGrad( t, t_sampler, uv, gradX,
gradY )`, each gradient built as a `vec2`. Before this the mode carried no
nodes and baked two zero `vec2`s, for a `PMREMUtils` caller that no longer
exists in the tree; `tsl::texture_grad( map, uv, grad_x, grad_y )` now takes
the two gradients, and like `texture_uv` applies no uv matrix to the uv it is
given. The texture's result is a `nodeVarN` as every tap is.

`webgpu_texturegrad`'s `colorNode` is an inline `Fn()` (a `block`) over two
vars, two `If`s and four gradient taps, and matches three's `m02` fragment from
`// flow` to `DiffuseColor = ` after renumbering
(`tests/nodes_texture_wgsl.rs::texturegrad_fragment_matches_three`, against
the verbatim dump in `tests/fixtures/textures/texturegrad.fragment.wgsl`).
Two of three's `let`s come from its usage count, not the page, so the example
asks for them with `to_const` (§8, "Usage-promoted temps"): `blur`, read nine
times, and each tap's uv sum, which three names just before the tap —
`TextureNode.setup()` wraps the uv in an inline `Fn()` and the builder counts
the sum as read twice.

### Divergences specific to this section

* **Two canvases are two halves of one.** The page runs `init()` twice, for a
  WebGPU backend and a `forceWebGL` one, and each makes its own
  `WebGPURenderer` on an `innerWidth / 2` canvas, the WebGL one styled `left:
  50%` over a darker background. The port has one canvas and no WebGL
  backend: it keeps both `init()`s' scenes and cameras and renders them into
  the left and right halves of an 800 x 500 canvas through the viewport and
  the scissor, both through the WGSL path. The grader cannot tell — the page's
  two halves are the same picture apart from the background, and the port
  grades 0 pixels.
  `webgpu_texturegather` is drawn the same way, and grades 16 pixels: the
  corners of the depth-compare pentagon on the left half.
## 45. `Node::Custom`, `context()` and `isolate()` (issue #161)

Three's node set is open. Any class that `extends Node` and overrides
`setup( builder )` is a node, and the addons in `examples/jsm/tsl/` define
dozens that way. The port's `Node` is a closed enum, so until now every addon
node had to be written inside the crate. #155 settled how to open it: one
more variant, `Node::Custom(Rc<dyn CustomNode>)` (decision 1), whose `setup`
may only compose the variants that already exist (decision 2), shipped as an
additive 0.1.x change (decision 3). This section also adds the two core
nodes that act on the builder rather than on values: `ContextNode` and
`IsolateNode`.

### 45.1 `CustomNode`

```rust
pub trait CustomNode {
    fn type_name(&self) -> &'static str;   // static get type(): 'RGBShiftNode'
    fn node_type(&self) -> Type;           // getNodeType( builder )
    fn is_cacheable(&self) -> bool { true } // isCacheable( builder )
    fn setup(&self, builder: &NodeBuilder) -> NodeRef;
}
```

`tsl::custom( node )` wraps one in a `Node::Custom`. The builder treats it as
three treats a node whose `setup` returned an `outputNode`:

* **Setup once per build.** The first time `analyze` reaches the node, the
  builder calls `setup` and stores the result under the node's identity. This
  is three's `nodeProperties.outputNode`. The inlined `Fn()` bodies
  (`call_body`) have always been stored this way, and the two now share one
  map, `outputs`. `generate` builds the stored graph in the node's place.
  A second build calls `setup` again, because the per-build data starts empty.
* **Counted as a node, cached when shared.** `Node.analyze()` counts the
  node itself and walks its output only on the first reach. In r187dev
  `Node.build()` then gives *every* cacheable node with a value a var once
  its count passes one (`cacheResult`); this used to be `TempNode`'s job, and
  the display addons now `extend Node` and rely on it. So a custom node
  reached twice builds its output once into a var, unless it answers
  `is_cacheable() == false`. The difference shows as soon as `renderOutput()`
  reads a node as `.xyz` and `.w`. The first version of the gate below
  counted a custom node as a plain non-caching `Node` and failed there, with
  the join inlined twice.
* **Compose, never emit.** `setup` gets `&NodeBuilder`, not `&mut`, so it
  cannot generate, declare or bind anything. What it can ask the builder for
  is `builder.context( key )`. A node that needs a statement shape nothing
  composes into has to be a variant in the crate, where the exhaustive
  `match` and the dump gates see it. Three's addons live inside the same
  limit: they override `setup` and `updateBefore`, never `generate`.
  `updateBefore` and the rest of `NodeFrame` came with #162: a
  `CustomNode` can take part in all three update phases (§57).
* **Why `node_type` is explicit.** Three works a node's type out from its
  built output. The port's TSL methods type their results when they are
  called (`.mul()` has to know what it multiplies), which is before any
  builder exists, so the type has to be declared up front.

The sketch in #161 also had a `hash` method, for `customCacheKey()`. It is
not added because nothing in the port would read it. Per-build data is keyed
on identity (§1), and the program cache is keyed on the generated WGSL and
the binding descriptions, not on a hash of the graph. If #162's
per-object update deduplication turns out to need a hash, it can be added
then.

The proof that the trait is enough is in `tests/nodes_custom.rs`: an
`RGBShiftNode` written there, outside the crate, builds byte-identical WGSL
to the crate's `display::rgb_shift`, which is itself gated against three's
dump (#144). The crate's version stays.

### 45.2 `context( node, { … } )`

`ContextNode.js` merges its value into `builder.context`, builds its node,
and restores the previous context. It does this in `analyze` (on the first
reach only), in `setup` and in `generate`. `Node::Context { node, value }`
does the same with §37's stack: `push_context` in `analyze` and `generate`,
and the guard pops it again. `ContextValue` holds string keys mapped to
nodes, which lands in `BuildContext.extra`, the addon half of #155 decision
6. Three's values are arbitrary JS, often functions (`getViewZ: () =>
scenePassViewZ`). The port's are nodes, because every such key the ladder
has met is a function returning a node. The typed core keys are left out
of `ContextValue`: they are installed by the material's own setup.

**Who reads the keys.** Only code that runs *during the build* sees a
context node's keys. That means an inlined `Fn()` body (expanded in
`analyze`) and a `CustomNode::setup`. Most of the port's TSL runs eagerly
when the graph is constructed (§24.3, §37), and a node that already exists
when `.context()` wraps it was set up under whatever context was current at
its construction. That is the same rule three follows for a node whose
`nodeData` was filled by an earlier build.

**The material's own keys are not visible during the build.** §37 put the
context stack beside the builder because `materials::setup()` runs before
the builder exists, and the stack is empty again by the time `build()` runs.
So a `CustomNode::setup` that calls `normal_view()` gets the default
context, not its material's `setupNormal` or side. In three the material's
keys are there. Nothing on the ladder does this yet. The fix, when a rung
needs it, is to snapshot the material's context into `MaterialFlow` and
push it at the start of `build()`.

**Fog now reads `getViewZ`.** `Fog.js`' `getViewZNode( builder )` reads
`builder.context.getViewZ` and falls back to `positionView.z`. The port's
`range_fog_factor` and `density_fog_factor` are now inlined `Fn()`s, as
three's are. Each body reads `getViewZ` from the context when the builder
expands it. The fallback `positionView.z` is taken when the factor is
constructed, so it still sees a sprite or points material's
`setupPositionView`. `webgpu_custom_fog_background` now spells its fog as
the page does:

```rust
range_fog_factor(float(2.7), float(4.0))
    .context(ContextValue::new().set("getViewZ", scene_pass_view_z))
```

That closes §24.3's shape divergence. An inlined call is transparent to
`analyze` and `generate`, so the scene-fog programs did not change by a byte.

### 45.3 `isolate( node )`

`IsolateNode.build()` swaps in `getCacheFromNode( this, parent )`: a
`NodeCache` kept per isolate node, whose parent is the cache that was
current when the isolate was first built. Its node is built against it, and
then the previous cache is restored. `NodeCache.getData()` falls through to
the parent. `getDataFromNode()` creates a node's data in the current cache
only when the lookup finds none anywhere. So the data of a node the isolate
reaches *first* lives inside the isolate, and a node already known outside
is shared. The dump page shows both:

* `isolate( a ).add( a )`: `a` is counted inside the isolate first, so the
  reach outside starts a fresh count. Neither count reaches two, so there is
  no var, and `sin()` appears twice.
* `b.add( isolate( b.mul( 0.5 ) ) )`: `b` is counted outside first, the
  isolate finds that count through its parent, and the total reaches two.
  One var, one `cos()`.

The port's `NodeCache` (§36) holds only generated snippets, and it is shaped
by block scopes. `analyze` has no scopes at all. So the port keeps three's
per-node data in two places:

* **Counts and outputs** (`usage`, `outputs`) are keyed on `(data cache,
  node)`. Cache `0` belongs to the build. Each `Node::Isolate` is given its
  own cache the first time it is built, with the current one as its parent
  (`data_parents`). A lookup walks up the parents. The first write lands in
  the current cache, and later writes land wherever that first one did.
  This is three's rule exactly.
* **Snippets** go into a child `NodeCache` that `generate` pushes around the
  isolate's node, like a block scope without the indent. The child's entries
  are kept per isolate (and per stage and `fn` depth), so a second build of
  the same isolate finds its vars again.

**One divergence.** When three's lookup finds a node's data in the parent,
it hands back the parent's object, and the snippet written into it later is
visible outside. The port's snippet cache writes into the isolate's child.
The two differ only for a node that was counted outside the isolate but
first *generated* inside it. That would need `analyze` and `generate` to
visit the graph in different orders, which neither does today.
`cache( node, false )`, the deprecated parentless form, is not ported.

### 45.4 Gates

`tests/nodes_custom.rs`, against `tests/fixtures/nodes_custom/`:

* **`context`**: the composite quad of `webgpu_custom_fog_background`
  (three's `m10`), built with `.context( { getViewZ } )`. Its `smoothstep`
  must match three's after renaming, and its WGSL must be byte-identical to
  the argument form. A third test checks that outside a context the factor
  still reads `positionView.z`.
* **`isolate` and `context`**: `tools/dump-pages/isolate_context.html`, a
  one-material page written for this gate, since no example calls
  `.isolate()` itself (`EnvironmentNode` does, inside a graph far too large
  to gate on). The whole fragment body must match three's once
  `nodeVar`/`nodeConst`/`nodeUniform` are renamed in order of first
  appearance. A control test checks that without the isolate the same graph
  has one `sin()`.
* **`CustomNode`**: the out-of-crate `RGBShiftNode` above. A second test
  checks that `setup` runs once per build, is shared by three reaches, and
  reads a `context` key through `builder.context()`.

`dump_wgsl`'s output is byte-identical before and after, apart from §36's
`ObjectUpdate` pointer, and so is the full ladder.

On the way, `tools/dump-webgpu.mjs` had stopped working: a merge had left a
second read of the `--html` page behind, naming a variable that no longer
exists. Every dump died with a `ReferenceError` before Chrome started. The
stray line is gone.
## 42. `FXAANode`, `textureSampleBias`, and a float `uniformArray` (`webgpu_postprocessing_fxaa`, `webgpu_postprocessing`)

`fxaa( node )` is `examples/jsm/tsl/display/FXAANode.js`, ported line by
line into `src/nodes/display/fxaa.rs`. Like `sobel()`, it takes the texture
that `convertToTexture()` would have made. The page hands it the `RTTNode`
of `renderOutput( scenePass )`, because FXAA works on sRGB values.

**One real `fn`.** `ApplyFXAA` is the only `Fn` with a layout
(`FxaaPixelShader( uv, texSize )`), so three's `main()` is a single call. The
helpers are either plain arrow functions (`SampleLuminanceNeighborhood`,
`DetermineEdge`, …) or `Fn`s without a layout (`Sample`, `SampleLuminance`,
`SampleLuminanceOffset`), and both kinds inline at the call site. The port
keeps them as Rust closures and functions, called in the same order as in
the JS. Each helper that puts vars or `If`s on three's stack hands back its
statements, and the caller splices them into the `If( ShouldSkipPixel( l
).not() )` block in the order three pushes them. The eight neighbour taps
come out in first-use order, not declaration order: `max( s, e, n, w, m )`
builds the south tap first. That order falls out of the builder and needs no
code of its own.

**Checked against.** `tests/nodes_display_wgsl.rs` gains a
`Region::Function( name )`, which takes the fingerprint over the body of a
named WGSL `fn`, because `main()` here is only the call. With names
normalised, the port's `FxaaPixelShader` matches three's `m05` statement for
statement except for the divergence below.

**`textureSampleBias`.** `textureNode.bias( -100 )` pins every tap to the top
mip. This is `SampleMode::Bias` and `tsl::texture_bias( map, uv, bias )`. As
with `texture_uv`, the uv is taken as given, with no uv matrix. WGSL allows
`textureSampleBias` only under uniform control flow. Most of these taps sit
inside `if`s and loops, which is why the module keeps three's `diagnostic(
off, derivative_uniformity )`.

**`uniformArray( [ floats ] )`.** `tsl::uniform_array_f32` pads each float
to a `vec4`, and `UniformArray::element_x( index )` reads it back as
`NodeBuffer_N.value[ i ].x`. The index is a node, either `uint( 0 )` or the
loop's `i`, as in three.

**`Loop( { start: 1, end: float( 6 ) } )`.** Three writes the header as
`i < 6`, the bound's value in the index type, so the port passes
`loop_range( "i", int( 1 ), int( 6 ), … )`.

### 42.1 `webgpu_postprocessing` sits on three's own line

This page builds nothing new. `dot_screen` and `rgb_shift` were already gated
against its `m03` and `m05`, and the page wires them as `rgbShift( rtt(
dotScreen( passTexture ) ) )`. The port's 800×500 frame is byte-identical to
three's own frame on this machine (`tools/dump-webgpu.mjs`'
`actual_full.png`). Both score **107** of 100000 pixels against
`webgpu_postprocessing.jpg`, which is over the 100-pixel limit. The halftone
multiplies the channel average by 10 before adding the dot pattern, so a
difference of one LSB between two GPUs moves a dot's rim by a pixel. The 107
pixels are exactly those single-pixel dot rims, scattered across the frame.
Following `webgpu_instance_path`, the e2e test is `#[ignore]`d with the
reason, and the page stays in the steady-frame strip.

### 42.2 Divergences

* **`max( pixelBlend, edgeBlend )` gets a var in each arm.** In the final
  `If( edge.isHorizontal )` / `Else`, three inlines `finalBlend` into both
  `addAssign`s. The port declares it as a var at the top of each arm first.
  The port counts the one node's two uses, one per sibling arm, as two;
  three does not. The value, the calls and the literals are the same, and
  the frame is byte-identical to three's. The port's usage analysis is
  shared by every rung, so this is recorded rather than changed.

## 46. Sampler anisotropy, a transparent canvas, and `float()` on standard nodes (`webgpu_textures_anisotropy`, `webgpu_lights_selective`)

**Anisotropy needs all-linear filters.** `WebGPUTextureUtils.updateSampler()`
copies `texture.anisotropy` into the descriptor's `maxAnisotropy` only when
`magFilter`, `minFilter` and `mipmapFilter` are all `'linear'`. Otherwise it
leaves the reset descriptor's 1. `SamplerKey::of()` applies the same rule to
2-D and cube textures. It has to: wgpu's `anisotropy_clamp` fails validation
above 1 unless every filter is linear, so the old copy-through would have
failed on a `NearestFilter` texture that asked for anisotropy.
`Renderer::get_max_anisotropy()` is `WebGPUCapabilities.getMaxAnisotropy()`,
which returns 16 without asking the adapter. wgpu then clamps the value to
what the hardware supports, as Dawn does.

The key already carried `anisotropy_clamp`, and three's own sampler key
includes `texture.anisotropy`. So the two halves of
`webgpu_textures_anisotropy`, identical but for 16 against 1, get two
samplers in the port as in three's dump (samplers 30 and 73 there).

**Ungraded on this machine.** The port's frame is pixel-identical to three's
frame here (max channel difference 0), and three's frame scores 9234 of
100000 against its own reference. Both halves differ, including the one with
no anisotropy, so the reference's GPU minifies differently. The e2e test is
`#[ignore]`d, like `webgpu_instance_path`'s
(`docs/webgpu_textures_anisotropy-progress.md`).

**A transparent canvas is graded over the page.** With `alpha: true`, the
`WebGPURenderer` default, three's clear colour is `( 0, 0, 0, 0 )`.
`WebGPUBackend.getClearColor()` premultiplies it, and the canvas is configured
`alphaMode: 'premultiplied'`. Wherever nothing draws, Chrome shows the page
behind the canvas, and `page.screenshot()` captures that composite. Until now
this never mattered. Every graded page either covered its canvas (a
background, a full-screen quad) or had `example.css`'s black `<body>`, where
source-over of premultiplied colour onto black is the colour itself.
`webgpu_textures_anisotropy` sets `body { background-color: #f1f1f1 }` in its
own `<style>`, and the floor does not reach the horizon. Everything above the
far plane is that grey.

`testing::composite_over_page( pixels, 0xf1f1f1 )` is that composite: `c +
page * ( 1 - a )` per 8-bit channel, alpha set to 255. The colour is the
page's CSS, carried on the example as `PAGE_BACKGROUND`. It is not taken from
the reference image. The renderer is unchanged: the canvas it hands back
still has alpha 0 there, as three's does. Only the harness, standing in for
the browser's compositor, applies the page colour.

**`float()` around `metalnessNode` and `roughnessNode`.**
`MeshStandardNodeMaterial.setupVariants()` starts with

```js
const metalnessNode = this.metalnessNode ? float( this.metalnessNode ) : materialMetalness;
let roughnessNode = this.roughnessNode ? float( this.roughnessNode ) : materialRoughness;
```

and the port used the node as given. For a float node there is no
difference. For `texture( alphaTexture )`, a `vec4`, the conversion is
`.x`, and it matters where the node is reused. `diffuseContribution =
diffuseColor.rgb.mul( metalnessNode.oneMinus() )` became `( vec4( diffuse,
1 ) * ( 1 - map ) ).xyz`, one minus each channel of the map, instead of
`diffuse * ( 1 - map.x )`. `getRoughness()`'s clamp ran on four lanes before
`Roughness` took `.x`. Both now emit what three's dump has (`m02`, `m06` of
`webgpu_lights_selective`). The test texture is grey, so the frame could not
show the bug. The WGSL comparison found it.

## 48. `frontFacing` outside the fragment stage, and `vec4()` of a vec4 background (`webgpu_loader_gltf_compressed`, `webgpu_equirectangular`)

Two small gaps, each found by the first page that reached it.

**`FrontFacingNode.generate()` writes `true` outside the fragment stage.**
A double-sided material on a geometry with a `tangent` attribute builds
`bitangentView` in the vertex stage: `Bitangent.js` crosses
`normalView` and `tangentView` there and hands the product over as the
`NORMAL_v_bitangentView` varying. Both factors go through
`negateOnBackSide()`, which for `DoubleSide` multiplies by `faceDirection`,
which reads `frontFacing`. WGSL has no `@builtin( front_facing )` in a
vertex entry point, and three never asks for one there: its
`FrontFacingNode.generate()` returns the literal `'true'` whenever
`builder.shaderStage !== 'fragment'`, so three's dump reads
`( ( f32( true ) * 2.0 ) - 1.0 )` in the vertex stage and
`( ( f32( isFront ) * 2.0 ) - 1.0 )` in the fragment. The port declared the
builtin in whatever stage read it, and wgpu refused the vertex module
("Built-in FrontFacing is not available at this stage"). `NodeBuilder`'s
`Node::Builtin` arm now returns `true` for `FrontFacing` in any stage but the
fragment. No earlier rung took this path, because it needs all three: a
double-sided material, a normal map (only the normal map reads the tangent
frame), and a `tangent` attribute. The barn lamp has tangents and normal
maps but is single sided. `PrimaryIonDrive`'s double-sided materials have
tangents but no normal map. coffeemat has all three.

Three's `generate()` also returns `'false'` for a `BackSide` material. The
port does not need that branch: its `negate_on_back_side()` multiplies a
back-sided vector by `-1` and never reads `frontFacing`, as three's does.

**`vec4( backgroundNode )` of a node that is already a vec4 is the node.**
`Background.update()` colours the skybox with
`vec4( backgroundNode ).mul( backgroundIntensity )`. Every background node
the ladder had used before was a colour, a vec3, so
`background_node_color_node` always appended `1.0`.
`webgpu_equirectangular`'s node is `texture( map, equirectUV(), 0 )`, a vec4
sample, and appending to it would build a five-component join. The function
now keeps a vec4 node as it is and appends `1.0` to anything else. Three's
dump shows `DiffuseColor = ( nodeVar0 * vec4<f32>( render.nodeUniform2 ) )`,
the sample times the intensity with no constructor around it, and so does
the port's `dump_wgsl` section `background_equirect`.

Nothing else was missing. `equirect_uv`, `texture_level`, the meshopt
decoder, `KHR_mesh_quantization`, the `KHR_texture_basisu` transcode and
`KHR_texture_transform` were all already in place.
## 44. Compute skinning and points on a `Sprite` (`webgpu_skinning_points`)

### 44.1 A `ComputeNode` read as a value

`Fn( () => { …; return pointPositionArray.toAttribute() } )().compute( n )`
set as a material's `positionNode` does two things in three. Outside the
compute stage, `ComputeNode.generate()` returns its `outputComputeNode`, the
`Fn`'s return value, so the vertex stage reads the attribute. Its
`updateBefore` (`NodeUpdateType.FRAME`) runs `renderer.compute( this )`, once
per frame, before the draw that built it.

The port has `Node::Compute { flow, output }` and `tsl::compute_node( flow,
output )`. The builder's `analyze()` records the flow, deduplicated by
pointer, into `NodeProgram::update_before`, and generates `output` in its
place. `Renderer::draw()` runs each item's update-before list behind the
`FRAME` guard (§57), so the kernel is dispatched through the ordinary
`compute()` path at most once per frame. `onInit` needs no new code: the
existing `compute_dispatch` runs it the first time the kernel's pipeline is
built, so the order is `onInit`, the kernel, then the pass, as in three's
dump.

### 44.2 `computeSkinning( mesh )`

`SkinningNode` in compute mode is `getSkinnedPosition()` over storage copies
of the geometry's `position` (`vec3`, padded to 16 bytes), `skinIndex`
(`uvec4` as `u32`) and `skinWeight`, each indexed by `instanceIndex`. The
result is `bindMatrixInverse * Σ w·B·(bindMatrix * p)`, as a `vec3`.

* **Storage over a CPU array.** `BufferSource::StorageData { init,
  read_only }` is uploaded like `Struct`, at the storage stride
  (`storage_data` pads a `vec3` to four words). Three builds a new
  `InstancedBufferAttribute` per `computeSkinning()` call, and the page calls
  it once per kernel. So two sets of read-only buffers exist, as in three's
  dump.
* **Live uniforms.** `bindMatrix`, `bindMatrixInverse` and
  `objectWorldMatrix( child )` name a specific object, not the render item.
  A kernel has no render item. `UniformSource::Live( LiveValue )` wraps a
  closure over a weak `Node`, which is read whenever the kernel's object
  buffer is written. It is hashed and compared by identity.
* **Bone matrices without a draw.** The mesh is hidden
  (`child.visible = false`), so it never reaches the render list, and
  nothing else would call `skeleton.update()`. `BufferSource::SkeletonBoneMatrices`
  carries the skeleton. `Renderer::skeleton_bone_buffer()` updates it once per
  frame and writes the uniform array, as `SkinningNode.update()` does.

### 44.3 `.toAttribute()` and `Sprite.count`

`StorageArray::to_attribute()` is an `InstanceBuffer` with the storage node's
own `BufferId`. The renderer therefore finds the storage buffer the kernel
wrote, not a copy. Storage buffers now carry `VERTEX` usage. The stride is
the storage stride, so a `vec3` array is read 16 bytes apart (three's dump
declares it `float32x4`). `Sprite.count` (default 1) is the instance count
in `Payload::count()`.

### 44.4 `PointsNodeMaterial.setupVertexSprite()` and `shapeCircle()`

A points material on anything but `Points` offsets the clip position:
`mvp + vec4( positionGeometry.xy * sizeNode * screenDPR / ( viewport.zw / 2 )
* mvp.w, 0, 0 )`. `viewportSize` is `viewport.zw` here because that is what
three's dump reads. Only the `sizeNode` path with `sizeAttenuation = false`
is ported. The renderer's unsupported-field warning names the other two
(attenuation, or no `sizeNode`).

`shapeCircle()` branches on `material.alphaToCoverage &&
renderer.currentSamples > 0` at build time: `fwidth` smoothing, or a hard
`select`. Three reads both inside the `Fn` body. The port puts their
conjunction in `BuildContext::alpha_to_coverage_samples`. The renderer pushes
it around `setup()` and `build()` and adds it to the program's dynamic key.
`PointsNodeMaterial.alphaToCoverage` is `undefined` (false) by default, so
this page takes the hard edge.

### 44.5 Divergences

* **WGSL shape.** Three writes the skinned `bindMatrix * p` product and the
  world position as `let` constants. The port writes them as private vars.
  Its object members are numbered in a different order, and so are its
  storage bindings. The values are the same, and the frame is
  pixel-identical to three's `actual_full.png`.
* **`subgroup_size`.** Three's kernels declare `enable subgroups` and a
  `subgroup_size` builtin they never read. The port does not.

### 44.6 `webgpu_instance_points`: a `StorageInstancedBufferAttribute`

The second page has a kernel that writes each point's size into
`storage( new StorageInstancedBufferAttribute( sizes, 1 ), 'float', n )`. The
material reads the same attribute back with `instancedBufferAttribute()`.
In the port that is `storage_f32( &sizes, Type::F32 )` and
`.to_attribute()`. One `BufferId` means one GPU buffer, filled from `sizes`
and then overwritten by the kernel, which `animate()` dispatches with
`renderer.compute()` before each frame. A `float` array is packed at 4
bytes, as three's `float32` vertex attribute is. The page's `alphaToCoverage:
true` takes `shapeCircle()`'s smoothed edge and turns on the pipeline's
alpha-to-coverage (the frame is multisampled). `vertexColors: true` has no
effect, because the sprite quad has no `color` attribute and three checks
`geometry.hasAttribute( 'color' )`. The example leaves it off and says so.
The smoothed branch is built only under a renderer, from the frame's
sample count.

## 51. `alphaHash` and multi-material groups (`webgpu_materials_alphahash`, `webgpu_materials_arrays`)

Neither page is graded. Three.js itself fails its own reference for both
on this machine: 3782 and 251 pixels. The port's frames are pixel-identical
to three's frames here (see the two progress docs). This section records what
was ported so a machine where three hits the reference can grade them as they
stand.

### 51.1 `alphaHash`: what three does

`NodeMaterial.setupDiffuseColor()` runs after the alpha test and before the
opaque `diffuseColor.a = 1`:

```js
if ( this.alphaHash === true ) {
    diffuseColor.a.lessThan( getAlphaHashThreshold( positionLocal ) ).discard();
}
```

`getAlphaHashThreshold` (`nodes/functions/material/getAlphaHashThreshold.js`)
is Wyman and McGuire's hashed alpha test. The pixel scale comes from
`max( length( dpdx( position ) ), length( dpdy( position ) ) )`. It is
bracketed by the two neighbouring powers of two, and each is hashed with
`hash3D( floor( 2^n * position ) )`. `hash3D` is `hash2D( vec2( hash2D(
xy ), z ) )`, and `hash2D` is `fract( 1e4 * sin( 17 x + 0.1 y ) * ( 0.1 + abs(
sin( 13 y + x ) ) ) )`. The two hashes are mixed by `fract( log2( pixScale ) )`
and then passed through the uniform-distribution CDF. The CDF's three cases
are a nested `select`, and the result is clamped to `[ 1e-6, 1 ]`. The outer
function has a `setLayout`, so it becomes a real WGSL `fn`; the two hashes are
plain `Fn()`s, inlined at each call.

`src/nodes/alpha_hash.rs` builds the same graph: `shader_fn` with the layout,
and `inline_fn` for the hashes. `Material.alpha_hash` is the flag, and
`node_material.rs` emits the discard at three's point in `setup_diffuse_color`.
The two pages' materials pay nothing when the flag is off.

### 51.2 Multi-material groups: what three does

`Mesh.material` may be an array. `Renderer._projectObject()` handles it like
this:

```js
if ( Array.isArray( material ) ) {
    for ( const group of geometry.groups ) {
        const groupMaterial = material[ group.materialIndex ];
        if ( groupMaterial && groupMaterial.visible ) {
            renderList.push( object, geometry, groupMaterial, groupOrder, z, group, clippingContext );
        }
    }
}
```

Every render item carries its `group`. Opaque or transparent is decided per
group material. `RenderObject.getDrawParameters()` intersects the geometry's
`drawRange` with `[ group.start, group.start + group.count )` and clamps it to
the index or position count. Render objects are keyed by ( object, material,
… ), so two groups that share a material share a pipeline and bindings, and
differ only in the draw call.

The port keeps the array form in a separate field, `Mesh.materials`, created
by `Mesh::with_materials( geometry, materials )`, with `material: None`. The
alternative, making `Mesh.material` an enum, would have touched every call
site in the port for one page. `Payload::material_array()` exposes it.
`render_list.rs` pushes one `RenderItem` per group, with `group: Some( group )`.
`RenderItem::material( object )` is the single place that resolves `material[
group.materialIndex ]`, so the renderer never reads `object.material()`
directly for a drawable. The draw builder, the transmission probe, the
opaque/transparent split and both shadow passes (planar and point) all use it.
`Renderable.group` feeds the draw-range intersection in `src/renderer/mod.rs`,
which is three's arithmetic in `u64`. `geometry.addGroup()` already existed
(`BoxGeometry`, the cylinder, extrude); nothing downstream of it did.

### 51.3 Checked against

`dump_wgsl`'s `materials_alphahash` against three's `m13` (vertex) and `m14`
(fragment), for the instanced, instance-coloured standard material under a
PMREM environment. `getAlphaHashThreshold` has the same statements in the
same order: the log2/exp2/floor/ceil bracket, the two `hash3D`s, the mix, the
CDF and the clamp. The discard sits between the alpha test's place and the
opaque clamp, as in three. `webgpu_materials_arrays` builds no new WGSL. Each
group draws with the program of an ordinary `MeshStandardMaterial`, which the
ladder already checks.

### 51.4 Divergences specific to this section

* **Naming.** The port writes `var nodeVarN` where three writes `let
  nodeConstN`. This is the §8 class.
* **The CDF's `cases` vector.** Three writes `vec3( … )` inline in each branch
  of the nested `select`, as `.x`, `.y`, `.z`. The port's usage counter sees
  the node used more than once within the branch scope and promotes it to a
  var in each branch. The value and the pixels are the same.
* **Array materials only on `Mesh`.** `InstancedMesh`, `SkinnedMesh`,
  `BatchedMesh`, lines and points keep a single material (`materials` is
  empty). Three allows arrays there too, but nothing on the ladder uses them.
* **Not in raycasting.** Three's `Mesh.raycast` walks the groups, tests each
  with `material[ group.materialIndex ].side`, and reports that
  `materialIndex`. The port's raycaster still reads the single `material`, so
  a `with_materials` mesh is tested as one front-sided mesh over its whole
  draw range, with `face.materialIndex` 0. No graded page raycasts one.
## 56. `copyTextureToTexture` (`webgpu_textures_partialupdate`)

The page patches a loaded texture in place: every tenth of a second a 32 x 32
`DataTexture` is refilled with one random colour and
`renderer.copyTextureToTexture( dataTexture, diffuseMap, null, position )`
copies it into `Carbon.png` at a random multiple of 32 texels. Nothing in the
node graph changes. The shader is the plain `MeshBasicMaterial` with a `map`
that §5 already builds, and the dump's `m01` has nothing new in it.

### 56.1 The port

`Renderer::copy_texture_to_texture( src, dst, src_region, dst_position )` is
`Renderer.copyTextureToTexture()` and `WebGPUBackend.copyTextureToTexture()`
at `srcLevel = dstLevel = 0`:

* **Both textures are updated first.** Three calls
  `_textures.updateTexture()` on each, so the data texture's `needsUpdate`
  (its bytes were just rewritten) is uploaded before the copy reads it. The
  port calls `ensure_texture_2d()` on both, which is the same thing.
* **The region is in GPU texel rows.** The default region is the whole source
  image and the default position is the destination's origin. `Box2` gives
  `min` and `max`, and the extent is `max - min`. The coordinates are those of
  the GPU texture after the upload's `flipY`. `Carbon.png` is uploaded
  flipped and the data texture is not (`DataTexture.flipY = false`), so row
  `y` of the destination is `y` texels up from the bottom of the image. The
  e2e rung checks exactly that.
* **One encoder, one submit.** Then, if the destination has
  `generateMipmaps` and more than one level, its chain is regenerated. Three
  also checks `mipmapsAutoUpdate`, which the port does not have, so it is
  always on. The page turns `generateMipmaps` off, so the branch does not run
  here.
* **`COPY_SRC` on every uploaded texture.** `WebGPUTextureUtils.createTexture()`
  gives every texture `TEXTURE_BINDING | COPY_DST | COPY_SRC`. The port had
  left out `COPY_SRC`, which wgpu needs on a copy's source. Adding a usage
  flag changes no pixels, and the ladder confirms it.

`Texture::data_rgba8` is `new DataTexture( Uint8Array, w, h )`: `RGBAFormat`,
`UnsignedByteType`, and `DataTexture`'s own `flipY = false`,
`generateMipmaps = false` and `NearestFilter`.

### 56.2 What the grader sees, and what it does not

Under the pinned clock `timer.getElapsed()` is 0 on every frame, so
`elapsedTime - last > 0.1` never holds and neither three nor the port copies
anything before the graded frame. The screenshot is the untouched texture. The
copy path is gated by the rung's second half instead: the test moves the
clock to 150 ms and lets `animate()` make one copy from the seeded
`Math.random()` sequence (`randInt( 1, 16 )` twice, then the colour). It then
asserts that the pixels that changed are exactly the 32 x 32-texel block where
three's semantics put it, within two pixels, and that the block shows the
copied bytes. This checks the port against three's documented behaviour, not
against a reference image, so it is not a second comparator.

### 56.3 Page quirks reproduced

* **The bytes are linear.** `color.setHex( Math.random() * 0xffffff )` converts
  from sRGB, so the bytes written are the *linear* channels. They go into an
  sRGB texture, which decodes them once more.
* **The alpha is 1, not 255.** `data[ stride + 3 ] = 1` is kept. The
  material is opaque, so `DiffuseColor.w = 1.0` hides it.

## 50. `RotateNode`'s `vec3` branch, `wireframe`, and `CameraHelper` (`webgpu_layers`, `webgpu_camera`)

### 50.1 `rotate( vec3, vec3 )`

`tsl::rotate` now ports both branches of `RotateNode.setup()`. The `vec3`
branch builds one `mat4` per axis:

```js
const rotationXMatrix = mat4( vec4( 1, 0, 0, 0 ), vec4( 0, cos( rotation.x ), sin( rotation.x ), 0 ), … );
…
return matrixMap[ order[ 0 ] ].mul( matrixMap[ order[ 1 ] ] ).mul( matrixMap[ order[ 2 ] ] ).mul( vec4( positionNode, 1.0 ) ).xyz;
```

Only the default `'XYZ'` order is ported, because `rotate()`'s third argument
is not used on the ladder. Each `rotation.x`, `cos( rotation.x )` and
`sin( rotation.x )` is a new node in three, so the port builds each one anew
too. Sharing them would turn the inline `cos( nodeConst1.x )` calls in three's
WGSL into temps. Only `rotation` itself is one node, used twelve times, and the
builder hoists it: `nodeConst1` in three's `webgpu_layers` `m03`, a `nodeVar`
in the port (the same temp spelling difference as elsewhere).

### 50.2 `material.wireframe`

No shader reads it. In three it changes three things, all in the renderer:

* `WebGPUUtils.getPrimitiveTopology()`: `isLineSegments || ( isMesh &&
  wireframe )` is a `line-list`. The port's `Primitive::of` takes the
  material's flag and records it as `Primitive::wireframe`, which is true only
  for a mesh.
* `Geometries.getIndex()` swaps the geometry's index for
  `getWireframeIndex()`'s: each triangle `a b c` becomes `a b b c c a`, read
  from the index, or from the vertex order when there is no index. The port
  builds it once per geometry (`GeometryGpu::wireframe_index`) the first time
  a wireframe material draws that geometry. It is always `uint32`. Three
  builds a `Uint16BufferAttribute` below 65535 vertices, but
  `WebGPUAttributeUtils.createAttribute()` widens every non-normalized
  `Uint16Array` to `Uint32Array` on upload, and three's dump of
  `webgpu_camera` shows `format: "uint32"`.
* `RenderObject.getDrawParameters()`'s `rangeFactor = 2` scales `drawRange` to
  the doubled index count.

Divergence: three rebuilds the wireframe index when the geometry's index or
position version moves. The port's index is not versioned (a changed index
is a new geometry), so the wireframe index lives and dies with the geometry.

### 50.3 `CameraHelper` and a shared matrix

`CameraHelper` is a `LineSegments` of 50 vertices with vertex colours.
`update()` un-projects 21 named NDC points through
`camera.projectionMatrixInverse` alone, so the geometry is in the camera's
local space. Its matrix places it:

```js
this.matrix = camera.matrixWorld;
this.matrixAutoUpdate = false;
```

That line shares the matrix *object*, it does not copy it. Every
`updateMatrixWorld()` traversal that reaches the helper multiplies in whatever
the camera's world matrix holds at that moment. The port has no shared
`Matrix4`s, so `Object3D::matrix_alias` holds a `WeakNode` to the camera, and
`update_own_matrix_world` copies that node's `matrix_world` into `matrix` just
before composing. That is the point where three would read the shared object.

`webgpu_camera` shows why the timing has to be exact. The helper is added to
the scene before `cameraRig`, so within one traversal it is visited before its
camera. The first `render()` of a frame gives it the camera's world matrix
from before the rig's `lookAt()`. The second gives it the one the first
traversal computed. Only the second is visible (`activeHelper.visible` is
toggled between the two renders), and the port draws it where three does,
pixel for pixel.

`RenderCamera::node()` is how the helper finds the camera's node. The port's
`OrthographicCamera` is not a scene-graph node, so it returns `None`, and its
helper takes a one-time copy of the camera's world matrix instead. That is a
divergence, and `webgpu_camera` never shows it: the orthographic helper is
hidden on every frame the page draws.

`camera.reversedDepth` is not on the port's cameras, so `update()` takes
near/far from the coordinate system alone. `toneMapped: false` has no
counterpart, as with `GridHelper`.

### 50.4 A legacy `PointsMaterial` is opaque

`NodeLibrary.fromMaterial()` builds the node material and then assigns every
property of the legacy one over it. A `PointsMaterial` therefore gives a
`PointsNodeMaterial` with `transparent = false`, not the `true` that
`PointsNodeMaterial` inherits from `SpriteNodeMaterial`. Three's dump of
`webgpu_camera`'s points pipeline has no blend state, and its fragment ends
in the opaque `DiffuseColor.w = 1.0`. The page sets `transparent = false`
after `PointsNodeMaterial::points()`. `webgpu_postprocessing_ca` also passes a
legacy `PointsMaterial` but keeps `transparent`. That rung is green, and it
was not changed here. Moving it to the opaque list would be a separate
change, checked against that page's own dump.

## 58. `webgpu_multisampled_renderbuffers`, an ignored rung on §50's wireframe

The page draws two `InstancedMesh`es of fifty boxes, one with `wireframe: true`,
into a `RenderTarget` with `samples: 4`, then shows `renderTarget.texture`
through a `QuadMesh`. Both halves already exist in the port. The multisampled
target (an MSAA colour attachment resolved into `rgba8unorm`, and a
multisampled `depth24plus`) is the existing `RenderTarget` path. The wireframe
is §50.2's `Material.wireframe` from `webgpu_layers`. The rung adds no API.

Two details of three's wireframe that §50.2 leaves out do not reach this page:

* `NodeBuilder.isFlatShading()` is `flatShading && !wireframe`, but
  `MeshBasicMaterial` has no flat shading to turn off.
* The index is `uint16` below 65535 vertices in three and always `uint32` in
  the port. The format does not change which lines are drawn.

**Why the rung is ignored.** Three itself scores 2405 of 100000 pixels against
`screenshots/webgpu_multisampled_renderbuffers.jpg` on this machine (Intel Iris
Xe, Mesa 25.3.6). Every one of those pixels is on a wireframe line: Vulkan
leaves line rasterization to the implementation, and the reference came from
another GPU. The port's frame is measured against three's own frame for the
page (`tools/dump-webgpu.mjs`), and
`docs/webgpu_multisampled_renderbuffers-progress.md` gives the counts. As with
`webgpu_textures_anisotropy`, the e2e test is `#[ignore]`d with that reason and
the page stays in the steady-frame strip. It has no README, web or viewer
registration, and the grader is not loosened.
## 54. The EON diffuse lobe and `KHR_materials_diffuse_roughness` (`webgpu_loader_gltf_diffuse_roughness`)

`MeshPhysicalMaterial.diffuseRoughness` turns the Lambert diffuse lobe into
the Energy-preserving Oren-Nayar lobe (Portsmouth et al. 2025), as
`BRDF_EON.js` implements it. `webgpu_loader_gltf_diffuse_roughness` loads
Khronos' `DiffuseRoughnessParameterSweep.glb` under a PMREM of
`RoomEnvironment`. It is a grid of spheres whose
`KHR_materials_diffuse_roughness.diffuseRoughnessFactor` runs from 0 to 1.

### 54.1 What three does, and what the port does

* **`useDiffuseRoughness`.** `MeshPhysicalNodeMaterial` sets it when
  `diffuseRoughness > 0` (or there is a `diffuseRoughnessMap`).
  `setupVariants()` then writes the `DiffuseRoughness` property from the
  clamped `materialDiffuseRoughness` uniform. The port writes it in the same
  place, just before the clearcoat assignments, through
  `tsl::diffuse_roughness()` and `tsl::material_diffuse_roughness()`
  (`UniformSource::MaterialDiffuseRoughness`, object group).
* **`PhysicalLightingModel`.** With the flag on, three changes three terms:
  * `direct()` uses `BRDF_EON( lightDirection, diffuseColor, roughness )`
    times `1 - metalness` in place of `BRDF_Lambert`.
  * `indirectDiffuse()` scales irradiance by `EON_DirectionalAlbedo( ... )`
    / π in place of `diffuseColor`.
  * `indirectSpecular()` uses the same albedo where it would use
    `diffuseContribution`.

  `physical::Physical` gains a `diffuse_roughness` flag. It picks
  `brdf_eon()` and `eon_diffuse_albedo()` at the same three points.
* **The constants.** `FON_A = 1/2 - 2/(3π)`, `FON_AVG = 2/3 - 28/(15π)` and
  the `1e-7` epsilon are written to the same digits as three's, so the dump
  diffs clean.
* **`rho ≤ ε` falls back to Lambert.** Three does this through a
  `select()`, which the port writes as its usual if/else into a var.
* **`GLTFLoader`.** `GLTFMaterialsDiffuseRoughnessExtension` reads
  `diffuseRoughnessFactor` (default 0). Like the other physical extensions,
  its presence promotes the material to `MeshPhysicalMaterial` whatever the
  factor.

### 54.2 The page's winding flip

The page walks the scene and swaps index `i + 1` and `i + 2` of every
triangle, because "the draft sample asset currently uses clockwise triangle
winding". The port does the same with `Index::set_x` on a clone of each
distinct geometry. It keys a map by pointer, so a geometry shared by several
meshes is flipped once, as three's loop does through its `Set` of visited
geometries.

### 54.3 Checked against three's dump

`dump_wgsl`'s `gltf_diffuse_roughness_on` was diffed against three's
fragment shader for the sweep's material. The `DiffuseRoughness` assignment
comes in the same place, the two EON `if/else` blocks (direct and
directional albedo) have the same arithmetic and constants, and the
uniform order is the same (`diffuseRoughness` is `nodeUniform9` in both).
`gltf_diffuse_roughness_zero` is the Lambert shader, unchanged.

### 54.4 Divergences

* **`diffuseRoughnessMap` is not ported.** Nothing on the ladder has one.
  The loader reads only the factor and says so in a comment.
* **A hoisted temp.** In the `rho > ε` branch the port writes
  `nodeVar7 = clamp(...); nodeVar6 = nodeVar7;` where three assigns
  directly. The value is the same.
* **`indirectDiffuse`'s `diffuse` is inlined.** Three makes it a `toVar()`.
  This divergence was already there.
* **The grader cannot see the lobe.** The page grades at 0 pixels with the
  EON lobe switched off as well, because pixelmatch's 0.1 YIQ threshold is
  wider than anything the lobe moves. With it on, the frame differs from the
  Lambert frame by up to 15 levels in 255 over about 73000 pixels. Against
  three's `expected.jpg`, the mean absolute error in the sphere grid is
  1.35 levels with EON and 3.60 without. So the lobe is checked by the dump
  and by that measurement, not by the pixel count.

### 54.5 `scene.environmentNode` as a graph (`webgpu_cubemap_mix`)

`webgpu_cubemap_mix` sets `scene.environmentNode` to
`mix( pmremTexture( cube2 ), pmremTexture( cube1 ), oscSine( time.mul( .1 ) ) )`,
and `scene.backgroundNode` to the same node with `.context( { getTextureLevel:
() => float( .5 ) } )`.

Both `pmremTexture()` calls have no UV and no level of their own.
`PMREMNode.setup()` takes them from the build context:
* `EnvironmentNode.setup()` builds the whole graph twice, once under
  `createRadianceContext()` (the reflect vector, `roughness`) and once under
  `createIrradianceContext()` (`normalWorld`, 1). With a clearcoat it builds
  it a third time.
* `Background.update()` builds it under `backgroundRotation.mul(
  normalWorldGeometry )` and `backgroundBlurriness`.
* The inner `.context()` wins over both for the level.

The port has no node context. Before this page the environment was always a
`PmremHandle`, and `environment::setup` called its `sample( uv, level )`
directly. Now the environment is one of two things:

* `environment::EnvironmentNode`: an `Rc<dyn Fn( uv, level ) -> NodeRef>`
  with an identity. It is the graph as a function of the two values the
  context would supply, and the page's closure calls `PmremHandle::sample`
  for each `pmremTexture()` leaf. `with_texture_level( level )` is
  `.context( { getTextureLevel } )`, and it is a new node, as `.context()`
  is.
* `environment::Environment`, which is `Pmrem( PmremHandle )` or
  `Node( EnvironmentNode )`. `SetupContext::environment` and
  `environment::setup` take it.

`Scene::environment_node` is `scene.environmentNode`, and it wins over
`Scene::environment` as `NodeManager.getEnvironmentNode()` does.
`Background::EnvironmentNode` is the background case, which
`background_environment_color_node()` builds. Both are keyed by the node's
identity, as `Background::Node` is.

Each call of the closure builds the graph again, which matches the dump:
three's `m10` repeats the `mix` and the `oscSine` for `radiance` and for
`iblIrradiance`, and so does the port's `cubemap_mix_material`.

### 54.6 `webgpu_cubemap_mix`: checked against

* **`cubemap_mix_background` against `m08`.** It has the same two
  `textureSampleLevel`s, each with its own `materialEnvRotation` multiply and
  its own `clamp( 0.5 )`, and the same `mix` and `sin`. The only difference
  is that the port computes `backgroundRotation * vec4( normalWorldGeometry,
  1 )` once and shares it between the two reads. Three calls `getUV()` once
  per leaf and repeats it. The value is the same.
* **`cubemap_mix_material` against `m10`'s environment half.** The reflect
  vector is shared by both radiance reads and each read rotates it itself,
  as three does (`nodeConst12`, then `nodeConst13` and `nodeConst15`). The
  irradiance reads are the same.

### 54.7 Divergences specific to `webgpu_cubemap_mix`

* **The graded frame shows one cube.** The harness pins `time` to 0, where
  `oscSine` is 0, so the mix is all `cube2`, the Milky Way. The Pisa cube's
  PMREM is still generated and sampled, but it gets weight 0.
## 55. `reflector()` — planar mirrors as nested renders (`webgpu_mirror`)

`src/nodes/utils/ReflectorNode.js` is two nodes. `ReflectorNode` is a
`TextureNode` whose uv is `screenUV.flipX()` and whose uv matrix is off
(`setUpdateMatrix( false )`). `ReflectorBaseNode` is an `updateBefore` node of
type `RENDER`. Right before the object whose material carries it is drawn, it
renders the scene into a `HalfFloatType` target sized to the drawing buffer
times `resolutionScale`. It renders from a virtual camera, which is the real
camera mirrored in the plane of `reflector.target` (a point on the plane at
its world position, its world +Z the normal). The virtual camera's projection
has its third row replaced so that the near plane is the mirror plane
(Lengyel's oblique clip). It then points `textureNode.value` at that target.

The port is `src/nodes/reflector_node.rs` (the nodes and their state) and
`src/renderer/reflector.rs` (`updateBefore()`, which is a nested
`renderer.render()` and so has to live with the renderer). The
`updateBefore()` is a line-by-line port: the facing-away early-out and its
`hasOutput` clear, the reflected view, look target and up vector, the
oblique projection, hiding the carrier's material for the length of the
render, and saving and restoring the render target, MRT and `autoClear`.

### 55.1 What the dump shows, and why the order matters

`webgpu_mirror` has two mirrors, the floor (`R19`) and the back wall (`R20`).
Both use the default `bounces: true`, so each one also renders while the other
is rendering. Three's dump is 33 passes:

* pass 0 is the main pass;
* pass 1 is `R19` from `V1`, and pass 2 is `R20` rendering from `V2` *inside*
  pass 1;
* pass 30 is `R20` from `V3`, and pass 31 is `R19` rendering from `V4` inside
  pass 30.

The passes in between are mipmaps and the output transform. A nested render
is submitted before the render around it. Every draw binds whatever
`textureNode.value` is when the draw is *recorded*. That is the target of
`virtual( current camera )`, and it is not always the last target the
reflector rendered into. For example, the main pass's floor is recorded
after `R20`'s nested render has moved `R19.value` to `V4`'s target, but it
binds `V1`'s target, because it was recorded before that happened.

### 55.2 Divergence: the pre-pass and per-draw overrides

The port records a pass only once it has built every item, so it cannot
interleave a nested render between two draws of the same pass. Instead,
`render()` walks the items in draw order before it records anything
(`Renderer::update_reflectors`). For each item it looks up the program the
draw will use and scans its texture bindings for a reflector's default
texture. It fires each reflector's `updateBefore()` once per `render()` (three's
`renderId` check), and it snapshots `( default texture, value )` into the item
(`Renderable::texture_overrides`). `draw()` substitutes the snapshot when it
resolves that item's bind groups. The renders happen in the same order and
are submitted before the outer pass, and each draw sees the texture three's
would.

Because the graph only holds bindings, three's single module-level
`_defaultRT` becomes one default target per reflector. That texture's id is
how the renderer tells a reflector binding from any other texture. A
thread-local registry maps the id to the reflector. The registry holds the
reflector strongly, since in the port the material graph holds only the
texture node. It drops a reflector once nothing but the reflector itself
holds that default texture any more.

A render nested inside another neither resets `renderer.info` nor starts a
new frame (`Renderer::call_depth`). It is part of the frame around it.

`RenderCamera::id()` was added because `virtualCameras` is a `WeakMap` keyed
on the camera object. The virtual camera is taken out of its map for the
length of its render, so a nested update of the same reflector cannot alias
it.

### 55.3 WGSL

`dump_wgsl` sections `mirror_vertical` and `mirror_ground` match three's `m06`
and `m08` statement for statement: `nodeVar0 = fragCoord.xy /
render.nodeUniform1`, the sample at `vec2( 1.0 - nodeVar0.x, nodeVar0.y ) +
offset` with no uv matrix, and the floor's `mix( vec4( white, 1 ), reflection,
decal.w )`. The only difference is that the port parenthesises `( 1.0 -
nodeVar0.x )`.

### 55.4 Not ported

`generateMipmaps`, `depth` (the reflector's `getDepthNode()`) and
`reflector.forceUpdate` from outside are not ported, since no graded page
uses them. The clip bias is 0, as in three.
## 53. `webgpu_tsl_halftone` and `webgpu_tsl_earth` — a deferred `Fn()` as `outputNode`, and `bumpMap()` of an expression

The page mixes two halftone dot screens into every material's `output`:
`material.outputNode = halftones( output )`, where `halftones` and `halftone`
are TSL `Fn`s. Each screen is a rotated grid in screen space
(`screenCoordinate / screenSize.yy`), with dots sized by how far
`normalWorld` points along a light direction. The page applies it to a
default `MeshStandardNodeMaterial` on a torus knot and a sphere, and to every
material of the skinned `Michelle.glb`. Nothing new was needed in the builder:
`rotate`, `mod`, `remapClamp`, `step` and the split `Output.x = …` assign
were all there.

### 53.1 `outputNode` runs in its material's context

A TSL `Fn` body is not run where it is called. It runs inside the build of the
material that uses it, so `normalWorld` inside `halftones` reads *that*
material's `normalView`. For Michelle that is the normal-mapped normal,
negated on back faces because the GLTF material is `DoubleSide`. The port's
graph is eager. Built at the call site in `init()`, with no material in scope,
`normal_world()` keyed on the bare geometric normal. The fragment then
re-assigned `normalView = normalViewGeometry` just ahead of `normalWorld`,
which put 134 pixels on Michelle's hair and body and failed the rung.

The port already had a seam for exactly this: `scene.fogNode`'s factor is held
in an argument-less inline `Fn` call and run by `resolve_fog_factor` inside
`NodeMaterial` setup. That body is now `tsl::resolve_fn_call`, and
`resolve_fog_factor` delegates to it. The same function runs a deferred
`outputNode` in `node_material::setup_inner`. The example wraps `halftones`'
body in `call( &inline_fn( 0, … ), vec![] )`, so each material runs it once
with its own normal, and the body's normal is the one the lighting used.
Only an argument-less inline call is resolved. Every other `outputNode` is
used as it is, and no existing rung has one of those, so the ladder did not
move.

The one divergence is that three passes `output` as the `Fn`'s argument, while
the port's body closes over `output_property()`. It is the same node.

### 53.2 Checked against

`dump_wgsl`'s `dump_tsl_halftone()` was compared with three's dump:

* **`tsl_halftone_default` against `m00` / `m01`.** The halftone tail is
  three's, statement for statement. The lighting has the same terms in a
  different order. Three emits the DFG lookup and the dielectric scattering
  first and zero-initialises each accumulator where it is first used. The
  port zero-initialises them all up front (twice, until issue #281) and emits the directional
  light before the DFG. Three also writes `normalView` through
  `NORMAL_normalView = normalViewGeometry` where the port assigns it directly.
  The rest is spelling: `fragCoord` is the first fragment parameter rather
  than the last, and a `nodeVarN` stands where three writes
  `let nodeConstN`. None of it changes a value, and the frame shows that.
* **`tsl_halftone_body` against `m03` / `m04`** (`Ch03_Body`: physical,
  `DoubleSide`, normal map, 65 bones). After the fix, the halftone tail reads
  the TBN-mapped `normalView` exactly as three's does. The rest is the same
  reordering and spelling as the default material, plus the numbering of
  varyings and uniforms.
  The skinned vertex shader is the one the existing skinning path already
  emits. Three writes the bone-matrix sum out three times inside the
  `mat3x3` for `normalLocal`, and the port holds it in one var.

The port's 800x500 frame is pixel-identical to three's own
`actual_full.png`. Three itself scores 93 of 100000 pixels against the
reference JPEG on this machine, and so does the port.

### 53.3 `webgpu_tsl_earth`: `bumpMap()` of an expression

The globe's normal is `bumpMap( max( texture( map ).r, cloudsStrength ) )`,
a height built from two taps rather than one map's `.r`. Three's
`dHdxy_fwd` handles any `textureNode` by sampling it three times under a
`context( { getUV, forceUVContext: true } )`. That context moves every
default-uv texture tap inside the expression to `uv`, `uv + dFdx( uv )` and
`uv + dFdy( uv )`, and each tap still goes through its map's uv matrix. The
port's eager graph has no such context. `tsl::bump_map_with( height, scale )`
calls `height` once per tap and hands it a stand-in for `texture( map )`
that samples at that tap's uv. `bump_map( map, scale )` is now
`bump_map_with( |texture| texture( map ).x(), scale )`, which builds the same
nodes as before.

A node the closure captures instead of building through the stand-in is
shared by all three taps. That is what three does with `cloudsStrength`,
which samples at an explicit `uv()`: its dump has the same `nodeConst0` in
all three `max()`es, and so does the port's.

The rest of the page needed nothing new: `positionWorld`, `cameraPosition`,
`normalWorldGeometry`, `smoothstep`, `remap`, `step`, a `roughnessNode` and
an eager `outputNode` (it reads only `normalWorldGeometry`, which does not
depend on the material). The `BackSide` transparent atmosphere is a
`MeshBasicNodeMaterial` whose `outputNode` replaces its colour.

### 53.4 `webgpu_tsl_earth`: checked against

* **`tsl_earth_globe` against `m01` / `m02`.** The bump section is three's
  statement for statement, including the order of the taps: the `dFdx` tap,
  then `Hll`, then the `max()`, then the `dFdy` tap. One divergence: three
  gives each `texture()` call its own uv-matrix uniform (`nodeUniform5` for
  the roughness tap, `nodeUniform14` for the bump taps). The port keys the
  uniform by map and slot, so both read one. The matrices are the same
  identity. The lighting is reordered as in §53.2, and the `outputNode` tail
  is three's.
* **`tsl_earth_atmosphere` against `m03` / `m04`.** The `outputNode` is
  three's. Three's `BasicLightingModel` preamble writes `indirectDiffuse`
  through a `vec4` and the port's writes `Output` directly. That value never
  reaches the target, because `outputNode` replaces it.

The port scores 0 of 100000 pixels, and so does three's own frame. Against
three's 800x500 frame, 27781 pixels differ by one or two levels across the
globe, and 9 isolated ones near the sun's highlight differ by up to 75.
The likely source is the filtering of the three 4096x2048 JPEGs (mip
generation, 8x anisotropy). That was not pinned down, since none of it
reaches the grader's threshold.
## 57. The renderer-owned `NodeFrame` and its three update phases (issue #162)

### 57.1 What three does

A node can ask to be called around the draws that reach it. It says how
often with `updateBeforeType`, `updateType` and `updateAfterType`, each a
`NodeUpdateType`: `NONE`, `FRAME` (once per frame), `RENDER` (once per
`render()` call) or `OBJECT` (every draw). `Renderer._renderObjectDirect()`
runs `nodes.updateBefore( renderObject )`, then `updateForRender`, the draw,
and `nodes.updateAfter( renderObject )`. `NodeFrame` holds the clock
(`frameId`, `renderId`, `time`, `deltaTime`) and one map per phase that
stamps each node with the `frameId` / `renderId` it last ran in.

`updateBeforeNode()` writes the stamp *before* it calls the node and puts the
old one back if the call returns `false`. `updateNode()` and
`updateAfterNode()` write it only after a call that did not return `false`.
The early stamp is what stops a pass from recursing: a pass's own scene
render reaches the pass again and finds it done. `renderId` is `info.calls`
for the render that is running. A nested render puts the outer value back
when it returns.

`PassNode`, `RTTNode`, `BloomNode` and `ComputeNode` all use
`updateBeforeType = FRAME`. A pass renders the first time in a frame that a
draw samples its texture, from inside that draw. That is why three's
canvas `beginRenderPass` is recorded before the passes it samples, but
submitted after them.

### 57.2 The port

`nodes::frame::NodeFrameState` is the renderer's `NodeFrame`: the clock,
the render id and the stamp maps. `Renderer::node_frame()` reads it.
`nodes::NodeFrame<'a>`, the object and occlusion view a per-object uniform is
handed (§39), stays as it was. It is the per-draw slice of the same frame.
`NodeUpdateType` and the `NodeUpdate` trait (`update_before_type()` …
`update_after( &mut Renderer ) -> bool`) are the node half. A method is handed
the renderer rather than the frame, and reads the clock back through
`renderer.node_frame()`.

* **Collection.** The builder puts every update node a material reaches into
  `NodeProgram::update_before` / `update` / `update_after`, deduplicated by
  reference, in the order `analyze()` meets them. The lists are cached with
  the program, so a steady frame walks three short lists and no graph:
  `steady_frame_builds_nothing` and `STEADY_FRAME_CEILING` do not move. The
  nodes that take part are:
  * a `ComputeFlow` read as a value (§44.1, `FRAME`, before);
  * a `CustomNode` that overrides the new trait methods (§45);
  * a pass whose texture the material samples (below).
* **Order.** `Renderer::draw()` runs each item's update-before list, then its
  update list, before the item is encoded. It runs the update-after list
  once the item is recorded. A pass rendered from an update-before is a
  nested render with its own submit, which happens before the outer pass's
  encoder is submitted. So the GPU sees the order three's does.
* **Guards.** `NodeFrameState::claim()` and `settle()` split three's three
  `update*Node()` methods at the call. `claim` takes the before-stamp early,
  and `settle` puts it back on `false`, or writes the late stamp for the
  other two phases. `OBJECT` always runs.
* **Skeletons.** `skeleton.update()` (`SkinningNode.update()`) runs behind the
  `FRAME` guard of the update map, keyed on the skeleton. This replaces the
  renderer's `frame_skeletons` set, and the compute path replaces
  `frame_computes`. There is one frame notion, not three.

### 57.3 Where a frame starts and ends

Three's animation loop calls `nodeFrame.update()` once per display frame.
The port has no loop that it owns (the viewer, the web shell and the e2e
harness each drive their own). So a frame **opens at the first `render()` or
`render_quad()` after the last one closed**, and **closes at the end of a
render to the screen**: no render target, and not nested inside another
render. A render into a target, whether a pass's scene or a bloom's quads,
belongs to the frame it is part of. `frame_id` counts these frames, and the
`frameId` uniform now reads it too. Before, it counted every `render()`.
`time` and `deltaTime` advance once per frame, as three's do. Under the
pinned clock of the e2e harness they stay 0.

`renderId` is a counter that never resets, taken at the start of every
render and put back when a nested render returns. `info` resets only at the
start of an outermost render (`call_depth == 0`), as three's `info.reset()`
does, which never runs for a nested pass. A nested scene render also clears
`fullscreen_pass` for its own duration and restores it afterwards.

### 57.4 Passes render from `update_before`

`PassNode`, `RttNode` and `BloomNode` are now `Rc` handles. A clone shares
the node, and `Deref` reaches its state. `pass( scene, camera )` takes a
`SceneRef` (`Rc<RefCell<Scene>>`) and a `CameraRef`
(`Rc<RefCell<dyn RenderCamera>>`), and `set_scene` sets them later. That is
the `&mut Scene` the old explicit call borrowed, now shared the way three
shares it. Configuration setters take `&self`.

Three's `PassTextureNode` carries its `passNode`, and an `RTTNode` is its own
texture node. The port's texture node is a bare `Node::Texture`, so the link
sits beside the texture instead. `frame::register_texture_update( texture_id,
&node )` records which node fills which texture, as a `Weak`. After binding
layout, the builder looks up every sampled texture and adds that node to the
program's update-before list.

* A pass links its output and each MRT attachment. It links its depth
  texture only if it made that texture. The deferred example shares one
  depth texture between passes, and the pass that did not make it must not
  claim it.
* A bloom links `horizontal[0]`, the texture its `node()` samples. Its own
  blur also reads that target. The early before-stamp makes the bloom's own
  draw of it a no-op, as three's does for a pass that reaches itself.

**Divergence:** the link is on the texture, not on the node. Any draw that
samples a pass's texture, through any texture node, runs the pass once per
frame. In three, only a draw that samples the pass's `PassTextureNode` does
this. No ladder page samples a pass's target through a plain `texture()`.

The examples now do what their pages do: `renderPipeline.render()`, or
`renderer.render( scene, camera )` for a mesh that samples an RTT. They hold
the scene and camera as `Rc<RefCell<…>>`. `controls_and_camera` then lends
the camera as a `RefMut`. The viewer and the web shell take either kind
through `cameras::CameraMut` and hand `OrbitControls` a
`&mut PerspectiveCamera` as before.

### 57.5 The explicit `render()` is removed

`PassNode::render`, `RttNode::render` and `BloomNode::render` were
`#[deprecated]` forwards for one release and are removed in 0.2.0
(`docs/api.md` decision 10). Each forward did two things: opened the frame if
none was open and marked the node's update-before done for it, through
`Renderer::mark_update_before`, then rendered unconditionally, as the old
call did. Marking before the render — not after — mattered for a bloom's
blur, which samples its own `horizontal[0]` and would otherwise reach the
bloom again from inside itself; the early mark let the draw that samples the
pass later in the frame find it already done. `mark_update_before` and the
`NodeFrameState::mark` primitive it used existed only to support the
forward, and are removed with it.

`GaussianBlurNode`, `AfterImageNode`, `PixelationPassNode`,
`ToonOutlinePassNode` and `SsaaPassNode` are outside #162's list, and keep
their own explicit `render()` — it is a different node's method, not one of
the three this decision covers. `webgpu_postprocessing_afterimage` still
fires `AfterImageNode::render()` by hand for that reason; only its scene
pass moved to the renderer-owned path.

`webgpu_custom_fog_background` used to need the deprecated forward for a
real gap: its composite reads the pass's depth through `getViewZNode()`, and
that depth is multisampled. Three sets `renderTarget.samples =
renderer.samples` in `PassNode.setup()`, while the composite builds; the
port used to set it only in the pass's render, so a pass rendering from
`updateBefore()` found the composite's bind-group layout already made for a
single-sampled texture, and wgpu rejected the bind group. The fix, landed
with this removal: `NodeUpdate::sync_before_build`, a hook every registered
pass/RTT/bloom node gets before `Renderer::node_builder_state` builds a
material's program (the earliest point the builder can see a pass's
textures, and the only point that runs before a draw's bindings are
generated). `PassState::sync_before_build` sets `render_target.samples` from
it, matching what three's `setup()` does during graph analysis;
`nodes::frame::sync_before_build` walks the same `TEXTURE_UPDATES` registry
`texture_update` reads, so it costs nothing on a cache hit.

### 57.6 Gates

* `nodes::frame` unit tests run two frames of two renders with two draws
  each. They check the phase order, `FRAME` once per frame, `RENDER` once per
  render and `OBJECT` per draw. They also check that a phase returning
  `false` runs again, and that a nested render restores the render id.
* `tests/nodes_frame.rs` (GPU, not in CI's no-GPU list) drives the same
  pattern through a real `Renderer`. It uses one `CustomNode` shared by two
  meshes, a render into a target, then a render to the canvas, over two
  frames.
* The full ladder keeps every pixel count. The converted examples render
  their passes from the output quad's draw.

## 59. `SkyMesh`, `toVarIntent()` and `CubeCamera` (`webgpu_sky`)

`webgpu_sky` scales a `SkyMesh` to 450 000 and reflects it in a sphere
through a `CubeCamera` that re-renders the scene into a 256² half-float
`CubeRenderTarget` every frame, with the sphere hidden. `SkyMesh`
(`addons::objects`) is `examples/jsm/objects/SkyMesh.js` node for node. Its
`vertexNode` writes four varyings and pins the box to the far plane, and its
`colorNode` does the Preetham in-scattering, the sun disc and, under an
`If`, a cloud layer. The cloud layer is four octaves of gradient noise from
three inline `Fn()`s, which the port writes as Rust functions that build the
same nodes at each call site. `tests/nodes_sky_wgsl.rs` gates both stages
against three's dump.

### 59.1 `Node::VarIntent`

`pow()`, `mix()` and the other `nodeProxyIntent` functions wrap their result
in `toVarIntent()`. Three's intent var is transparent until an assignment
targets it. Then `VarNode.generate()` takes its `nodeVar.local` branch: a
function-scope `var nodeVarN : T = …;` written where the var is first built,
with no entry in `// vars`. `SkyMesh`'s `Lin` is a `pow()` that the page then
`mulAssign`s, so three's fragment has `var nodeVar0 : vec3<f32> = pow( … );`.

The port decides at construction, not at build. `tsl::to_var_intent()`
builds `Node::VarIntent`, which is always the assigned form. A caller uses
it only where the JS assigns to the result of one of those functions.
Everywhere else the plain node is already three's output. The var counts on
the same `nodeVarN` counter as a hoisted var, as three's `_var` counter
does.

### 59.2 `showSunDisc` is a `bool`

Upstream declares `this.showSunDisc = uniform( 1 )`. A `UniformNode` takes its
type from its value when the material is first built, and the page assigns
`true` before that happens. So three's dump stores it as `nodeUniformN : u32`,
reads it as `nodeVarN = bool( … )` (§31.4) and multiplies it in as
`f32( nodeVarN )`. The port's uniform types are fixed at construction, so
`SkyMesh::show_sun_disc` is a `bool` uniform from the start. That is the type
the one page that sets it gives it. Any non-zero value is `true`.

### 59.3 `CubeCamera` and `CubeRenderTarget`

`CubeRenderTarget::new( size, type )` is the cube texture plus one 2-D
face target with depth. `CubeCamera::new( near, far, renderTarget )` adds six
`PerspectiveCamera( -90, 1, near, far )` children in WebGPU's face
orientation (`coordinateSystem` is fixed, so the constructor sets the
orientation once). `update( renderer, scene )` renders each face into the face
target and copies it into its layer. That is the path
`fromEquirectangularTexture()` already used internally. It regenerates
mipmaps when the cube has them and restores the renderer's target.
`activeMipmapLevel` is not ported. As in three, nothing rendered into a
target is tone mapped, so the cube holds linear radiance. The sphere's
`MeshBasicNodeMaterial( { envMap } )` samples it directly (no PMREM), and the
sphere and the sky reach ACES Filmic together on the canvas pass.

### 59.4 Divergences

All of these are existing §8 classes, applied in the fixture test.

* **Varying names.** Upstream's four `varyingProperty()`s are unnamed, so three
  numbers them `nodeVarying5`–`8`. The port's `varyingProperty` takes a name,
  and `SkyMesh` passes upstream's JS identifiers (`vSunDirection`, `vSunE`,
  `vBetaR`, `vBetaM`). The fixture test maps one set to the other.
* **Usage-promoted temps.** Three emits `let nodeConstN` for every temp read
  twice: the sun direction in the vertex stage, and in the fragment the view
  direction, `cosTheta`, both phase terms, `g2`, the zenith angle, its
  inverse, `Fex`, `L0`, the sun disc colour, the horizon fade, the
  `floor`/`fract`/fade of each `noise()` call, and the region noise's
  argument. The port asks for each with `to_const`, with a comment.
* **`VERTEX_` sub-builds** and **render-struct member order**, as in every
  rung. The fixture test undoes the first on three's side and compares the
  uniform structs by membership.
## 60. `LightProbeNode` and `getShIrradianceAt()` (`webgpu_lightprobe`, `webgpu_lightprobe_cubecamera`)

A `LightProbe` is a light that only adds irradiance. three's
`LightProbeNode.setup()` is one line:

```js
builder.context.irradiance.addAssign( getShIrradianceAt( normalWorld, this.lightProbe ) );
```

where `this.lightProbe` is a `uniformArray()` of nine `vec3`s, laid out as
`vec4`s. Its `update()` copies `sh.coefficients[ i ] * intensity` into that
array every frame. Like an ambient or hemisphere light, it never reaches the
lighting model's `direct()`, so it has no shadow, direction or position.

### 60.1 Where it enters

Every lighting model reads its lights through `phong::setup_light`, which
ports `LightsNode.setupLightsNode()`'s per-light step. `LightKind::Probe`
takes the same early return as `Ambient` and `Hemisphere`: it pushes
`irradiance = irradiance + get_sh_irradiance_at( normal_world(),
light_probe_sh( index ) )` and gives the model no `( lightDirection,
lightColor )` pair. In the PBR flow this `irradiance` becomes
`PhysicalLightingModel.indirect()`'s diffuse term, `irradiance *
BRDF_Lambert( diffuseColor )`, the same place an ambient light goes. Phong,
Lambert and Toon do the same through their own `indirect()`.

`light_probe_sh( index )` is a 9-element `vec4` `uniformArray`. Its
`BufferSource::LightProbe( index )` is filled per draw from
`LightState.sh`, which the renderer fills from `LightObject::sh_intensity()`.
That multiplies by the intensity on the CPU, as `LightProbeNode.update()`
does. The `w` lane is padding.

`get_sh_irradiance_at` is a public TSL function, so `LightProbeHelper` can
call it too. It is Ramamoorthi and Hanrahan's quadratic form, and the
constants include the cosine lobe, so the sum is irradiance rather than
radiance. Each product is built in three's order and its `2.0 * k` constants
are folded the way JavaScript folds them, so the WGSL line matches three's
`webgpu_lightprobe` dump exactly, apart from the buffer's node id.
`tests/nodes_light_probe.rs` asserts that line and checks that it comes after
`irradiance = vec3( 0 )` and after `normalWorld`, never before.

### 60.2 A Phong-family fix that came with it

`setup_phong` used to emit `irradiance = vec3( 0 )` after the light loop
unless the scene had an ambient light. For an ambient light it hoists the
zero ahead of the loop, because `AmbientLightNode` reads `irradiance` before
anything else assigns it. A hemisphere light also adds from inside the loop,
so with a hemisphere light and no ambient light, a Phong, Lambert or Toon
material wiped the hemisphere's contribution. A probe would have been wiped
the same way. The zero now goes ahead of the loop when any
irradiance-only light (ambient, hemisphere, probe) is present.
`phong_hemisphere_without_ambient_keeps_its_irradiance` is the regression
test. No graded rung lit a Phong material that way, which is why the ladder
never saw it.

### 60.3 `LightProbeGenerator`

The addon lives in `src/addons/lights.rs`. Both entry points share one loop
(`Projection`). It weights each texel by its solid angle, projects the
texel onto the nine basis functions, and normalises the weights to sum to
4π. The entry points differ only in how they read a texel and where it sits
on the cube.

- `from_cube_texture()` reads the decoded 8-bit face bytes that
  `CubeTextureLoader` already holds. three draws each image onto a canvas and
  calls `getImageData()`. For the PNG and JPEG cubes this addon accepts, the
  bytes are the same. A cube that is not `UnsignedByteType`, or that has no
  pixels, returns an `Err`. `tools/light_probe_generator_reference.mjs` runs
  three's own generator under node, with a canvas stub that returns the same
  bytes. `tests/addons_light_probe_generator.rs` matches it to 1e-9 on the
  pisa cube and on a patterned cube, in both colour spaces.
- `from_cube_render_target()` reads a cube render target back one face at a
  time, as `readRenderTargetPixelsAsync( ..., faceIndex )` does, and uses
  three's WebGPU face table (`flip = 1`). A cube target's faces are stored
  as the cube camera drew them, which is not the orientation of a
  `CubeTexture`'s images, so its signs differ from `from_cube_texture()`'s.
  The pixel grader cannot see a wrong sign in either table: a wrong band-1
  sign tints the probe sphere by less than the colour threshold. So
  `tests/renderer_cube_camera.rs` (GPU) captures the pisa background with a
  `CubeCamera` and checks that `from_cube_render_target()` agrees with
  `from_cube_texture()` on the same cube, coefficient by coefficient, to 1%
  of the DC term. A sign or axis swapped in the face table fails it.

### 60.4 `CubeCamera`

`webgpu_lightprobe_cubecamera` captures the background with the `CubeCamera`
of §59.3 into a `CubeRenderTarget`, and
`LightProbeGenerator::from_cube_render_target` reads that target's cube back.

### Divergences specific to these rungs

- `LightProbe::copy()` copies the `Light` half (colour, intensity, `sh`) but
  not `Object3D.copy()`'s transform, since the port has no general form of
  that. Both pages copy from a probe the generator made at the origin, and
  then set the position themselves.
- `LightProbeHelper`'s `sh` and `intensity` uniforms are read from the probe
  every draw, as `onBeforeRender()` makes them. Its position and scale half
  is `update()`, which the page calls each frame, because a port object has
  no per-object render hook.
- Several probes are summed in light-list order, which is scene traversal
  order, as in three. Neither page has more than one probe.
## 61. Screen reads: the viewport texture nodes and the framebuffer copy (issue #169)

### 61.1 What three does

`ViewportTextureNode` is a texture read whose `updateBefore()` (update type
`RENDER`) calls `renderer.copyFramebufferToTexture( texture )`. The node
system runs `updateBefore()` from `renderObject()`, just before the first
draw of an object whose material reads the node. `WebGPUBackend
.copyFramebufferToTexture()` ends the open render pass, copies the colour
(or depth) attachment into the texture, and begins a new pass that loads
what is there. The reading object therefore sees everything drawn before it
in the opaque-then-transparent list, and nothing after.

* `viewportSharedTexture()` (`ViewportSharedTextureNode`) is one
  `FramebufferTexture` shared by every such node, `NearestFilter`.
* `viewportTexture()` has a `FramebufferTexture` of its own,
  `LinearMipmapLinearFilter`.
* `viewportDepthTexture()` (`ViewportDepthTextureNode`) is one shared
  `DepthTexture`, `_sharedDepthbuffer`.
* `viewportLinearDepth` is `viewportDepthTexture()` turned into an
  orthographic depth with `cameraNear` and `cameraFar`.
* `viewportSafeUV( uv )` (`ViewportUtils`) falls back to `screenUV` where
  the scene depth at `uv` is in front of the fragment, so a refraction
  offset does not pick up an object that sits in front of the refractor.
* `screenSize` and `screenCoordinate` are `ScreenNode`'s `SIZE` and
  `COORDINATE` scopes.

A material with `backdropNode` set goes into the transparent list. On a lit
material `LightsNode.setup()` replaces `totalDiffuse` with
`backdropAlpha ? mix( direct + indirect, backdrop, backdropAlpha ) :
backdrop`. On an unlit one `setupLighting()`'s `backdropNode` arm does the
same with the diffuse colour.

### 61.2 The port

`src/nodes/display/viewport_texture.rs` has the nodes and
`src/renderer/screen_reads.rs` has the copy. `screen_size` and
`screen_coordinate` are in `tsl.rs` next to `viewport_size`, and
`camera_near` and `camera_far` are render-group uniforms.

The port's `Renderer::draw` builds every draw of a pass before it records
any of them, so it cannot end a pass from inside a draw. Instead, a
viewport node's `update_before` makes a **request**: "copy the colour (or
depth) attachment into this texture before draw `n`", where `n` is the
index of the draw being built. `draw` then records the pass in segments.
It records the draws up to the first request and submits. It runs the
copies requested at that index, then records the next segment with
`LoadOp::Load` on colour and depth. It repeats until the draws run out.
The copy therefore lands where three's does, in three's opaque/transparent
order.

Transmission's `viewportOpaqueMipTexture()` copy, which the port already
had as a split of its own, is now one more request
(`FramebufferCopy::OpaqueFrame`) in the same sorted list. A transmissive
page with a backdrop sphere gets both copies at their own indices.

**A pass that reads nothing records one segment**, exactly as before. No
request means no split, no extra submit and no extra texture. The
steady-frame strip and every rung that does not read the screen are
unchanged.

The request allocates (or resizes) the destination texture, not the copy.
The reading draw's bind group is made right after the request returns, and
it has to name the texture the copy will fill.

### 61.3 The textures

* `viewport_shared_texture` binds a thread-local `FramebufferTexture`,
  `NearestFilter`, so it is unfilterable and the tap is a `textureLoad` at
  `uv * textureDimensions`. That matches three's WGSL.
* `viewport_texture` has a texture of its own with a sampler, read with
  `textureSample`. `generateMipmaps` stays false, so it has one level, as
  in three.
* `viewport_depth_texture` binds a thread-local `DepthTexture` as
  `texture_depth_2d`, read with `textureLoad`.

The guard is per node, as in three. Each `viewportSharedTexture()` call is
its own node, so `webgpu_backdrop`'s eight spheres copy the frame eight
times, and each sphere sees the spheres drawn before it.

### 61.4 `backdropNode`

`MeshBasicNodeMaterial` has `backdrop_node` and `backdrop_alpha_node`, and
the other node materials read them too. A backdrop material goes in the
transparent list (`in_transparent_list`). The blend is `backdrop_blend()` in
`node_material.rs`. On Physical, transmission's own backdrop still wins, as
`PhysicalLightingModel.start()` overwrites `context.backdrop`.

`MeshBasicNodeMaterial.lights` is true in three, so a backdrop on a Basic
material in a lit scene goes through `BasicLightingModel`. The port's Basic
path is lit when an `env_map` is set, or when a backdrop is set and the
scene has lights. That path now starts with three's
`indirectDiffuse = vec4( 0 ).xyz` store.

### 61.5 Divergences

* **One texture per node, not per render target.** Three keeps a texture
  per target the node is drawn into (`getTextureForReference`). The port
  resizes the node's one texture to whichever pass copies into it. A node
  read in two passes of different sizes in one frame reallocates twice a
  frame. A request keeps the `wgpu::Texture` it allocated, so the second
  resize cannot redirect the first copy.
* **A shared texture outlives its renderer.** The shared colour and depth
  textures are thread-locals, so a second renderer on the same thread sees
  the first one's GPU texture on the handle. Each renderer keeps the
  textures it made (`screen_reads::Destinations`, three's per-renderer
  `backend.get( texture )`), and it reuses the handle's texture only when it
  made it. The steady-frame strip, which renders every rung on one thread,
  is the gate.
* **No depth copy under MSAA.** WebGPU copies only between textures of
  equal sample count, and the destination is bound as a single-sampled
  `texture_depth_2d`. Under MSAA the depth copy is skipped, and the reading
  draw sees the depth texture's previous contents. No page on the ladder
  reads depth under MSAA.
* **Occlusion queries go only in the first segment** (§39,
  last bullet). No page on the ladder puts an occlusion test on a pass that
  splits.

### 61.6 Gates

* `tests/nodes_display_wgsl.rs`' `refraction_backdrop_matches_three`
  compares `webgpu_refraction`'s refractor fragment against three's `m06`.
* `hash_blur_loop_matches_three` (#148) now blurs
  `viewportSharedTexture()` at `screenUV`, as `webgpu_backdrop_area` does.
  The `textureLoad`-to-tap normalisation is gone, and the loop is compared
  exactly.
* `webgpu_backdrop` is graded green at 23 pixels, the same as three's own
  frame, and is pixel-identical to it.
* `webgpu_refraction` is ported but `#[ignore]`d: three itself scores 344
  against its own JPEG on this machine, over the limit. The port scores
  336, and 13 pixels differ by more than 2 from three's frame.
* The full ladder keeps every other pixel count. Every rung that reads
  nothing keeps its steady frame, because its pass is still one segment.
## 62. `VelocityNode` and the previous frame (`webgpu_postprocessing_motion_blur`, issue #163)

### 62.1 What three does

`velocity` is a `vec2`: this frame's NDC position minus last frame's.

- **Uniforms.** It owns four:
  - `previousModelWorldMatrix`, in the object group;
  - `currentProjectionMatrix`, `previousProjectionMatrix` and
    `previousCameraViewMatrix`, in the render group.
- **`update()`.** This is an `OBJECT` update. It copies the object's stored
  matrix into the uniform. Once per `frameId` per camera, it rotates the
  camera's current view and projection into the previous ones.
- **`updateAfter()`.** Also `OBJECT`. It stores `object.matrixWorld`.
- **Storage.** A module `WeakMap`. First sight seeds previous with current,
  so a first frame has no motion.
- **`setProjectionMatrix( m )`.** It substitutes the projection that
  `currentProjectionMatrix` records. TRAA uses it to keep its jitter out of
  the velocity.

The previous clip position goes through `positionPrevious`, a varying that
starts as `positionGeometry`. When `builder.needsPreviousData()` is true,
meaning the renderer's MRT has `velocity`, `SkinningNode` reassigns it,
before the current skinning. It skins with `previousBoneMatrices`, a second
storage buffer that `SkinningNode.update()` fills from last frame's
`skeleton.boneMatrices` before it updates the skeleton.

### 62.2 The port

The shader half, `nodes::velocity::velocity()`, builds three's `setup()`
graph. Its four matrices are new `UniformSource`s that the renderer fills.
They are not `ObjectUpdate` closures, because the values come from state the
renderer owns.

The bookkeeping half is `VelocityState`, a field of the renderer's
`NodeFrameState` (§57). This is #154's decision 1, option C. It keeps three
maps, each keyed by id:

- object → last `matrixWorld`;
- camera → `{ frameId, previous and current view and projection }`;
- skeleton → last bone matrices.

`Renderer::draw()` runs `update` before it writes the draw's bindings, and
`update_after` after it records the draw. Both run only when the program's
`reads_velocity` is set. The builder sets that flag when the program binds
any of the four uniforms. A frame with no velocity in it never touches the
store, and `steady_frame_builds_nothing` holds.

The camera history rolls when its `frameId` changes. A frame ends at a render
to the screen (§57.3). A test or tool that renders only into targets
therefore stays inside one frame, and its camera never rolls. The object
history has no such guard: as in three, it moves on every draw that reads
velocity.

**Skinning.** `SkinEntry` has a `previous` flag, part of the program key. The
main pass sets it when the renderer's MRT has `velocity`. With the flag set,
`skinning()` declares a `BufferSource::PreviousBoneMatrices` buffer and skins
`positionPrevious` with it. That code comes first, so the buffer takes the
lower binding, as in three's dump. `update_skeleton` calls
`VelocityState::rotate_bones` just before `skeleton.update()`, inside the
`FRAME` claim. It stores the bones the skeleton is about to overwrite.
`previous_bones` returns them, and seeds itself from the updated bones on
first sight.

**The override.** `Renderer::set_velocity_projection_matrix( Option<Matrix4> )`
is `velocity.setProjectionMatrix()`. It sits on the renderer because the
store does.

### 62.3 Not ported

- `positionPrevious` for instancing, batching and `Line2`.
- The bone-texture path.
- `useVelocity` on shadow casters. `docs/webgpu_postprocessing_motion_blur-progress.md`
  explains why no pixel depends on it.

## 63. `TRAANode` (`webgpu_postprocessing_traa`, issue #165)

### 63.1 What three does

`traa( beauty, depth, velocity, camera )` is a `TempNode` with
`updateBeforeType = FRAME`. It owns two half-float targets: the history,
which also carries a `DepthTexture`, and the resolve target. Its texture node
is `passTexture( this, resolve.texture )`.

- **Jitter.** `setup()` adds an `OnBeforeRenderPipeline` callback and an
  `OnAfterRenderPipeline` callback. They are guarded by
  `renderPipelineState.viewOffsetOwner`, so a pipeline with two TRAA nodes
  jitters only once. The before callback saves the unjittered projection into
  `velocity.setProjectionMatrix()`, then calls `camera.setViewOffset()` with
  the next of 32 Halton (2, 3) offsets, minus 0.5. The after callback clears
  both and advances the index.
- **`updateBefore()`.** It rolls `_previousCameraWorldMatrix` and
  `_previousCameraProjectionMatrixInverse` from last frame's values, then
  writes this frame's near/far, world, inverse world and inverse projection.
  On a size change it seeds the history by copying the beauty. It renders the
  resolve quad, copies the resolve into the history, and copies the scene's
  depth into the history's depth when the sizes match.
- **The resolve.** It finds the closest and farthest depth in the 3×3
  neighbourhood, and reads the velocity at the closest texel. It reprojects
  the history along that velocity. Disocclusion is a depth test of the
  reprojected history depth, rebuilt through the previous camera, and edges
  are exempt from it. It clips the history to the neighbourhood's mean ± γσ,
  then blends the result with a luminance-weighted (flicker-reducing) weight.
  That weight is 5% plus a sub-pixel term, rising with motion.

### 63.2 The port

`nodes::display::traa` builds the same graph, gated against three's dump. The
gate covers the resolve body and its three helper functions,
`subpixelCorrection`, `clipAABB` and `flickerReduction`
(`tests/nodes_display_wgsl.rs`). The graph needed four new pieces:

- **Struct values.** `Node::StructNew` is three's `struct( … )( values )`.
  `Node::StructGet` is `.get( name )`. `sampleCurrentDepth` returns its three
  results this way, as `StructType0`.
- **Texel loads.** `texture_load`, `texture_load_offset` and
  `depth_texture_load` are `textureLoad` at an integer coordinate. On a depth
  texture the result is a bare `f32`, with no `.x`.
- **`all( bvec )`.** The builder passes its argument unformatted, the way it
  already passes the arguments of `dpdx` and `inverseSqrt`, so a `bvec2` is
  not cut to its `.x`.
- **Helpers.** `view_z_to_perspective_depth` and `get_view_position`.

`TraaState` implements `NodeUpdate` and is registered as the updater of the
resolve texture, as `passTexture` makes it one in three. The jitter cannot be
installed from inside the node, because the port has no `setup()`-time handle
on the pipeline. So `TraaNode::attach( &mut RenderPipeline )` installs the two
hooks, behind `RenderPipeline::claim_view_offset()`, which is
`viewOffsetOwner`. `docs/api.md` §8 has the reason.

**Where the previous frame lives.** There are two histories:

- **The velocity attachment's.** This is the global `velocity`'s camera and
  object history in the renderer's `NodeFrameState` (§59). TRAA only holds
  the projection still, through `Renderer::set_velocity_projection_matrix`,
  for the length of the pipeline's render.
- **TRAA's own camera matrices.** These are `SettableValue` uniforms on
  `TraaState`. They roll at the top of `update_before()`, once per frame and
  before the new values are written, which is where three rolls them. The
  history colour and depth are GPU copies at the bottom of the same call,
  after the resolve has read them.

**Order within a frame.** In three, the scene pass is earlier in the frame's
update-before list than TRAA, because `setup()` builds the inputs first.
The port asks for the pass explicitly at the top of `update_before()`, through
`frame::texture_update( beauty )`. The frame guard turns the pass's own later
call into a no-op.

**Copies need usages.** WebGPU fixes a texture's usage at creation. Three's
backend gives every render target `COPY_DST`. Here, to keep every other
rung's textures exactly as they were, a render target opts in with
`set_copy_destination()` (the history only), and a depth texture with
`set_copyable()`, which adds `COPY_SRC | COPY_DST` (the pass's depth and the
history's). Both are `pub(crate)`. `Renderer::copy_render_texture` and
`copy_depth_texture` are whole-texture `copy_texture_to_texture` calls.
`Renderer::init_render_target` is three's `initRenderTarget`. It allocates
the targets after a resize so the restart copy has somewhere to land.

**The first frame is not quite unblended.** With the history seeded from the
beauty, the history and the current colour are equal everywhere. Variance
clipping still moves the history into the neighbourhood's mean ± σ. At a
one-pixel tip of a silhouette, that range does not reach the tip's own
colour, so the tip is blended on the first frame too. This is three's
arithmetic, and `tests/traa_frames.rs` allows for it.

### 63.3 Not ported

- An orthographic camera (`viewZToOrthographicDepth`).
- Logarithmic and reversed depth buffers.
- A beauty node that is an `RTTNode` rather than a pass attachment.
- A `velocity` other than the global one (`builder.context.velocity`).
- `depthThreshold`, `edgeDepthDiff` and `maxVelocityLength` as settable
  properties. They are constants at three's defaults.
  `useSubpixelCorrection` is `TraaNode::set_use_subpixel_correction`, which
  rebuilds the resolve material (`webgpu_postprocessing_ao` turns it off).

## 64. `GTAONode` and `builtinAOContext` (`webgpu_postprocessing_ao`)

### 64.1 What three does

`ao( depthNode, normalNode, camera )` is a `TempNode` with
`updateBeforeType = FRAME`. It owns one `RedFormat` target with no depth
buffer, and its texture node is `passTexture( this, target.texture )`.

- **The shader.** For every pixel it unprojects the scene depth to a view
  position, reads the view normal, and for each of a few slices through the
  hemisphere (three below 30 samples, five above) marches `ceil( samples /
  slices )` steps outwards along the screen on both sides, keeping the
  highest horizon the depth buffer puts in the way. A step whose depth
  difference exceeds `thickness` is ignored. The visible arc of each slice,
  integrated in closed form and weighted by the normal's projection into
  the slice, is summed, divided by the slice count, clamped and raised to
  `scale`. A 5×5 magic-square noise texture rotates the slices per pixel
  and offsets the first step. Depth 1 (no geometry) discards, so the
  target keeps its white clear.
- **Temporal filtering.** With `useTemporalFiltering`, the rotation cycles
  through six angles and the offset through four values per frame
  (`_temporalRotations`, `_spatialOffsets`), so a TRAA after it averages
  the pattern out.
- **Resolution scale.** Below 1 the target is the drawing buffer scaled and
  rounded, and the centre depth is the minimum of a `textureGather` instead
  of a point read, so the rounding does not band.
- **`updateBefore()`.** Writes the temporal uniforms from the frame id,
  rebuilds the material when `samples` has changed (the loops are
  unrolled with the count baked in), resizes the target, clears to white
  and renders the quad.
- **`builtinAOContext( aoNode )`.** A `context` node with a `getAO` hook.
  `NodeMaterial.setupAmbientOcclusion()` calls it with the material's own
  `aoNode` (`materialAO` with an `aoMap`, else null). The hook returns the
  input unchanged for a transparent material, otherwise the product, or
  `aoNode` alone. The result is assigned to `AmbientOcclusion`, which
  makes `setupMaterialLightings()` push an `AONode`: every lighting model
  multiplies its `ambientOcclusion` var by it before `indirect()`.

### 64.2 The port

`nodes::display::ao` builds the same graph, gated against three's dump of
this page's `GTAO` material: `gtao_matches_three` checks the body and the
bindings, `gtao_screen_position_from_clip_matches_three` the one `Fn()`
with a layout (`tests/nodes_display_wgsl.rs`, fixture
`webgpu_postprocessing_ao_m18_gtao.wgsl`). The graph needed:

- **A depth gather.** `tsl::depth_texture_gather` is `texture( depth
  ).gather().sample( uv )`: `textureGather` on a depth texture with a
  non-comparison sampler, as a `vec4`. A depth texture is otherwise bound
  without a sampler (three's `isUnfilterable()`), so the builder adds a
  `non-filtering` sampler binding next to it the first time it is gathered
  (`NodeBuilder::ensure_depth_sampler`), and `SamplerKey::of` gives a
  `TextureSource::Depth` a nearest, clamped, non-comparison sampler. This
  is the one sampler a depth texture ever gets.
- **Texture wrapping on loads.** The noise texture is `NearestFilter` /
  `RepeatWrapping`, so three reads it with `textureLoad` through its
  `tsl_coord_repeatS_repeatT_2d` wrap function. The builder now generates
  three's per-axis wrap polyfills (`tsl_repeatWrapping_float`,
  `tsl_mirrorWrapping_float`, `tsl_clampWrapping_float`) and the pair
  function from the texture's `wrapping()`, instead of always clamping.
- **Helpers.** `get_screen_position_from_clip` (a WGSL function, as in
  three), `unpack_rgb_to_normal`, and `Renderer::frame_id` for the temporal
  uniforms.
- **The magic square.** `generate_magic_square( 5 )` is three's siamese
  construction; a unit test holds it to three's numbers.

`GtaoState` implements `NodeUpdate` and is registered as the updater of the
AO texture, as `passTexture` makes it one in three. At the top of
`update_before()` it asks for the pre-pass through `frame::texture_update(
normal )`, as §63 does for the beauty, with `Renderer.context_ao` lifted
around that render: the pre-pass is rendered from inside the pass whose
context this node is, and would otherwise inherit it and bind the AO target
it feeds (three's binds the placeholder, or last frame's AO, and never reads
it). Only the normal texture's pass is lifted, so depth and normals are
expected to come from the same pass. The target is `rgba8unorm`, not
`RedFormat`, which the port does not have; the quad's float broadcasts into
it and the consumer reads `.x`.

**`builtinAOContext`.** The context travels as `SetupContext
.ambient_occlusion: Option<AoContext>`, so it is part of every program's
key. `PassNode::set_context_ao( node )` installs it for the pass's render,
nested the way three merges `getFlowContextData()`: a pass's hook wins over
an outer one, and an outer one survives a pass that sets none.
`setup_ambient_occlusion` applies the hook's body itself (a transparent
material ignores it; an `aoMap` multiplies) and returns whether it assigned,
which is what pushes the `AONode` multiply into the lighting chain. Basic,
Lambert, Phong, Toon, Standard and Physical read it, as their `aoMap` does;
an occluded material runs the lighting chain even with no light and no
environment, because the `AONode` is one of the `materialLightings`.

**What is checked.** `tests/gtao_frames.rs`, on the GPU: the sky keeps the
white clear, the open floor is unoccluded, the foot of a box on the floor
is dark, half resolution (the gather path) and a rebuilt sample count still
put the contact dark, nothing is NaN, and the AO context darkens a Standard
material's beauty at the contact and nowhere else.

### 64.3 Not ported

- `normalNode = null`, where three reconstructs the normal from depth
  (`getNormalFromDepth`). The page feeds the pre-pass's packed normals.
- A logarithmic depth buffer.
- `distanceExponent` and `distanceFallOff`, which three declares and never
  reads.
- `SSAONode`, the page's other `aoType`, and its `aoOnly` view.
- `scenePass.options.samples`. The pass takes the renderer's sample count,
  which is 0 here.

## 65. `SSRNode` and `SMAANode` (`webgpu_postprocessing_ssr`)

### 65.1 What three does

`ssr( colorNode, depthNode, normalNode, { metalnessNode, roughnessNode,
camera } )` builds an `SSRNode`, which extends `Node` (not `TempNode`) and
has `updateBeforeType = FRAME`. `camera` is an option, inferred from the
colour pass when omitted. With `stochastic` left `false`, `updateBefore()`
draws up to three quads:

1. **`SSRNode.SSR`** draws into a half-float target. For each metallic pixel
   it reflects the view ray about the normal, clips the ray to the near plane
   and to `maxDistance`, and projects both ends to screen space. It then
   marches from one end to the other in `totalStep` equal steps, where
   `totalStep = max( |xLen|, |yLen| ) · quality` (truncated, at least 1) and
   `xLen`, `yLen` are the ray's screen-space extent. Once the ray is behind
   the depth buffer, a sample closer to the ray than `thickness` (or the
   view-space width of 3 texels, if larger) is a candidate. `Continue()`
   skips a candidate whose normal faces the same way as the reflected ray
   (`dot( viewReflectDir, vN ) >= 0`), `Break()` ends the march on a
   candidate further than `maxDistance` from the surface's plane, and any
   other candidate is the hit. The output is the hit's colour, scaled by
   `intensity`, metalness, a squared distance attenuation and a Fresnel-like
   term. Its alpha is the world-space distance from the surface to the hit.
2. **`SSRNode.Copy`** copies that target into mip 0 of the blur target.
3. **`SSRNode.Blur`** box-blurs the SSR target into mips 1–4. The tap spacing
   is the mip index, and the blur size is `blurQuality`, a build-time
   constant.

Passes 2 and 3 run only when `roughnessNode` is set. The texture node then
samples the blur target at level `roughness² · 4`.

`smaa( textureNode )` is iryoku's SMAA 1x: colour edge detection, then the
blending weights from four 8-step searches and a 160×560 area texture, then
the neighbourhood blend. Each runs into its own half-float target at the
size of the drawing buffer.

### 65.2 The port

`nodes::display::{ssr, smaa}` build the same graphs. The six fragment
shaders, and the page's `RTT` composite that reads the blur chain, are gated
against three's dumps (`tests/nodes_display_wgsl.rs`, fixtures
`webgpu_postprocessing_ssr_m21` … `m32`). Each long `Fn` in three
(the march, `SMAASearchXLeft` … `SMAAArea`) is a `#[inline(never)]` Rust
helper returning a `block`, not one large closure.

The port needed these new pieces:

- **`Node::Continue`** and `tsl::continue_loop()`, three's `Continue()`.
  The builder emits `continue;` exactly where `Break` emits `break;`.
- **`tsl::get_screen_position( viewPosition, projectionMatrix )`.**
- **Rendering into one mip of a render target.**
  - `RenderTarget::set_mip_level_count( n )` allocates the chain. It is the
    port of `blurRenderTarget.texture.mipmaps.push( {}, … )`.
  - `Renderer::set_render_target_level( rt, level )` is
    `setRenderTarget( rt, 0, level )`. The pass draws into a one-level view
    of that mip, and the viewport and scissor are scaled down to it.
  - `active_mipmap_level()` reads the level back, so a node can save it and
    restore it.
  - Sampling the target with `texture_level` reads across the whole chain.
- **`box_blur_with( map, options, sample )`.** SSR's blur pass is
  `boxBlur( ssrTexture, { size, separation } )`, with taps at
  `textureSample` level 0. The new variant takes the sample function. When
  `size` is a constant, the loop bound is now an integer literal
  (`i <= 1`), as three emits it, not `i32( 1.0 )`. The `dof_basic` box-blur
  gate, whose size is a uniform, is unaffected.
- **`Scene::environment_intensity`**, three's `scene.environmentIntensity`.
  It scales the scene environment's PMREM radiance and irradiance through
  the existing `material_env_intensity` uniform. A material's own
  `envMap` is not scaled by it, as in three.

**Order within a frame.** SSR runs its input's updater at the top of
`update_before()`, as `TraaNode` does (§63). The frame claim turns the
input's own later run into a no-op.

SMAA runs it after `resetRendererState()`, just before the edges quad. That
is where three's lazily updated input pass first renders: when the quad that
samples it draws. The scene pass therefore clears to the reset's opaque
black, not the renderer's default clear alpha of 0. This matters for
`webgpu_postprocessing_smaa`: its wireframe lines cross an empty background.
With a zero-alpha clear, the blend leaves a line pixel's alpha at its blend
weight. `renderOutput`'s unpremultiply then lifts that pixel back to the
line's full colour, and the anti-aliasing is undone.

**State save and restore.** Both nodes render inside the renderer's
`reset_state()` scope (`src/renderer/renderer_state.rs`, #252), which is
three's `RendererUtils.resetRendererState()`: it saves the renderer's whole
per-render state, then clears the MRT and the render-object function, sets
an opaque black clear colour and turns `auto_clear` on. Dropping the scope
is `restoreRendererState()`. SMAA resizes its three targets to `drawing_buffer_size()` every
frame. That is a no-op once the size is current.

**SMAA's lookup textures.** `SMAANode.js` embeds them as base64 PNGs.
`src/nodes/display/smaa_area.png` and `smaa_search.png` are those payloads
base64-decoded, byte-identical PNG files. The port includes them with
`include_bytes!` and decodes them to pixels at runtime, on first use, with
the crate's PNG decoder.

- The area texture is linear-filtered, with no mips.
- The search texture is `NearestFilter`, so its taps are `textureLoad`, as
  in three's dump.

### 65.3 The stochastic path

**What three does.** `stochastic: true` is `SSRNode`'s second generation,
the form `webgpu_postprocessing_ssr_denoise` uses. The same `SSRNode.SSR`
quad changes in these places, each an `if ( this.stochastic … )` at build
time:

- *The ray.* `bindAnalyticNoise( resolution, 47 )( uv, _noiseIndex )`
  gives each pixel four numbers, and `_noiseIndex` advances by one every
  frame. `Xi.y` is pulled toward the lobe's top by `mirrorBias` (default
  0.5), and `ggxReflectionSample( N, V, roughness, metalness, albedo, Xi )`
  draws the reflected direction from the GGX lobe. The albedo is
  `diffuseNode.sample( uv ).rgb` when there is a diffuse node. A sample
  below the surface is drawn again with `fract( Xi · 8 )`. The sample's
  weight replaces the mirror path's metalness, attenuation and Fresnel
  terms, and nothing is discarded for being a non-metal.
- *The march.* It takes `quality · 64` steps (at least 1), spaced
  `( ( i + noise.z − 0.5 ) / steps )^stepExponent` along the ray rather than
  one texel apart. There is no normal test and no `maxDistance` break at a
  candidate. With `binaryRefine`, the bracketing step is then bisected eight
  times, after the loop rather than inside it.
- *The hit.* The alpha is the world distance times
  `getSpecularDominantFactor( NdotV, roughness )`. Near the screen's edge
  (`computeScreenBorderFactor`, a `Fn` with a layout) the colour fades
  toward the environment over `screenEdgeFade · glossiness`, or to black
  with `screenEdgeFadeBlack`.
- *A miss.* It returns the environment lobe times `environmentIntensity`
  (default π), with `ENV_RAY_LENGTH` in alpha. The lookup is
  `ImportanceSampledEnvironment`'s BRDF form, or its MIS form with
  `envImportanceSampling` (second noise seed 59). Without an environment
  the miss is black.
- *Multi-bounce.* `setHistory( history, velocity )` adds the previous
  frame's denoised reflection at the hit, reprojected by the velocity and
  damped by `1 − history.a`.

`getTextureNode()` is the raw SSR target, and no copy or blur quad runs.

**The port.** `SsrOptions` gains `stochastic`, `reflect_non_metals`,
`environment`, `env_importance_sampling`, `diffuse` and `binary_refine`
(builders `with_*`), so `ssr()` keeps its signature. `SsrNode` adds:

- the uniforms `mirror_bias`, `screen_edge_fade`, `environment_intensity`
  and `env_map_intensity()`;
- `set_env_map()`, `set_history( &Texture, &Texture )` and
  `clear_history()`;
- `render_target()` and `stochastic()`;
- getters and setters for `binary_refine`, `reflect_non_metals`,
  `step_exponent` and `screen_edge_fade_black`.

Those four setters and the two history and environment calls rebuild the
SSR material, as three's do. `set_history` takes the denoiser's target
texture where three also accepts the node. `updateBefore()`'s camera world
position and noise index are kept current as three keeps them. The march is
one set of `#[inline(never)]` helpers for both paths, branching where three
does.

`tools/dump-pages/ssr_stochastic.html` builds three quads:

| Quad | Options | Fixture | Gate |
|---|---|---|---|
| a | stochastic, diffuse, BRDF environment | `ssr_stochastic_m10_ssr_stochastic` | `ssr_stochastic_matches_three`, `ssr_screen_border_factor_matches_three` |
| b | the page's options (MIS, `binaryRefine`), `stepExponent` 3, a history | `ssr_stochastic_m14_ssr_stochastic_refine` | `ssr_stochastic_refine_matches_three` |
| c | mirror path, `reflectNonMetals` | `ssr_stochastic_m16_ssr_reflect_non_metals` | `ssr_reflect_non_metals_matches_three` |

The four gates from §65.2 pass unchanged. `tests/ssr_stochastic_frames.rs`
checks the render:

- a mirror floor shows a white box exactly where its mirror image lands;
- nothing else is lit;
- hits carry a positive ray length in alpha;
- two consecutive frames differ but have the same mean;
- nothing is NaN;
- `intensity = 0` leaves no colour.

The builder gained a **struct-typed var**. `ggxReflectionSample( … )
.toVar()` declares `var nodeVarN : StructType0;`, because a `to_var` of a
value that carries a struct is declared as that struct.

**Differences.** The fingerprint ignores these, and none is in SSR's own
graph:

- Helpers that existed before this port emit `nodeVarN = …` where three
  emits `let nodeConstN = …`. These are `get_view_position`, the analytic
  noise and the environment lookups' intermediates.
- Three's `let nodeVar14 = nodeVar14;` texture re-declarations are not
  emitted.
- `ImportanceSampledEnvironment`'s BRDF lookup fetches the texel before its
  `max( 0.0, dot( … ) )` terms, where three fetches it after them.

**Still not ported:**

- `resolutionScale ≠ 1`;
- an orthographic camera;
- a logarithmic depth buffer.

`docs/webgpu_postprocessing_ssr-progress.md` has the rung.

## 66. `DepthOfFieldNode` and `outputStruct()` (`webgpu_postprocessing_dof`, `webgpu_postprocessing_dof_basic`)

### 66.1 What three does

`dof( textureNode, viewZNode, focusDistance, focalLength, bokehScale )`
(each of the last three defaulting to `1`) is a plain `Node` (`extends
Node`, `super( 'vec4' )`) with `updateBeforeType = FRAME`. It owns six
render targets:

- `_CoCRT`: full size, two `RedFormat` half-float attachments, the near and
  far circle of confusion;
- `_CoCBlurredRT`: half size, red, the near field after a Gaussian;
- `_blur64RT`, `_blur16NearRT`, `_blur16FarRT`: half size, RGBA half float;
- `_compositeRT`: full size.

Its texture node is `texture( this._compositeRT.texture )`, a plain texture
node rather than a `passTexture()`.
`updateBefore()` clears to transparent black and draws nine quads:

1. the CoC, whose `outputNode` is `outputStruct( near, far )`;
2. `gaussianBlur( near, 1, 2 )`, horizontal then vertical;
3. that blur, copied into `_CoCBlurredRT`;
4. `blur64` (64 Vogel-disc taps scaled by the CoC) then `blur16` (a 16-tap
   max), for the near field;
5. step 4 again for the far field, with `_CoCTextureNode.value` swapped to
   the far attachment;
6. the composite: the input, then the far field, then the near field, each
   mixed in by its CoC.

The two kernels are 80 Vogel points (golden angle `2.39996323`). Every fifth
goes to the 16-point kernel. They ride `uniformArray( Vector2[] )`.

### 66.2 The port

`nodes::display::dof` builds the same nine draws, from seven distinct quad
shaders (blur64 and blur16 each serve both fields). All seven are gated against three's dump (`dof_*` in
`tests/nodes_display_wgsl.rs`). `DofState` implements `NodeUpdate` and is
registered as the updater of the composite texture, as TRAA's state is
(§63.2). It asks for the input's pass first.

Four pieces were new:

- **`outputStruct()`.** `Node::OutputStruct` is `OutputStructNode` standing
  as a material's `outputNode`. `materials::setup()` unpacks it into the
  flow's MRT members, each paired with its own type. An `MRTNode`'s
  members take their attachment's type (`MRTNode.setup()`'s
  `getOutputType( index )`, §82.1); a bare `outputStruct()`'s keep their
  own types. So the CoC pass's `OutputType`
  has two `f32` members, as three's dump shows. Anywhere else the node
  panics, because it has no value of its own.
- **Red targets.** `RenderTarget::set_red_format()` is
  `{ format: RedFormat }`: `R16Float` for a half-float target, `R8Unorm`
  otherwise. Call it before `set_count()`, because the extra attachments copy
  the first one's format. `NodeUtils.getTextureType()`'s one-channel case is
  now ported: a texture node over a red map is a `float` node, and its fetch
  is cut to `.x`. A program drawn into a red target writes an `f32`
  (`with_output_components( 1 )`), and its `Output` property is an `f32` too.
- **`uniformArray( Vector2[] )`.** `tsl::uniform_array_vec2` pads each
  element to a `vec4`, as three's backend does, and
  `UniformArray::element_xy` reads `.xy` back.
- **The CoC Gaussian.** three's taps of `_CoCTextureNode` go through that
  `texture()` node's shared uv matrix, and `directionNode = 1` folds to
  `vec2( 1.0, 1.0 )`. `GaussianBlurNode::with_uv_matrix` builds the
  horizontal pass that way; the vertical pass samples the port's own
  target, with no matrix, as before. The weighted sum is now built as a
  `vec4` var, whatever the map's channel count, because three's
  `sampleTexture( uv ).mul( c )` is splatted into `vec4` before the loop
  adds to it.

**One `blur64` material per field.** three swaps `_CoCTextureNode.value`
between the near and far draws, so one material serves both. In the port's
graphs a texture is an identity, so there are two `blur64` materials, one
per CoC attachment, with identical WGSL. `blur16` reads `_blur64RT` for both
fields, so it stays one material drawn twice.

**The materials are built in `DepthOfFieldNode::new`**, not in a `setup()`
under the builder's shared context. Each quad is its own build either way.

### 66.3 `webgpu_postprocessing_dof_basic`

That page does not use `DepthOfFieldNode`. It mixes the beauty and a
`boxBlur` by a view-space distance from a focus point. It needed three
things that are not nodes:

- `Scene::environment_rotation` (`scene.environmentRotation`). It reaches
  `materialEnvRotation` on every material that reads the scene's
  environment rather than an `envMap` of its own.
- glTF `alphaMode: MASK`, which becomes `alpha_test = alphaCutoff`.
- The F32 typing above.

### 66.4 Not ported

- An orthographic camera: the CoC uses perspective view-space depth.
- Changing `focusDistance`, `focalLength` or `bokehScale` from a GUI. They
  are ordinary uniforms, so a host can set them, but no page here does.

Section 77 is reserved for a port on a sibling branch. It is numbered as that branch lands.

## 67. TSL sweep 2: the accessors batch

Thirty-one `three/tsl` accessors, each gated against three's dump in
`tests/nodes_tsl_batch.rs`: the bitangents, `tangentWorld`, the parallax
pair, `cameraNormalMatrix`, the `model*` and `object*` scopes, the precision
variants of `modelViewMatrix`, `transformNormal`, `transformNormalToView`,
`reflectView`, `refractView`, `refractVector`, `clipSpace` and
`materialRefractionRatio`. Most are one-line graphs over existing nodes. This
section covers the parts that touch the builder or the uniforms.

### 67.1 Singletons are built outside any layer

An `accessor!` body now runs with `sub_build` cleared. So do the singleton
cells that cannot be `accessor!`s (`position_view_direction`, which
`overrideNodes` can replace, and the shared `v_tangentView` varying in the
tangent frame), and `normal_flat` is now an `accessor!`. `clip_space` holds
nothing that can take a prefix.

Three decides a layer prefix at build time, not when the node is made. A
`Fn` declared `.once( [ layers ] )` (`positionView` is `.once( [ 'POSITION',
'VERTEX' ] )`, the normal accessors `.once( [ 'NORMAL', 'VERTEX' ] )`) adds
its layers to the node data of every node on `builder.chaining`, the
ancestors being built at that moment. A module-level constant is therefore
prefixed in a build when its own graph reaches such a `Fn` inside an open
layer, and unprefixed when it does not, whichever build asked for it first.

The port fixes a var's name when the node is constructed, from the layer
open at that moment, and a singleton is constructed once per thread. Before
this change, a singleton first asked for inside `in_sub_build( "VERTEX", … )`
kept that prefix for the rest of the thread, in every later build. Building
singletons outside any layer gives the unprefixed name, which is what three
prints for every singleton the gates reach. A singleton whose graph reaches a
layered `Fn` and is itself asked for inside that layer would be prefixed in
three and is not here; none of the current gates has one. `tangentWorld` is
the first accessor whose varying is built inside the vertex layer and reads
a singleton there.

The keyed accessors (`tangent_world`, the bitangents, `parallax_direction`,
`reflect_view`, `refract_view`, `refract_vector`) are cached on
`normal_key()`, like `normal_view`, because they read the layer-dependent
normal and tangent.

### 67.2 The tangent frame in the vertex layer

`getTangentFrame` takes the attribute branch when `builder.subBuildFn ===
'VERTEX'` as well as when the geometry has a tangent. A varying's value is
built in the vertex layer, so `tangentWorld`'s varying always reads the
`tangent` attribute. `tangent_frame()` now checks the layer as well as
`has_tangent`.

On a geometry without a `tangent` attribute, three's `AttributeNode` warns
and generates a constant of the attribute's type in place of the vertex
input: `vec4<f32>( 0.0, 0.0, 0.0, 1.0 )`, a default `Vector4`. The port does
the same. `MaterialFlow::geometry_has_tangent` carries the geometry's answer
into the build (from `SetupContext::has_tangent_attribute`), and the builder
replaces the `tangent` attribute with `wgsl::default_constant` and prints the
warning. It declares no `@location` the geometry cannot feed, so the draw
does not fail on a missing vertex buffer. The decision has to wait for the
build because `tangent_geometry()` is one node shared by every material.

**Limitation.** Three builds *every* varying's value with `subBuildFn` set
to `'VERTEX'`, so any layered accessor reached inside any `toVarying()`
takes the vertex layer: its vars get the `VERTEX_` prefix and
`getTangentFrame` takes the attribute branch. The port opens the layer only
where a node asks for it at construction (`tangent_world`, through
`in_sub_build( "VERTEX", … )`). The builder cannot open it when it generates
a varying, because the nodes under the varying were made, and named, before
the build. A user varying over a layered accessor therefore builds that
accessor in the main layer. Its WGSL computes the same values, with
unprefixed names, unless the accessor is the tangent frame on a geometry
without tangents, where three's vertex-layer branch reads the attribute
fallback and the port's takes the derivative branch, which needs fragment
derivatives.

`getBitangent` is `.once( [ 'NORMAL' ] )` in three, so within one layer every
bitangent shares the first result, whatever normal and tangent it was given.
Three's `bitangentGeometry` and `bitangentWorld` in one shader therefore print
the same expression. The port builds each bitangent from its own inputs, and
each is gated in a probe of its own.

### 67.3 New uniform sources

- **`UniformSource::Object3D { scope, object }`** is `Object3DNode`: an
  unnamed uniform in the object group. `scope` is direction, position,
  scale, view position or radius. `object: None` is the drawn mesh (the
  `model*` accessors). `Some(live)` reads the target's `matrixWorld` (the
  `object*` functions, which take `&Node`). For `Direction` the live value is
  the direction itself, from `getWorldDirection()`: the read refreshes the
  target's world matrix first, and a camera's direction is negated, as
  `Camera.getWorldDirection()` does. `Radius` multiplies the bounding
  sphere of the *drawn* object's geometry by the target's largest scale,
  as `frame.object.geometry` does in three.
- **`CameraNormalMatrix`** writes the identity. `WebGPURenderer` never sets
  `camera.normalMatrix`, so three's uniform is the identity too.
- **`HighpModelViewMatrix`** and **`HighpModelNormalViewMatrix`** are
  `cameraViewMatrix × matrixWorld`, and its normal matrix, multiplied on the
  CPU per object.
- **`MaterialRefractionRatio`** reads
  `MeshBasicNodeMaterial::refraction_ratio`. It is 0.98 on the Basic,
  Lambert and Phong constructors, whose three.js materials have
  `refractionRatio`, and 0 on every other constructor. Three's uniform is one
  shared `uniform( 0 )` whose update skips `undefined`, so a material without
  the property reads 0 until a Basic, Lambert or Phong draw writes it, and
  the last value written after that. The port writes the field on every
  draw, so a Standard material always reads 0.

None of these has an ArrayCamera element, which matches
`camera_world_matrix`.

### 67.4 `clipSpace`

Three's `clipSpace` reads `builder.context.clipSpace`, which `NodeMaterial`
sets to the vertex position node (`vertexNode || mvp`). `NodeBuilder::build`
pushes the flow's position under the `"clipSpace"` context key. `clip_space()`
is a `CustomNode` that reads the key at build time, inside a `v_clipSpace`
varying.

Like three's `Fn`, it is fragment-only. Set up outside the fragment stage
it warns once (`` `clipSpace` is only available in fragment stage. ``) and
yields `vec4()`, where reading the varying would feed the vertex output into
itself. The test needs the stage during setup, and setup runs in the
analyze pass, so `NodeBuilder::build` now analyzes the vertex flows with the
stage set to vertex. Before, every flow was analyzed as fragment, and
nothing read the stage there.

### 67.5 Smaller differences

- `mediump_model_view_matrix()` builds a fresh product on every call, where
  three's is one shared node. The vertex stage always reaches it through
  `modelViewMatrix`. The port counts uses across both stages, so a shared node
  read once in a fragment would become a var there.
- `transform_normal_to_view()` checks the context for a
  `modelNormalViewMatrix` when it is called. Three checks when the node is
  built. Only `renderer.highPrecision` sets that key in three.
- Three's unnamed uniforms are numbered across both stages. The gates
  renumber them in order of first use (`renumber_uniforms`).

## 68. TSL sweep 3: the display, lighting and material batch

Twenty-nine `three/tsl` names, each gated against three's dump in
`tests/nodes_tsl_batch.rs` except `getTextureIndex`, which builds no shader
and is unit-tested on the CPU. The batch covers the depth conversions, the
blend modes, `vibrance`, `cdl`, `cineonToneMapping`, the screen and viewport
helpers, `directionToFaceDirection`, `depthPass`, `lightProjectionUV`,
`directPointLight`, `getParallaxCorrectNormal`, the `MaterialNode` scopes,
`materialPointSize` and `pointWidth`. Most are direct transcriptions. This
section covers where the port's shape differs from three's.

### 68.1 `shadow_matrix` is one node per light

`lightShadowMatrix( light )` caches its uniform in
`light.userData.shadowMatrix`, so every read of one light's matrix in a
shader is the same node and the same binding. `shadow_matrix( i )` used to
build a fresh uniform on each call. It now keeps one node per light index in
a thread-local cache, built outside any sub-build (§67.1), so
`lightProjectionUV` and a shadow read of the same light share it. The light
is named by its index in the render's light list, as everywhere else in the
port's light uniforms.

### 68.2 The matrix of a shadow that is not rendered

Three's `shadowMatrix` uniform has an `onRenderUpdate` that calls
`light.shadow.updateMatrices( light )` when the light's shadow is not
rendered (`castShadow` off, or `renderer.shadowMap.enabled` off). Normally
`ShadowNode` updates the matrix, but a projector-style read of a light that
casts nothing still needs a current one. The port's light gather
(`gather_light_state` in `src/renderer/mod.rs`) does the same every render,
for every light that has a shadow, whether or not a shader reads it. Spot
lights first refresh the shadow camera's projection, as
`SpotLightShadow.updateMatrices()` does. The two `src/renderer/mod.rs` unit
tests pin the uniform's bytes for a moving light, and pin that a rendered
shadow's matrix is left to `render_shadows()`.

Two details differ:

- Three's coordinate-system check has nothing to do. The port only has
  WebGPU's.
- `PointLightShadow` has no `updateMatrices()` of its own in r187, so three
  falls back to `LightShadow`'s, which reads `light.target` and would throw
  for a point light. The port's point light looks at the origin.

### 68.3 `directionToFaceDirection` takes the side

Three reads `builder.material.side` while the node builds. The port builds
graphs eagerly, when the user calls the function, and the build context
(`push_context`) is a construction-time stack, not the material's. A
`colorNode` is built before it is set on any material, so no material is in
scope. `direction_to_face_direction( vector, side )` therefore takes the side
as a parameter. Its front, back and double-sided arms are each gated.
The port's internal `negate_on_back_side()`, which runs inside a material's
setup or a `material_normal` scope, still reads the side from the context.

### 68.4 The `MaterialNode` scopes take the material

`materialNormal`, `materialClearcoatNormal`, `materialSpecularStrength`,
`materialLightMap` and `materialAO` resolve their maps against
`builder.material` in three. Each port function takes the
`MeshBasicNodeMaterial` it reads the maps from, so the node should be built
from the material it is set on. The other material classes are not covered.

`material_normal` and `material_clearcoat_normal` also read the material's
`side` and `flat_shading`. They push both into the build context while they
build, as three's build reads them from `builder.material`: the side for
`negateOnBackSide()` in the TBN frame and in `normalView`, and flat shading
for `normalViewGeometry` (`normalFlat`). Whether the geometry has a `tangent`
attribute is not known until a mesh draws the material, so it is not read.
Outside a material's setup the context says there is none, and a normal map
takes the derivative (screen-space) branch. A mesh with tangents gets
the attribute branch in three and the derivative branch here.

Both are built as three builds them in a `fragmentNode`, outside the
`NORMAL` sub-build that `setupNormal()` opens, so the frame's vars carry no
`NORMAL_` prefix (`normal_map_scaled_unlayered`, `bump_map_unlayered`).

### 68.5 `depthPass` takes no options

`depthPass( scene, camera, options )` forwards `options` to `PassNode`. The
port's `depth_pass( scene, camera )` has no options. No ported page passes
them. If a filter or a shared depth texture is needed, build a
`PassNode::new_with_options( options )`, set its scene, and read its
`linear_depth_node()` instead. `PassNode::a()` swizzles
`node()`, so on a depth pass it is the linear depth's `a`, as three's
`PassNode` in depth scope gives.

### 68.6 New uniform sources

- **`MaterialLightMapIntensity`** reads
  `MeshBasicNodeMaterial::light_map_intensity` (default 1), three's
  `material.lightMapIntensity`.
- **`MaterialPointSize`** reads `MeshBasicNodeMaterial::size` (default 1),
  three's `PointsMaterial.size`.

Both are object-group `f32` uniforms with no name, like the other
`MaterialNode` properties.

### 68.7 Maps only an accessor reads

`MeshBasicNodeMaterial` gains `light_map` and `specular_map`, because
`materialLightMap` and `materialSpecularStrength` read them. The port's
material flows do not apply either map: three's basic, Lambert and Phong
materials do. `check_supported()` does not fail on them, since a material
that sets them for an accessor is valid. The renderer warns once per
material that only the accessors read them.

`ToneMapping::Cineon` is new as well, so `cineonToneMapping` can be a
material's or a pass's tone mapping (`tone_mapping_node`). Three's
`CustomToneMapping` is still not ported.

### 68.8 Test rewrites

Each rewrite of three's output in `tests/nodes_tsl_batch.rs` carries a
comment naming the section it relies on:

- **Uniform numbering** (§67.5): three numbers unnamed uniforms across both
  stages; the gates renumber them in first-use order.
- **One uv-matrix uniform per texture** (§41): three gives each
  `texture( map )` its own `map.matrix` uniform, and the port shares one per
  map. The material-map gates rename three's extra uniforms to the first.
- **The `bitangentViewFrame` splat**: three writes the shared `scale` var
  bare in `bitangentViewFrame` and splats it in `tangentViewFrame`. The port
  splats both. `vec3 * f32` and `vec3 * vec3( f32 )` are the same value, and
  the normal-map gates add the splat to three's line. `parallax_matches`
  makes the same rewrite.
- **Let against var** (§8): `inline_let` and `codes_as_lets` read a
  conversion or `fn`-local value three writes as `let nodeConstN` against the
  port's `var nodeVarN`.
- **A swizzle read twice** (§8, "`toConst` on the shadow filter"): three
  gives the bump map's `Hll = bump.r` a `let`, and the port's builder does
  not promote a swizzle on its use count. `material_normal_bump_matches`
  inlines three's `let` at both reads. The material flow's `bumpMap` arm
  builds the same graph.
- **`ToneMapping::Cineon`**: the node's `main` passes `color.rgb` of a
  `vec4` where the standalone probe passes a `vec3`. The gate checks that the
  call is present and compares the emitted `fn` with three's.

## 69. `SSGINode` (`webgpu_postprocessing_ssgi`)

### 69.1 What three does

`ssgi( beauty, depth, normal, camera )` is a plain `Node` (not a
`TempNode`) with `updateBeforeType = FRAME`. It is screen space global illumination with a
visibility bitmask, after SSRT3. It owns one render target with two
attachments and no depth buffer: `textures[ 0 ]` is the AO (`RedFormat`,
`UnsignedByteType`) and `textures[ 1 ]` the GI (`RGBFormat`,
`UnsignedInt101111Type`, which is `rg11b10ufloat`). `getAONode()` and
`getGINode()` are `passTexture( this, … )` over them.

- **The quad.** The material's `outputNode` is `outputStruct( ao, gi )`, so
  the fragment stage returns a struct of an `f32` and a `vec3<f32>`. For each
  pixel with depth below 1 (the rest is discarded) it unprojects the depth to
  a view position. Then, for `sliceCount` directions around the view vector,
  it marches `stepCount` steps along the screen to either side. Each sample's
  front and back horizon angles set a run of bits in a 32-bit occlusion
  mask. The bits a sample sets for the first time are the share of the
  hemisphere it occludes. That share, the cosines at both ends, and the
  sample's beauty colour give the light it bounces back. The set bits over
  all slices are the AO.
- **Options.** `sliceCount`, `stepCount`, `radius`, `expFactor`,
  `thickness`, `useLinearThickness`, `backfaceLighting`, `aoIntensity`,
  `giIntensity` and `useScreenSpaceSampling` are uniforms.
  `useTemporalFiltering` is a plain property read in `updateBefore()`.
- **`updateBefore()`.** It sizes the target to the drawing buffer and
  writes `halfProjScale` from the camera's `fov`. With temporal filtering it
  picks the slice rotation and step offset from `frameId % 6` and
  `frameId % 4`; without it both are 1. It clears to white and renders the
  quad.
- **`setup()`.** It logs an error when the device lacks
  `rg11b10ufloat-renderable`, and carries on, so the GI attachment cannot be
  rendered and the effect fails. It returns the AO node as its own value and
  sets the material's `contextNode` to `context(
  builder.getSharedContext() )`.

### 69.2 The port

`nodes::display::ssgi` builds the same graph. `tests/nodes_display_wgsl.rs`
gates it against three's dump of the page: the SSGI fragment body and its two
helper functions, `spatialOffsets` and `GTAOFastAcos`. It also gates the
page's composite (`convertToTexture`) and its TRAA resolve over that
composite. The graph needed no new node: the quad's `output_node` is
`output_struct( ao, gi )` (§66), so the fragment stage's `OutputType` has an
`f32` and a `vec3<f32>` member rather than two widened `vec4`s.

Three's dump has some shapes that the fingerprint would catch if they were
written the natural way:

- `directionIsRight` is a `select` between two copies of the whole
  front/back horizon expression. Three's `If` duplicates it, the
  linear-thickness select inside it included.
- The backface branch keeps its `dot` in a `let`, while the else branch
  computes `clamp( dot( … ), 0, 1 )` in place.

The port builds each from the same nodes three does, so the call and literal
multisets match. `ssgi_shapes_match_three` checks what the fingerprint
cannot: the `OutputType` member types, where the two `.yx` swizzles sit, and
the swizzle, operator, integer-literal and if/else-select multisets. It is
not a text diff, which the port's `nodeVar` spills would swamp.

`SsgiState` implements `NodeUpdate` and is registered as the updater of both
textures, as `passTexture( this, … )` makes it one in three. As with TRAA
(§63), the port asks for the scene pass explicitly, through
`frame::texture_update( beauty )`, at the top of `update_before()`. The
frame guard turns the pass's own later call into a no-op.

**The options are `SettableValue`s.** Each of the ten uniforms is a public
field on `SsgiNode`. The two booleans are `u32` uniforms read through
`bool( … )`, as in three's dump. `set_use_temporal_filtering()` is the
property, and it defaults to on. Writing any of them rebuilds nothing.

**The camera's far plane is a uniform of the node's own.** Three reads it
through `reference( 'far', 'float', camera )`, which its dump binds as an
object-group uniform, so the port writes it each frame rather than using
`cameraFar`.

**The GI attachment's format.** The renderer now asks for
`RG11B10UFLOAT_RENDERABLE` when the adapter has it. If it does not, the port
logs three's error once and keeps the format, as three does, and the effect
fails as three's does. wgpu rejects the `rg11b10ufloat` render attachment as
a validation error, which its default handler raises as a panic. There is no
fallback format: the fragment stage writes a `vec3<f32>` to the attachment,
and wgpu rejects a four-channel target such as `rgba16float` for a
three-component output.

**The normal input.** The page passes `sample( uv => unpackRGBToNormal(
scenePassNormal.sample( uv ) ) )`. `ssgi()` takes the packed normal texture
and does that unpacking (`* 2 - 1`) itself.

**The clear.** The quad clears to white, as three's does. Like three's
backend, the renderer clears attachment 0 to the clear colour and every other
attachment to opaque black, so the AO is white and the GI black where the
quad discards.

### 69.3 Not ported

- An arbitrary `normalNode`. `ssgi()` takes a packed normal texture and
  unpacks it with `* 2 - 1` itself (the page's `unpackRGBToNormal`); three
  samples whatever node it is given and normalizes it.
- `normalNode = null`, which rebuilds the normal from depth through
  `getNormalFromDepth`.
- A logarithmic depth buffer (`logarithmicDepthToViewZ`).
- The AO texture's name, `SSGI.AO`. The render target always names
  attachment 0 `output` (`render_target.rs`).
- `setup()` returning the AO node as the node's value. `SsgiNode` is not a
  node; `ao_node()` and `gi_node()` are its outputs.
- `dispose()`. The target and quad are freed when the last `Rc` drops.
- `contextNode = context( builder.getSharedContext() )` on the quad's
  material.
- The page's GUI. Its settings (two slices, eight steps) are set in code.

r187's `SSGINode` has no `resolutionScale`: its target is always the
drawing buffer's size, and so is the port's.

## 70. TSL sweep 4: the utils batch

The utils names are thin, but four of them change how the builder reads a
node, so they get a note here. Every shader-emitting name is gated against
three's dump in `tests/nodes_tsl_batch.rs`.

### 70.1 Two new context keys

`ContextValue` gains two typed keys next to its node map. `push_context_value`
copies them onto the build context, so they hold for the subgraph under the
`context()` node, in analyse and generate alike.

- **`uniformFlow`.** A two-branch `select()` built under it is WGSL's
  `select( else, if, cond )`, not an `if`/`else` that writes a var. Both
  branches are evaluated. `ConditionalNode.generate()` declares its result
  var before it reads the context, so three emits a `var nodeVarN` that is
  never assigned. The port declares one too. That keeps every later var's
  number the same as three's. MaterialX's `mx_select` and `mx_negate_if` used
  to fake that declaration with a named `property()`. They now use
  `uniform_flow()`, and `tests/nodes_mx_library.rs` is unchanged byte for
  byte.
- **`nodeName`.** `UniformNode.generate()` reads
  `this.name || builder.context.nodeName`, then deletes the key. In the port
  `uniform_snippet` takes the key from the top of the context stack on every
  uniform it builds. A uniform with its own name still clears it. So in
  `set_name( a.add( b ), 'n' )` only `a` is named, as in three. An outer
  context keeps its own copy.
  - Three also consumes the key in `BufferAttributeNode.generate()`. There it
    names the attribute, and in the fragment stage its varying
    `<name>Varying`. The port's `Node::InstancedAttribute` does not read the
    key. So under `set_name` an instanced attribute keeps its
    `nodeAttributeN` name, and the name is left for the next uniform built
    in the same context. No gate covers that case, so it is recorded here
    rather than ported.
  - Three has two `setName`s. The free function is this context. The method
    on a `UniformNode` (also `ReferenceNode`) is the class's own `setName()`,
    which sets `this.name` in place and returns the node. On a uniform,
    `uniform( … ).setName( 'a' ).setName( 'b' )` is therefore named `b`.
    `NodeRef::set_name` (and `label`) does the same on a `Node::Uniform`.
    `UniformNode::name` is a `Cell`, so the rename reaches every reference to
    the node, as in three. On any other node the method is the context. That
    includes the port's buffer nodes, which three's `BufferNode` would rename
    in place: the port names those from their `BufferSource`.

### 70.2 `expression` and `debug`

`Node::Expression` is three's `ExpressionNode`.

- A typed expression is its snippet, verbatim, at every read.
- A `void` expression is a flow line. It gets a `;` unless it already ends in
  one, and an empty snippet adds nothing.

`Node::Debug` generates its node and passes the snippet through. It hands
three things to the callback: the stage, the current scope's flow so far, and
the snippet. Three hands over the builder instead. With no callback it prints
three's `// #--- TSL debug … ---#` block to stderr. The snippet is cached, so
a second read reports nothing. Three's `debug()` also calls `.toStack()`, so
inside a `Fn()` a bare `debug( x )` fires even when nothing reads it. The port
has no implicit stack: a `debug( x )` fires only if its result is read.

### 70.3 `bypass` and the event hooks

`bypass( output, call )` is a `Node::Block`: one statement, then the value. Like
three's `BypassNode`, a second read is the cached output, not a second run of
the call.

The `on_*_update` hooks are a crate-private `EventNode` `CustomNode`.

- It is `void` and its setup is an empty expression, so it emits no WGSL.
- Its three update types follow `EventNode.js`.
- Reaching it registers it in the program's update lists, like any updating
  custom node (§57).

Three's `createEvent()` calls `.toStack()`, which does nothing outside a
`Fn()`. The port has no implicit stack, so a hook is attached with
`.bypass( on_object_update( … ) )`.

The callback receives the `Renderer`, what every port update hook receives.
Three's receives the `NodeFrame`. The port's `NodeFrame` does not carry the
current object and material, so the rows are Partial.

### 70.4 `sample`

`SampleNode` keeps the callback. In a graph it is a non-cacheable
`CustomNode` whose setup is `callback( uv() )`. The callback also runs once
when the node is made, because the port types nodes eagerly. Three's
`sample( callback, uv )` stores `uv` and never reads it, so the port drops the
argument.

Three's `convertToTexture( node )` returns a `SampleNode` unchanged. The
port's `convert_to_texture` takes a `NodeRef` and returns an `RttNode`, so a
`SampleNode` passed to it is drawn into a render target at `uv()` and
sampled from there. That costs an extra pass and resolves the callback at the
target's size. A caller holding a `SampleNode` can call its `sample( uv )`
instead. The `sample` and `SampleNode` rows are Partial for this.

## 71. `SSSNode` and `builtinShadowContext` (`webgpu_postprocessing_sss`)

### 71.1 What three does

`sss( depthNode, camera, mainLight )` is a plain `Node` (it `extends Node`)
with `updateBeforeType = FRAME`. It owns one `RedFormat` / `UnsignedByteType`
render target, sized `round( resolutionScale × drawing-buffer size )`, and
its texture node is `passTexture( this, target.texture )`.

- **`updateBefore()`.** It does four things: it sets the target's size,
  sets `temporalOffset` to `_spatialOffsets[ frameId % 4 ]` (0, 0.5, 0.25,
  0.75) and stores `frame.frameId` in `this._frameId` under temporal
  filtering (both 0 without it), and draws the quad into the target,
  cleared to white. Nothing else is written there. The camera's view,
  projection and inverse projection are `uniform( camera.matrix… )`, which
  read the camera's own matrices; near and far are `reference()` nodes on
  the camera; and the light's and its target's positions come from
  `lightPosition( light )` and `lightTargetPosition( light )`, which are
  render-group uniforms with their own `onRenderUpdate`.
- **The quad.** For each pixel with depth below 1 it rebuilds the view
  position and marches from it towards the light. The ray runs from
  `fragCoord` to the screen position of `rayStart + lightDirection ×
  maxDistance`, one step per `1 / quality` pixels along the longer axis.
  Each step is offset by interleaved gradient noise, `temporalOffset` and
  `rand( uv + frameId )`. At each step it compares the ray's view depth
  with the depth buffer's. A surface in front of the ray by less than
  `thickness` sets the occlusion to `shadowIntensity` and ends the loop.
  The output is `1 − occlusion`.
- **The frame id is a literal.** The constructor makes `_frameId` a uniform,
  but `updateBefore()` replaces the property with a plain number before the
  quad's `Fn()` runs. So the shader holds `rand( uv + vec2( N ) )` for the
  frame the material was last built on (`vec2( 2.0 )` in the page's dump).
- **The quad is rebuilt.** `setup()` runs again in every builder that sets
  up a material reading the SSS texture: `PassTextureNode.setup()` puts the
  `SSSNode` in that builder's node properties. Each run assigns a fresh
  `fragmentNode = sss()` and sets `needsUpdate`, so the quad's cache key
  changes and the next `updateBefore()` rebuilds it with that frame's id.
  On the page that happens in the first frame (the statue's and the
  ground's scene materials), again when the glTF arrives, and again when
  the GUI's output switch makes a scene material set up again.
- **`builtinShadowContext( shadow, light )`.** This is a context whose
  `getShadow( lightNode )` returns `lightNode.shadowColorNode.mul( shadow )`
  for that light alone. `AnalyticLightNode.setupShadow()` calls it only
  where a shadow map applies: the light casts, the object receives and the
  renderer's shadow map is on. The page sets the context as
  `scenePass.contextNode`, so every receiver in the scene pass multiplies
  the directional light's colour by its shadow-map factor and then by the
  SSS sample.

### 71.2 The port

`nodes::display::sss` builds the same graph. Its fragment body is gated
against three's dump by `sss_matches_three` (`tests/nodes_display_wgsl.rs`,
fixture `webgpu_postprocessing_sss_m08_sss.wgsl`). `maxDistance`,
`thickness`, `shadowIntensity` and `quality` are public `SettableValue`s.
`set_resolution_scale` and `set_use_temporal_filtering` stand in for
three's two properties.

**The frame id.** `SssState` builds the quad material on its first
`update_before()`, with the frame id three would have baked then: the
frame's id under temporal filtering, else 0. It keeps that material, so it
bakes the first frame's id for good. Three rebuilds the quad whenever a
consumer material sets up again (§71.1) and so re-bakes a later frame's id;
the difference is the phase of the `rand()` noise only. Turning temporal
filtering on or off later changes the `temporalOffset` uniform in both,
which is the same. `SssNode::quad_material( frame_id )` (hidden from the
docs) is what the gate builds, with three's 2.

**Order within a frame.** `update_before()` asks for the pre-pass first,
through `frame::texture_update( depth )`, as TRAA does. While it does so it
lifts the renderer's shadow context, so the pre-pass never draws with the
context of the pass that triggered it.

**The shadow context.** `PassNode::set_context_shadow( shadow, &light )` is
`scenePass.contextNode = builtinShadowContext( shadow, light )`, and
`clear_context_shadow()` sets it back to `null`. The pass hands the context
to the renderer for the length of its render, the same shape as
`builtinAOContext`'s `set_context_ao` (§64); the two hooks are separate
fields and compose.
The renderer finds the light's index in the render list by node
identity. For every draw where that light's shadow map applies, it wraps the
map in `ShadowMap::Context { map, shadow }`. `setup_light` then multiplies
the light's colour by the map's factor and by `shadow`, which is three's
`( color × shadowFactor ) × shadow`. The context rides in `ShadowMap` rather
than in a new `SetupContext` field. It is part of `ShadowMap`'s hash, so it
is part of the program key, and a draw without a shadow map never sees it,
which is the same condition three's `setupShadow()` applies.
`sss_shadow_context_matches_three` gates the page's ground material (Phong,
hemisphere and directional light, PCF shadow map, linear fog, context)
against fixture `webgpu_postprocessing_sss_m12_ground.wgsl`.

**Divergences.**

- **No `RedFormat`.** The port has no one-channel render target, so the
  target is `rgba8unorm` and the quad's `OutputStruct` member is a `vec4`
  splat of three's `f32`. Consumers read `.x`, where three reads `.r`. The
  gate's fingerprint does not see the output type.
- **`getScreenPosition`** (`PostProcessingUtils.js`) is a private helper in
  `sss.rs` and not a public `tsl` function.

### 71.3 Not ported

- An `OrthographicCamera`. The node takes a `PerspectiveCamera`, so
  `getViewZ`'s orthographic branch never applies.
- A logarithmic depth buffer (`sampleDepth`'s `logarithmicDepthToViewZ` →
  `viewZToPerspectiveDepth`).
- `this._material.contextNode = context( builder.getSharedContext() )`. The
  quad builds with an empty context. On the page `setup()` runs in the scene
  materials' builders, where the SSS read sits inside `getShadow`, and
  `getSharedContext()` strips the material and the `getShadow`, `getAO`,
  `getGI`, `getUV` and `getOutput` hooks from that context. Nothing left in
  it is read by the quad's fragment graph, so the result is still
  effectively empty.
- `resetRendererState()`'s `setRenderObjectFunction( null )`, as in
  `rtt.rs` and `after_image.rs`: `Renderer::render_quad` never goes through
  the render-object function.

## 72. `OutlineNode` (`webgpu_postprocessing_outline`)

### 72.1 What three does

`outline( scene, camera, { selectedObjects, edgeThickness, edgeGlow,
downSampleRatio } )` is a `TempNode` with `updateBeforeType = FRAME`. Its
value is `passTexture( this, composite.texture )`: red where the outline of a
selected object is visible, green where it is hidden behind something else.
The page adds `( visibleEdge * visibleEdgeColor + hiddenEdge *
hiddenEdgeColor ) * edgeStrength`, times an `oscSine` pulse when
`pulsePeriod > 0`, to the scene pass.

`updateBefore()` builds a selection cache (every `Mesh` and `Sprite` under
the selected objects). If it is empty it skips everything, and on the frame
the selection *becomes* empty it clears the composite to transparent black
once. Otherwise, under `resetRendererAndSceneState()`, with a white clear:

1. It renders the scene into a target with a `FloatType` `DepthTexture`,
   through a render-object function that draws only the objects *not*
   selected, with a black depth-only material.
2. It renders the scene again into the mask, drawing only the selected
   objects with `prepareMask`: `vec3( 0, depthTest, 1 )`, where
   `depthTest` is `positionView.z <= viewZ` of the step-1 depth (turned back
   into view z, perspective or orthographic, chosen at `setup()`). It is 1
   where the fragment is behind something not selected, and 0 where it is
   in front. Outside the selection the white clear leaves 1 in every channel.
3. It copies the mask into `maskDownSample` at `1 / downSampleRatio` of the
   drawing buffer, `Math.round`ed.
4. Edge detection: four taps one texel apart, `d` the length of the two
   central differences of the mask's red channel, and the result is
   `vec4( edgeColor, 1 ) * d`. `edgeColor` is red (`_visibleEdgeColor`)
   when `1 - visibilityFactor > 0.001` and green (`_hiddenEdgeColor`)
   otherwise, where `visibilityFactor` is the smallest of the four taps'
   green. So `.r` (the visible edge) is set where any tap is visible and
   `.g` (the hidden edge) where all of them are hidden.
5. A separable Gaussian of radius `edgeThickness` (`MAX_RADIUS = 4` taps a
   side, the offsets scaled by `kernelRadius / MAX_RADIUS`), X then Y, at
   that resolution.
6. The same blur at radius 4 at half that resolution again.
7. The composite: `mask.r * ( edge1 + edge2 * edgeGlow )`, at full size.
   `mask.r` is 1 outside the selection and 0 on it, which is why the ring
   sits *outside* the silhouette.

### 72.2 The port

`nodes::display::outline` builds the same eleven materials in three's order
and draws them in three's order. `OutlineNode::materials()` (doc-hidden)
lists them for the WGSL gates. The page's own graded frame never builds the
quad materials, because nothing is selected until the pointer moves. So
`tools/dump-pages/outline_selected.html` is the page with
`selectedObjects.push( torus )` added, and `tests/nodes_display_wgsl.rs`
gates the depth and mask materials and the five quad shaders against that
dump, plus the page's output shader against the page's own dump.

**The render-object functions.** Three installs two closures with
`renderer.setRenderObjectFunction()`. The port has no per-object callback,
so it has a hook that does the same: `Renderer.outline_selection`, an
`OutlineSelection { selected, draw_selected, material, sprite_material }`
(`src/renderer/mod.rs`). While it is set, the opaque and transparent loops
skip every object whose membership in `selected` differs from
`draw_selected`, and draw the rest with the pass's material in place of
their own. It is `pub(crate)` and set only for the length of
`render_selection()`, the same scoping as `toon_outline` for
`ToonOutlinePassNode`.

**What `resetSceneState()` turns off.** Three nulls `scene.background` and
`scene.overrideMaterial` for the two renders. The hook ignores both: the
background is neither drawn nor used as a force-clear colour, and the
selection's material wins over an override. The renderer also skips the
shadow maps while the hook is set. In three they render from
`ShadowNode.updateBefore()`, which only a lit program reaches, and both
outline materials are unlit, so three draws none there either.

**`cameraNear` / `cameraFar`.** Three uses `reference( 'near', 'float',
camera )`, refreshed per object. The port has settable uniforms, written
from the camera at the top of `update_before()`. The values the shader sees
are the same.

**The blur materials.** Three has one material per resolution and rewrites
its colour texture and `_blurDirection` between the X and Y draws. Here
each draw has its own material, with its source texture bound and its
direction a constant `uniform`, as `bloom` already does for
`UnrealBloomPass`. The four programs come from the same two `Fn()` bodies,
and the two shapes are the ones gated.

**The empty composite.** The page's output samples the composite on every
frame, including the first, when nothing has drawn into it. Three's
`Textures.updateTexture()` gives a render target texture its GPU texture
when it is first bound, so it reads a zeroed 1×1 target. The port has no
lazy creation at bind time, so `update_before()` calls
`Renderer::init_render_target( composite )` first. That call is idempotent.

**Gates.**

- The e2e rung grades the page at 15 of 100000 pixels. It has an empty
  selection, so this frame tests that the node costs nothing and adds
  nothing.
- The WGSL gates (`tests/nodes_display_wgsl.rs`, eight of them) cover the
  depth and mask scene materials, the copy, edge-detection, X-blur and
  composite quads, and the page's output. Not gated: the sprite depth and
  mask materials (the page has no sprites, so three's dump has none) and the
  two Y-blur materials (three draws X and Y with one module; the port's Y
  materials differ from the gated X ones only in the texture and the baked
  direction).
- `tests/outline_frames.rs` draws a selection on the GPU. It checks that a
  selected box gets a red ring outside its silhouette and no green, that a
  blocker in front turns the ring green, that `edgeGlow = 1` adds outline
  without reaching inside the selection, that a plain render after the
  outline frame is unchanged (the selection hook is put back), that
  deselecting clears the composite and it stays clear, and that an
  orthographic camera also gets a ring.

**The example.** `tree.obj` is loaded synchronously by the new `ObjLoader`.
The page's `onPointerMove()` and `checkIntersection()` are `pointer_move(
app, x, y, width, height )`: the nearest hit becomes the one selected
object, and a miss keeps the selection, as in the page. The viewer routes
the pointer to `OrbitControls` only, as it does for
`webgpu_lines_fat_raycasting`, so selecting there needs a host that calls
`pointer_move`. `tests/outline_frames.rs` covers what selecting draws.

### 72.3 Not ported

- `dispose()`.
- Reassigning `downSampleRatio`, `edgeThicknessNode` or `edgeGlowNode` after
  construction. Three picks a new node up at the next `setup()`; the port
  builds its materials once.
- `getTextureNode()` as a separate object. `OutlineNode::node()` *is* the
  composite tap.
- Renaming the scene (`Outline [ Depth ]`, `Outline [ Mask ]`) and the quad
  for the two renders. In three these names only label the passes in the
  inspector.

## 73. `Lut3DNode` and the LUT loaders (`webgpu_postprocessing_3dlut`)

### 73.1 What three does

`lut3D( input, texture3D( lut ), size, intensity )` is
`mix( base, vec4( lut.sample( uvw ).rgb, base.a ), intensity )`, with
`uvw = 0.5 / size + base.rgb * ( 1 - 1 / size )`, so that the table's edge
texels are sampled at their centres. `size` is a `uniform`. The page puts it
over `renderOutput( pass( scene, camera ) )`, with `outputColorTransform =
false`, and loads nine tables through three loaders:

- five `.CUBE` files (`LUTCubeLoader`);
- one `.3dl` (`LUT3dlLoader`);
- three PNG strips (`LUTImageLoader`).

### 73.2 The port

`nodes::display::lut_3d` is the same graph, gated against the page's dump.
`Lut3DNode::size()` is the settable `size` uniform. The rung grades it at 0
of 100000 pixels. `tests/lut_3d_frames.rs` checks the arithmetic on the GPU
with two-texel identity and inversion tables: the inversion maps `c` to
`1 - c` exactly, intensity 0 returns the input, and swapping tables changes
the next frame.

The lookup is `texture_3d_sampled( &table )`: `texture3D( texture )` with no
level, which emits `textureSample` like three. The existing `texture_3d`
always takes a level, for a raymarch loop. In the same change, a plain
sample built outside the fragment stage now emits `textureSampleLevel( …,
0 )`, as three's `_generateTextureSample()` does. The page's smoke samples
its noise texture in `positionNode`, and WGSL has no implicit derivatives in
a vertex shader. Before this change the builder emitted a `textureSample`
there, which no graded page had hit. `tests/nodes_display_wgsl.rs` gates
the smoke's vertex `main()` against three's dump (`m03`), the one
vertex-stage gate there.

**The loaders** are in `three_rs::loaders`. Each is synchronous: `load(
path )` returns the table, and `parse()` takes the bytes or text. All three
are byte-checked against three's own loaders by `tests/loaders_lut.rs`.
`tests/lut/gen.mjs` runs `LUTCubeLoader` and `LUT3dlLoader` under node, and
`LUTImageLoader` in Chrome, and writes `tests/lut/oracle.json`.

- `LutCubeLoader` and `Lut3dlLoader` reproduce the loaders' regular
  expressions by hand (`lut_text.rs`), because the crate has no regex
  engine. That includes the `m` flag's line ends and JavaScript `Number()`.
  The quirks are kept: the `Uint8Array` store truncates and wraps rather
  than clamping, `.cube` domains are parsed but never applied, a size-3
  `.3dl` reads its grid line as a row, and an all-zero `.3dl` comes out NaN
  (stored as 0).
- `LutImageLoader` does the canvas copies on the decoded RGBA8 texels. That
  includes `flip = true` with `_horz2Vert`'s off-by-one, which loses slice 0.
  The canvas round-trip is exact for the vendor PNGs, which are opaque and
  carry no colour profile.

### 73.3 Not ported

- Swapping the table under a built node. The page writes
  `lutPass.lutNode.value = lut.texture3D` every frame. A texture is an
  identity in the port's graph, as `TransitionNode`'s textures are, so a
  page that changes the table builds a new `Lut3DNode`. The example does
  this. The graded frame never changes table, so `tests/lut_3d_frames.rs`
  checks the swap.
- `setType()` with anything but `UnsignedByteType` or `FloatType`. Three
  fills a `Float32Array` for any other type but sets `texture3D.type` to the
  type it was given, so the texture is mislabelled; the port returns an
  error.
- An image that does not hold exactly `size` slices of `size²` texels. Three
  builds a mismatched `Data3DTexture`; its upload writes each layer from its
  own offset, so a longer buffer still works (the texels past `size³` are
  never read) and only a shorter one fails, at the upload. The port keeps the
  first `size³` texels of a longer one and returns `Error::Lut` from `load()`
  for a shorter one.
- From `Loader`: `manager`, `path`, `crossOrigin`, and the callback form of
  `load()`.
- `LUT_1D_SIZE` tables, which three does not read either.

## 74. `GodraysNode`, `bilateralBlur()` and `depthAwareBlend()` (`webgpu_postprocessing_godrays`)

### 74.1 What three does

`godrays( depthNode, camera, light )` is a `Node` with
`updateBeforeType = FRAME`, as is `BilateralBlurNode`. It owns one render target at half the drawing
buffer, and its texture node is `passTexture( this, target.texture )`.

- **The march.** Per pixel, the quad rebuilds the world position from the
  scene depth. It clips the camera ray against the six planes of a box of
  half-size `shadow.camera.far` around the light, then marches between the
  two ends. At each step it compares against the light's cube shadow map,
  `light.shadow.map.depthTexture`. A lit step adds in-scattering, scaled by
  `density` and fading with distance from the light. The step count is
  `round( steps + ( steps / 8 + 2 ) · noise )`, jittered by interleaved
  gradient noise. The sum goes through `1 - exp( -illum )`, is clamped to
  `maxDensity`, and lands in red, green and blue. Alpha carries the scene
  depth.
- **`bilateralBlur( node, direction, sigma, sigmaColor )`** is two
  separable passes over one material whose texture node and
  `_passDirection` it swaps between them. Each tap is weighted twice: by an
  un-normalised Gaussian in distance, and by an `exp( -Δ² / 2σc² )` on the
  difference between its luminance and the centre's.
- **`depthAwareBlend( base, blend, depth, camera, { blendColor,
  edgeRadius, edgeStrength } )`** is a plain `Fn`. Eight Poisson-disk taps
  find the neighbours whose linear depth is within 5% of the pixel's own.
  The blurred rays are read at the pixel's uv pushed toward the neighbours'
  average offset. The red channel then mixes the base toward `blendColor`.

### 74.2 The port

`nodes::display::{godrays, bilateral_blur, depth_aware_blend}` build the same
graphs. The march, the blur and the blend are each gated against three's dump
of the page (`tests/nodes_display_wgsl.rs`, fixtures `m09`, `m11` and `m13`).
The two blur directions share fixture `m11`, because three compiles one
program for both.

- **The shadow map.** In three, `GodraysNode.setup()` reads
  `light.shadow.map.depthTexture`. `shadow.map` was assigned by
  `ShadowNode.setupShadow()` when the first material the light shines on was
  built. The port builds display nodes before any frame. So `LightShadow::point_depth_texture()`
  makes the light's `CubeDepthTexture` on first ask, and the renderer's point
  shadow draws into that same texture. `render_point_shadow` now keeps a
  cached cube target only while its depth texture is still the light's.
- **Order within a frame.** `GodraysNode` and `BilateralBlurNode` run their
  input's update-before first, through `frame::texture_update`, as `TraaNode`
  does (§63.2). The march then reads this frame's depth, and the blur's
  targets are sized from the march's this-frame size rather than 1×1.
- **Bilateral blur is two materials.** The port's texture nodes are
  immutable, so the swap is two materials with fixed `passDirection`
  uniforms. Both compile to the one program three builds.
- **Sizes.** `GodraysNode.setSize()` clamps each side to at least one texel.
  Three's has no clamp, though `BilateralBlurNode`'s does.
- **`sigma` is a `u32`.** Three's `sigma` is any number, and a fractional
  one gives a fractional loop bound (`sigma * 2 + 3`). The page uses the
  default, 4.
- **Builder.** Two `analyze` fixes were needed for the WGSL to match three's
  var promotions:
  - `Node::Neg` is shared like any other math node once it is read twice.
    Three's `negate()` is a `MathNode`. The ray-plane `t` in the march is read
    three times, and inlining it tripled the `dot`s.
  - A `Block` reached a second time re-counts its result. A block is an
    inline `Fn()` call. In three's analyze stage `StackNode.build()` runs at
    every reach and re-builds every statement and then the `outputNode`. The
    port re-counts only the result; for void statements and vars a second
    count changes no WGSL. Under `renderOutput()`, `depthAwareBlend()`'s
    final `mix` is read twice and becomes a var in three.
- **TSL additions.** `const_array_of( Type, values )` is a literal array of
  vectors, used for the Poisson disk. The builder's `ConstArray` arm now writes
  a vector element as a typed constant. `UniformArray::element_xyz` is a
  `vec3` array element at a node index.

Faithful quirks, kept because the WGSL is three's:

- `worldPosition` is a `vec4`, so the plane test is
  `dot( p, vec4( n, 1 ) ) + h`, one unit off.
- `raymarchSteps` is a `uint` uniform that the WGSL declares `f32`.
- In `depthAwareBlend`, `pushDir.divAssign( count ).normalize()` discards the
  `normalize()`.
- `edgeRadius`, an `int` on the page, is read as an `f32`.

### 74.3 Not ported

- `GodraysNode`'s `DirectionalLight` branch. The constructor panics on
  anything but a point light.
- A logarithmic depth buffer.
- `dispose()` on all three.
- The shared `builder.getSharedContext()` the godrays and blur materials are
  given.
- The per-frame texture-type copy in `BilateralBlurNode.updateBefore()`. It is
  done once, at construction.
- An orthographic camera and a `baseNode` with its own `uvNode` in
  `depthAwareBlend`.
- The page's GUI. Every value it drives is a public uniform on the example's
  `App`.

### 74.4 Gates

- The e2e rung `webgpu_postprocessing_godrays` scores 3 pixels. It asserts
  that the march and blur targets are 400×250 on the 800×500 page.
- WGSL: `godrays_matches_three`, `bilateral_blur_{horizontal,vertical}_matches_three`
  and `depth_aware_blend_matches_three`.

## 75. `LensflareNode` (`webgpu_postprocessing_lensflare`)

### 75.1 What three does

`lensflare( node, { ghostTint, threshold, ghostSamples, ghostSpacing,
ghostAttenuationFactor, downSampleRatio } )` is a `Node` with
`updateBeforeType = FRAME`. Its target is a quarter of the drawing buffer by
default. Its quad samples the input `ghostSamples` times, along the vector
from the flipped uv to the screen centre. It keeps what is above `threshold`,
tints it, and fades it toward the edge.

The page draws the scene into two MRT attachments: the lit colour and the
emissive term. It blooms the emissive term, flares the bloom, and blurs the
flare with `gaussianBlur( flarePass, 8 )`. Then it sums the colour, the bloom
and the blur, and tone-maps the result with ACES. `lensflare` and
`gaussianBlur` both `convertToTexture()` their non-texture input.

### 75.2 The port

`nodes::display::lensflare` registers its own update-before with the renderer,
so the pipeline runs it. Like `gaussian_blur`, it takes a texture, and the
page writes the two `rtt()`s that `convertToTexture()` would make.

Every distinct quad the page builds is gated against three's dump:

| quad | fixture |
|---|---|
| the bloom's `rtt` | `m24` |
| the flare | `m25` |
| the horizontal and vertical Gaussian blur | `m26`, `m27` |
| the composite under `renderOutput()` | `m29` |

The bloom's own passes were already gated by
`webgpu_postprocessing_bloom_emissive`.

- **`gaussianBlur( node, 8 )`.** Three's `vec2( this.directionNode )` of the
  plain number `8` is the constant `vec2( 8, 8 )`. The page passes that
  constant. The port's `vec2( float( 8 ) )` would be a splat, which three's
  WGSL does not contain.
- **The first frame.** `GaussianBlurNode::render()` is called by hand,
  before the pipeline. It now begins with `Renderer::update_texture_source(
  map )`, which opens the frame and runs the update-before of whatever node
  renders the input. Its targets are then sized from this frame's flare, not
  from a 1×1 target. Three's frame has already rendered the input by then.
- **The scene's intensities.** `Scene::background_intensity` and
  `Scene::environment_intensity` are new. They are `scene.backgroundIntensity`
  and `scene.environmentIntensity`, and the page sets them to 2 and 15. Both
  feed uniforms that already existed:
  - `backgroundIntensity` is a render-group uniform.
  - `materialEnvIntensity` takes the scene's value on a draw whose
    environment is the scene's, as in `EnvironmentNode.setup()`. A material
    with its own `pmrem_env` keeps 1.

Faithful quirks:

- `vec4().toVar()` starts at `vec4( 0, 0, 0, 1 )`, and each ghost is a `vec3`
  widened with a `1.0` alpha, so the flare's alpha is `1 + ghostSamples`.
- A constant `ghostSamples` is an `int` literal in the loop header.

### 75.3 Not ported

- `dispose()`.
- The shared `builder.getSharedContext()` the material is given.
- The page's GUI. Its values are public on the example's `App`.

### 75.4 Gates

- The e2e rung `webgpu_postprocessing_lensflare` scores 0 pixels. It asserts
  that the flare target is 200×125 and the blur 800×500.
- WGSL: `rtt_matches_three`, `lensflare_matches_three`,
  `lensflare_gaussian_blur_{horizontal,vertical}_matches_three` and
  `lensflare_composite_matches_three`.
## 76. `WaterMesh` (`webgpu_ocean`)

`WaterMesh` (`addons::objects`) is `examples/jsm/objects/WaterMesh.js` node
for node. A `MeshBasicNodeMaterial` (upstream's bare `NodeMaterial`, unlit and
with no `colorNode` of its own) is made `transparent`, with `opacityNode` the
`alpha` uniform. `receivedShadowPositionNode` is `positionWorld` plus the
distortion. Its `colorNode` mixes, by a Schlick Fresnel term, the sun's
diffuse light plus the water colour's scatter with a planar reflection
(`reflector()`) plus the sun's specular highlight. The reflection is read at
`screenUV.flipX()`, offset by the distortion. The surface normal comes from
the inline `getNoise()`, which is four taps of one normal map at different
scales, each scrolling with `time` at its own rate. The port writes it as a
Rust function that builds the same nodes. The six uniforms are public
`SettableValue`s on the struct, which also holds the mesh's scene node.
`tests/nodes_water_wgsl.rs` gates both stages against three's dump of the
page (`m09`, `m10`, committed verbatim as `tests/fixtures/webgpu_ocean/`).

### 76.1 When the mirror's target joins the mesh

Upstream builds the whole `colorNode` inside a `Fn( () => { … } )()`. That
body runs when the material is first built, during the first render. The
first render runs after `scene.updateMatrixWorld()`, and it creates the
`reflector()`, sets its `resolutionScale` and calls
`this.add( mirrorSampler.target )`. On the first frame, then, the target has
never had its world matrix updated. `ReflectorBaseNode.updateBefore()` reads
an identity `matrixWorld` and mirrors the scene in the plane `z = 0`, facing
+Z, which is a vertical wall through the origin, not the water. In three's
graded frame of `webgpu_ocean` (its first) the water is accordingly dark,
with no sun glint and no reflected cube. A probe of three's page that
renders a second frame after `nodeFrame.update()` shows the bright,
reflecting water every later frame has.

The port has no build-time hook on a material's graph. `WaterMesh::new`
therefore creates the reflector and sets its resolution scale at
construction. Setting `water.resolutionScale` after construction is ignored
here, while three would honour it up to the first render. The add keeps its
timing: `ReflectorNode::add_target_on_setup( object )` records the parent
weakly. `Renderer::update_reflectors` (§55.2) adds the target to it just
before the reflector's first `updateBefore()`, after this frame's world
matrices were computed. The first frame mirrors about `z = 0` exactly as
three's does, and the next frame's `updateMatrixWorld()` places the target
on the water. Adding the target at construction instead gave the correct
mirror on frame 1 and graded 19.9 % different.

### 76.2 WGSL

Both stages match three's statement for statement through the opacity
multiply. Every difference is an existing class, and the fixture test
applies it:

* **`screenUV.flipX()`** is parenthesised, `( 1.0 - nodeVarN.x )` (§55.3).
* **Usage-promoted temps.** Three emits `let nodeConstN` for each temp read
  twice: `getNoise`'s argument, the surface normal, `worldToEye` and
  `eyeDirection`. The port asks for each with `to_const`. The material
  tail's output clamp is three's `let` and the port's `var` (§8). The test
  checks only that it is present.
* **`getNoise`'s four `toVar()`s** are `to_var`s declared in a `block`
  before any tap reads them, in upstream's order.
* **`noise.xzy.mul( 1.5, 1.0, 1.5 )`** is `OperatorNode`'s variadic `mul`,
  three scalar multiplications, not a multiplication by a `vec3`. Three
  emits it that way, and so does the port.
* **The `VERTEX_` sub-build** and the **render-struct member order**, as in
  every rung.

### 76.3 The page

`webgpu_ocean` calls `updateSun()` from `renderer.init().then(…)`. The port
runs it at the end of `init()`. `updateSun()` moves the sky into a scene of
its own for `PMREMGenerator.fromScene()` and back, so the sky ends up after
the cube among the scene's children. The e2e rung asserts that order. The
page sets `water.rotation.x` and the cube's `rotation`. The port's `rotation`
has no `onChange` into the quaternion, so the page goes through
`set_rotation`.

### 76.4 Not ported

- `Water2Mesh` and `webgpu_water` were not part of this section. They are
  ported in §83.
- `water.resolutionScale` as a field read at first build (§76.1).
- `waterNormals: null`. A `texture( null )` tap has nothing to sample, so
  `WaterMeshOptions::new` requires the map.
- Rebuilds. Three re-runs the `colorNode` `Fn()` on every material rebuild,
  making a new `reflector()` and adding another target to the water (the old
  one stays a child; the rebuild frame mirrors `z = 0` again). The port keeps
  one reflector for life.
- A swappable `waterNormals`. Three's is a `TextureNode` whose `.value` can be
  replaced; the port stores a `Texture`, so the image can change but not the
  texture.
- The `isWaterMesh` flag (`SkyMesh`'s is not ported either).
- The page's `Inspector` panel.

## 78. TSL sweep 5: the lighting and material batch

Eight names from the lighting and material family. Seven of them are
Present: `materialAnisotropy`, `D_GGX_Anisotropic`,
`V_GGX_SmithCorrelated_Anisotropic`, `Schlick_to_F0`, `LTC_Uv`,
`LTC_Evaluate` and `LTC_Evaluate_Volume`. `lights` is Partial. They live in
`src/nodes/tsl/lighting.rs`. Every shader-emitting one is gated against
three's dump in `tests/nodes_tsl_batch.rs`.

The rest of the family's Absent names each wait on a feature the port does
not have, so each stays Absent, and its parity row names what is missing. A
standalone port of any of them would be dead:

- `iridescence`, `iridescenceIOR`, `iridescenceThickness`, `dashSize`,
  `gapSize`, `dispersion` and `retroreflectivity` are `PropertyNode`s, named
  fragment vars that three's physical or line material assigns. In the port
  each would be a var nothing assigns.
- The `material*` names read a material field that nothing renders.

The features they wait on:

- **`shadow`.** Three's `ShadowNode` renders its own shadow map in
  `updateBefore`. The port's shadow maps belong to the renderer, one per light
  (`ShadowMap`, `src/materials/phong.rs`). A node that owns a map needs that
  ownership moved first.
- **The iridescence names** (`iridescence`, `iridescenceIOR`,
  `iridescenceThickness` and their `material*` forms). They need the
  material's iridescence fields, `evalIridescence` and `Schlick_to_F0` in
  `PhysicalLightingModel.start()`, and `BRDF_GGX`'s `USE_IRIDESCENCE` mix
  (issue 229).
- **The dash names** (`dashSize`, `gapSize`, `materialLineScale`,
  `materialLineDashSize`, `materialLineGapSize`, `materialLineDashOffset`).
  They need `LineDashedNodeMaterial` and its `lineDistance` attribute, or
  `Line2`'s `useDash` branch and its `instanceDistanceStart` /
  `instanceDistanceEnd` attributes.
- **`dispersion` and `materialDispersion`.** They need a dispersion field and
  the dispersion loop in `getIBLVolumeRefraction`.
- **`retroreflectivity` and `materialRetroreflectivity`.** They need the field
  and the retroreflective lobe in `PhysicalLightingModel.direct()`.

### 78.1 The BRDF and LTC functions are standalone

The anisotropic GGX terms, `Schlick_to_F0` and the three LTC functions are
layout functions emitted under three's names, so a graph can call them.
Nothing in the port's own lighting calls them yet:

- `BRDF_GGX`'s anisotropic branch is still not wired. §26.5 explains why:
  no rung lights an anisotropic material, so the lobe would go into the
  lighting model ungraded. The functions' WGSL now matches three's, but the
  light the lobe would produce is still unchecked.
- `Schlick_to_F0`'s only callers in three's nodes are in the iridescence
  block of `PhysicalLightingModel.start()`, which turns `evalIridescence`'s
  Fresnel into the iridescence F0s.
- The LTC functions are what `RectAreaLightNode` calls, and the port has no
  `RectAreaLight`.

Because of this, the rows are Present, and each row's note says the function
is standalone.

The LTC port keeps three's statement order:

- `LTC_EdgeVectorFormFactor` builds `a / b` separately in each branch of its
  `select`. Three writes the expression out twice, but one shared node would
  be hoisted into a var of its own.
- The vars come first in a `block`, so they are assigned before the `select`
  reads them.
- `LTC_Evaluate` and `LTC_Evaluate_Volume` share one body builder. It differs
  only in how each corner is projected, the `mat` var `LTC_Evaluate` declares
  inside its `If`, and the `abs()` `LTC_Evaluate_Volume` takes before clipping.

### 78.2 `material_anisotropy` takes the material

Three's `materialAnisotropy` reads `builder.material.anisotropyMap` when it
builds. Like the other material accessors (§68), the port's
`material_anisotropy( material )` reads the map when it is called:

- With a map, the result is the map's direction rotated by
  `materialAnisotropyVector` and scaled by the map's blue channel.
- Without a map, the result is the uniform itself.

The physical material's anisotropy setup used to build that expression
inline. It now calls this function. The `dump_wgsl` output was identical
before and after the change, and `webgpu_loader_gltf_anisotropy` renders
through it. Both cases are gated.

### 78.3 `lights` returns indices

Three's `lights( [ light1, light2 ] )` builds a `LightsNode` over the light
objects, and `material.lightsNode` holds it. The scene owns the port's
lights, which are not `Rc`s, so `lights( [ 0, 2 ] )` collects indices into
the renderer's light list. It returns the `Vec<usize>` that
`MeshBasicNodeMaterial::lights_node` already held. The result is not a node,
so a graph cannot use it, and the row is Partial. `webgpu_lights_selective`
now builds its two light sets with it.

### 78.4 Gating functions that declare vars

The earlier gates compare `main` up to `canonical`, or a function up to
`codes_as_lets`. `codes_as_lets` rewrites the port's hoisted vars as three's
`let`s, so it only fits a function whose vars are all `let`s in three. The LTC
functions also declare real vars in three (their `toVar()`s, hoisted as
`var nodeVarN : T;` just as the port hoists its own), numbered separately from
the `let`s. So the batch adds `canonical_codes`. It applies `canonical`'s
renaming to every function, after two other changes on both sides:

- Each `let nodeConstN` loses its `let`.
- Each hoisted `var nodeVarN : T;` declaration, one with no initialiser, is
  dropped. The assignments that follow it are kept and compared.

This is the §8 let-vs-var divergence, applied per function. The locals are
renamed `localK` instead of `vK`, because `LTC_EdgeVectorFormFactor`'s
parameters are called `v1` and `v2`. The two renamings now share
`rename_locals`.

The `ltc` probe evaluates the quad `( ±1, ±1, 2 )` with
`mInv = mat3( modelWorldMatrix )`. The matrix only needs to be some mat3 that
three cannot fold into a constant.

## 79. `RetroPassNode`, `CRT.js`, `Shape.js` and `bayerDither` (`webgpu_postprocessing_retro`)

### 79.1 What three does

`retroPass( scene, camera, { affineDistortion, filterTextures } )` is a
`PassNode.COLOR` subclass. The constructor calls `setResolutionScale( .25 )`
and sets `NearestFilter` on both sides of the target. It also sets the target
to `UnsignedByteType`, but `PassNode.setup()` overwrites that with the
renderer's output type, so the dump binds an `rgba16float` texture.

**The render-object function.** `updateBefore()` swaps the renderer's
render-object function for the length of `super.updateBefore()`, then puts
the old one back. For each draw, the function derives a retro material from
the draw's own, cached on the source's `version`:

- The retro material is a `MeshBasicNodeMaterial` for a basic source and a
  `MeshPhongNodeMaterial` for anything else.
- Its `vertexNode` is the module-level `_clipSpaceRetro`. That node computes
  the clip position, snaps `xy / 2w` to the `screenSize` grid, and writes two
  varyings, `_affineUv = uv() · w` and `_w = w`.
- Its `colorNode` is the source's, or `materialColor`. A standard source with
  an `envMap` (or `scene.environment`) mixes in a `CubeMapNode` reflection by
  metalness.
- Its `contextNode` is a `context( { getUV, getTextureLevel } )`.
  - `getUV` exists only with `affineDistortion`. It returns
    `affineDistortion.mix( uv(), _affineUv / _w )`, or `reflectVector` for a
    cube texture.
  - `getTextureLevel` returns `uint( 0 )` unless `filterTextures` is set.
  - `TextureNode.setup()` asks both keys when its uv or level is unset.
- Last, `for ( const property in material )` copies every property of the
  source that the retro material also has. A classic material
  (`GLTFLoader`'s, say) has none of `NodeMaterial`'s slots, so the retro
  nodes stay. A node material has all of them, null ones included, so it
  overwrites them and is drawn as itself, as a basic or Phong material.

On the page, three's dump shows the effect of that copy. The mug
(`coffeeMug.glb`, a `KHR_materials_unlit` material, so a `MeshBasicMaterial`)
is snapped and sampled at level 0 (`m03`/`m04`). The smoke, a
`MeshBasicNodeMaterial`, is neither (`m05`/`m06`).

**The pass's texture.** It is a `PassTextureNode`. Its uv comes from
`builder.context.getUV` when there is one, which is what
`replaceDefaultUV( barrelUV( curvature ), retroPass )` relies on. It is
nearest-filtered, so the tap is a `textureLoad`.

**The CRT stack.** `CRT.js` has `barrelUV`, `barrelMask`, `colorBleeding`,
`scanlines` and `vignette`. `Shape.js` has `circle`. `Bayer.js` has
`bayerDither`. Every one is a `Fn()` with no layout, so it is inlined.
`colorBleeding` calls `convertToTexture( color )` and makes three taps of the
result. The page chains:

1. `colorBleeding( replaceDefaultUV( barrelUV( curvature ), retroPass ),
   amount )`
2. `bayerDither`
3. `posterize`
4. `vignette`
5. `scanlines`

The bleed `amount` grows toward the screen's edge through `circle()`.

**The sky.** The page's background is an inline `Fn` of `normalWorld`.
Three runs every `Fn` body inside the material that uses it, and the
background's material is `BackSide`. So `normalWorld` there is the negated
`normalView`.

### 79.2 The port

`nodes::display::retro_pass` wraps a `PassNode`. `crt`, `shape` and `bayer`
are plain functions returning the graph. The pass's texture
(`RetroTextureNode`) and the CRT output are gated against three's dump of
the page: `retro_barrel_matches_three` (`m08`) and `retro_crt_matches_three`
(`m10`) in `tests/nodes_display_wgsl.rs`. `tests/retro_frames.rs` checks the
pass's own frames on the GPU. The port needed these pieces:

- **A render-object function.** `renderer::RenderObjectFunction` is a
  `pub(crate)` trait. It has `material( source, background ) -> material`
  and a `variant()` that tags the derived material's program key, hashed
  with `VARIANT_RENDER_OBJECT_FUNCTION`. `PassNode` holds an optional one.
  It installs it on the renderer around its own render and restores the
  previous one afterwards, as `updateBefore()` does. The render loop asks the
  function once per draw, the skybox included, exactly where three calls it.
- **`PassNode::set_resolution_scale`.** The target is
  `floor( size · scale )`, at least one texel, because wgpu rejects a
  zero-sized texture.
- **Which material a draw gets.** Three decides with a for-in copy. The port
  has one material struct for both kinds, so `is_node_material` decides by
  the node slots: a source with none set is classic. A classic source is
  cloned and given the retro `vertex_node`, `color_node` and `context_node`,
  as Basic or as Phong. A node source is cloned as it is. The one case this
  gets wrong is a node material with no slot set at all, say a bare
  `MeshBasicNodeMaterial::new()`. Three's for-in copies its null
  `vertexNode`, `colorNode` and `contextNode` over the retro ones, so three
  draws it as itself, unsnapped and at the map's own level. The port cannot
  tell it from a classic material, so it snaps it.
- **`context_node` on a material.** `MeshBasicNodeMaterial::context_node` is
  `NodeMaterial.contextNode`. `NodeMaterial` setup pushes its keys for the
  whole build, through `push_context_value`. `tsl::texture()` reads `getUV`
  and `getTextureLevel` from the context in force when the tap is made.
  `getUV` replaces the default uv, and the map's uv transform still applies
  after it. `getTextureLevel` turns a filtered `Sample` into
  `Level( float( 0 ) )`. An unfilterable map keeps its `textureLoad`.
- **`replace_default_uv( uv, node )`.** This is `replaceDefaultUV` as a
  `context( node, { getUV: uv } )`. `RetroTextureNode` is a `CustomNode` that
  reads `getUV` at build time, so the wrapper reaches it. A tap already made
  keeps its own uv.
- **`_clipSpaceRetro`.** Three makes it once, at module level. The port makes
  it once per thread, so every retro material shares the same two varyings.
- **A deferred background `Fn`.** `background_node_color_node` sees an
  argument-less, non-layout call. It wraps it in a call of its own, which
  `setup_diffuse_color` resolves through `resolve_fn_call` inside the skybox
  build. This is the deferral `resolve_fog_factor` already gives
  `scene.fogNode`. Without it, the sky's `normalWorld` would read the
  front-sided normal and the gradient would be upside down.
- **Samples outside the fragment stage.** The smoke's `positionNode` taps the
  Perlin texture in the vertex shader. WGSL has no `textureSample` there, so
  the builder emits `textureSampleLevel( …, 0 )`, three's
  `generateTextureSampleLevel()` at a literal level 0. The hunk is the same
  as on the `display-pages-1` branch.
- **`colorBleeding`'s RTT.** The effect makes an `rtt()` and returns a plain
  `NodeRef`. The renderer reaches an `RttNode` only while it is alive, so the
  result is wrapped in `Owned` (`rtt.rs`), which holds the `RttNode`. `Owned`
  is cacheable like any node, so the bleed's `vec3` lands in one `var` read
  three times by `bayerDither`, as three's `nodeConst` does.
- **The mug.** `GltfLoader` now honours `KHR_materials_unlit`: such a
  material is a Basic one with `baseColorFactor`, an sRGB `baseColorTexture`,
  `doubleSided` and `alphaMode`, and nothing else
  (`tests/gltf_loader.rs`, `coffee_mug_unlit_material`).

**One shader difference left.** The retro mug and smoke are Basic materials.
Three's Basic flow emits its lighting terms
(`indirectDiffuse = 1 · AO · diffuseColor`) and the port's Basic flow does
not. The result is the same colour.

**The page is ungraded.** three.js fails its own reference for the page on
this machine. `docs/webgpu_postprocessing_retro-progress.md` has the scores.

### 79.3 Not ported

- The `MeshStandardMaterial` + `envMap` / `scene.environment` branch, which
  mixes a `CubeMapNode` reflection into `colorNode` by metalness. The page
  takes it only for the Damaged Helmet, which is reachable only from the GUI.
  A standard source is drawn as a Phong one without the reflection.
- `getUV`'s cube-texture case (`reflectVector`), and three's callback form of
  `replaceDefaultUV`. The port takes the uv itself, which is what
  `() => uv` amounts to.
- The per-material cache and `dispose()`. The port derives the material per
  draw (a clone) and keys its programs on the source's, so a changed source,
  or a changed `set_filter_textures`, is picked up on the next frame without
  one.
- The background draw keeps its Basic material. Three's background is a
  plain `NodeMaterial`, so its retro material is a Phong one with
  `lights = false` and every node copied over. That draws the diffuse colour
  plus a black emissive, which is the background colour unchanged (`m01`).
- Sprite, points, fat-line and normal materials are drawn as themselves.
  Three would hand them to a Phong material, which the port's flows for those
  kinds cannot express.
- `bayer16( uv )`, `Bayer.js`'s texture lookup, which decodes an embedded
  PNG. No ported page uses it.
- `barrelMask` is ported but has no gate. The page does not call it, so
  there is no dump.
- Parameter defaults. Three's functions default most arguments (`intensity
  = 0.3`, `coord = uv()`, …). The port takes every argument explicitly, and
  each function's documentation gives three's default.
- The page's GUI, its model switch and the Damaged Helmet with its
  `venice_sunset_1k.hdr` environment.

## 80. `FilmNode`, `Sepia.js` and `BleachBypass.js`

### 80.1 What three does

- `film( inputNode, intensityNode = null, uvNode = null )` is a `FilmNode`.
  Its `setup()` returns an inline `Fn()` call. It adds
  `rgb · clamp( rand( fract( uv + time ) ) + 0.1, 0, 1 )` to the colour.
  With an intensity it returns `mix( input, grain, intensity )`, so 0 is the
  input unchanged. Alpha is kept.
- `sepia( color )` is an inline `Fn()`. Its three dot products give the
  classic sepia matrix, and it keeps alpha.
- `bleach( color, opacity = 1 )` is an inline `Fn()`. It is an overlay of the
  colour with its own luminance, picking the multiply or screen half by
  `min( 1, max( 0, 10 · ( lum - 0.45 ) ) )`. The overlay is mixed in by
  `color.a · opacity` through an `addAssign`, so the result is a `var`.

### 80.2 The port

All three are plain functions in `nodes::display` that return the graph:
`film( input, intensity, uv )` with `Option`s for the two nullable
arguments, `sepia( color )` and `bleach( color, opacity )`.

No `webgpu_*` page uses any of them, so there is no example dump to gate
against. `tools/dump-pages/film_sepia_bleach.html` is a minimal page for
`tools/dump-webgpu.mjs --html`. It runs `bleach( scenePass, uniform( 0.8 ) )`,
`sepia()` and `film()` with no intensity each through `convertToTexture()`,
then `film( …, uniform( 0.5 ) )` as the `RenderPipeline`'s output, so each
effect has a quad of its own. The dump's `m03`, `m05`, `m07` and `m09` are
the fixtures of `bleach_bypass_matches_three`, `sepia_matches_three`,
`film_no_intensity_matches_three` and `film_matches_three` in
`tests/nodes_display_wgsl.rs`.

### 80.3 Not ported

- `FilmNode` as a node class with settable `intensityNode` / `uvNode`. The
  port builds the graph once from its arguments.
- `bleach`'s `opacity = 1` default. The port takes it explicitly.

## 81. The stereo display passes (`webgpu_display_stereo`)

### 81.1 What three does

`webgpu_display_stereo` renders the same scene through one of three passes:

- **`stereoPass( scene, camera )`** is a `PassNode` that overrides
  `updateBefore()`. It updates a `StereoCamera` (`aspect = 0.5`) from the
  camera, then renders the scene twice into its own target: the left eye
  into the left half's viewport and the right eye into the right half's. It
  has no quad of its own, so the page's only quad is `RenderPipeline`'s.
- **`StereoCompositePassNode`** is the abstract base of the other two. It
  renders each eye into its own half-float target, `_renderTargetL` and
  `_renderTargetR`, at the full drawing-buffer size, then draws a quad that
  combines them into the pass's target. Both renders are bracketed by
  `RendererUtils.resetRendererState()` and `restoreRendererState()`.
- **`anaglyphPass`** overrides `updateStereoCamera()`. Instead of
  `StereoCamera.update()`, it places each eye `eyeSep / 2` along the camera's
  right axis. Through `CameraUtils.frameCorners()`, it frames a virtual
  screen `planeDistance` in front of the camera from each eye, so anything on
  that plane has zero parallax. The quad is
  `vec4( clamp( Mₗ · L.rgb + Mᵣ · R.rgb ), max( L.a, R.a ) )`. `Mₗ` and `Mᵣ`
  come from a table of seven algorithms (True, Grey, Colour, Half-Colour,
  Dubois, Optimised, Compromise), each in three colour modes (red/cyan,
  magenta/cyan, magenta/green).
- **`parallaxBarrierPass`** draws a quad that takes the left eye where
  `mod( screenCoordinate.y, 2 ) > 1` and the right eye elsewhere: alternate
  rows.

`StereoCamera.update()` caches the seven inputs of the eye projections. On a
miss it rebuilds both eye projections as off-axis frusta, writing elements
`[0]` and `[8]` of a copy of the camera's projection matrix. On every call it
sets each eye's `matrixWorld` to the camera's, translated by `∓eyeSep / 2`.

### 81.2 The port

| three.js | port |
|---|---|
| `StereoCamera` | `cameras::StereoCamera` |
| `CameraUtils.frameCorners` | `addons::camera_utils::frame_corners` |
| `stereoPass` / `StereoPassNode` | `nodes::display::stereo_pass` / `StereoPassNode` |
| `StereoCompositePassNode` | `CompositeState`, crate-private |
| `anaglyphPass`, `AnaglyphAlgorithm`, `AnaglyphColorMode` | the same names in `nodes::display`, plus `anaglyph_matrices()` |
| `parallaxBarrierPass` / `ParallaxBarrierPassNode` | `nodes::display::parallax_barrier_pass` / `ParallaxBarrierPassNode` |

**The passes hold a `PassNode`.** Three subclasses `PassNode`; the port
keeps one as a field, for its render target, its texture nodes and
`renderTarget.samples = renderer.samples`. The pass's entry in the
update-before registry (`register_texture_update`) is then pointed at the
stereo node's own state, so the eyes are rendered where
`PassNode.updateBefore()` would have rendered the scene once.

`StereoPassNode` reuses the pass's own render bracket through
`PassNode::render_with`, which is crate-private and new. That bracket sizes
the target, sets samples, toggles previous textures, sets `cameraNear` /
`cameraFar`, and saves and restores the target and MRT. It also applies the
pass's `auto_clear_depth`, opaque / transparent, lighting and
`camera_layers` settings, and restores them after. Three's
`StereoPassNode.updateBefore()` applies none of these, but they are all
inert at their defaults, which a stereo pass never changes. Inside the
bracket, the pass clears colour and depth once (three's `renderer.clear()`
also clears stencil, which the port does not allocate), then renders each
eye with `render` into its half's viewport.

**The anaglyph eyes keep their world matrices.** `frame_corners` writes the
eye's quaternion. The port then composes `matrix_world` from position,
quaternion and scale, and inverts it, as three's override does. The eyes have
`matrixAutoUpdate` off, so the render does not overwrite them.
`tests/cameras_stereo_camera.rs` checks this through a full render update.

**The colour matrices** are a 21-entry table, transcribed from three's
`ANAGLYPH_MATRICES` and passed through the same row-major to column-major
`createMatrixPair()`. The entries three sums in JavaScript are summed in the
same order in `f64`. Changing `algorithm` or `colorMode` writes the two
`mat3` uniforms, but only when the value changes, as three's setters do.

### 81.3 Divergences

- **The eyes' projections are WebGPU-style.** The port's `PerspectiveCamera`
  defaults to a `[0, 1]` depth projection. On this page, three's camera keeps
  the WebGL-style matrix its constructor built, and `StereoCamera.update()`
  copies it. Under WebGPU's `[0, 1]` clip, that matrix maps view depth `d`
  to `((f + n) d - 2fn) / ((f - n) d)`, which is `0` at `d = 2fn / (f + n)`.
  So three's stereo and parallax eyes clip near at about twice `near`
  (`0.1998` for the page's `0.1` / `100`), while the port's clip at `near`.
  The spheres orbit at radius 5 and `OrbitControls` allows a distance of 1
  to 25, so a sphere can enter that band, but nothing in the graded frame
  comes that close.
  `frame_corners` writes three's WebGL-style matrix whatever the coordinate
  system, as three does, so the anaglyph eyes are the same in both.
- **The source camera's world matrix is brought up to date first.** Three
  never updates it inside a stereo pass, so on the page its eyes trail
  `OrbitControls` by one update. The port's `look_at` does not touch the
  world matrix at all, so the passes call `update_matrix_world` on the camera
  before reading it. At rest, which is the graded frame, the two agree.
- **No scissor.** `StereoPassNode` sets `renderTarget.scissorTest` and two
  scissor rectangles, but `WebGPURenderer` reads the scissor test from the
  canvas target only. In three they have no effect, while the port's
  renderer would honour them. The viewports alone confine each eye, as in
  three.
- **The eye offset is per `StereoCamera`.** Three's `_eyeLeft` / `_eyeRight`
  are module-scoped, so two stereo cameras with different `eyeSep` can read
  each other's offset on a cache hit. Nothing in three's examples does this.
- **`StereoCamera` is not `Clone`.** A `PerspectiveCamera` clone shares its
  scene-graph node, so a clone would move the original's eyes.

### 81.4 Gates

- **CPU, against three's numbers.** `tools/stereo_camera_reference.mjs` runs
  three r187dev's `StereoCamera`, `frameCorners` and `AnaglyphPassNode` in
  node and asserts `REVISION`. Its output is
  `tests/fixtures/stereo_camera/three_r187dev.json`.
  `tests/cameras_stereo_camera.rs` checks against it, to 1e-12 relative:
  - the page camera's eye projections and world matrices;
  - the projection cache, through a sequence of updates;
  - `frameCorners`;
  - all 21 matrix pairs;
  - the anaglyph eyes.
- **WGSL.** `tests/nodes_display_wgsl.rs` checks the anaglyph and parallax
  barrier quads against three's `m06` dumps of the page, set to each effect
  (`tools/dump-pages/display_stereo_*.html`). The two `main()` bodies are
  also byte-identical to three's (checked with `cmp` on the extracted
  region). The parallax barrier's entry point lists `fragCoord` before the
  varying, where three lists it after. `stereoPass` has no quad, and its
  `RenderPipeline` output quad is the same module three builds for every
  effect.
- **GPU.** `tests/stereo_frames.rs` gives each eye its own colour through
  layers 1 and 2, then checks every pixel:
  - `stereoPass` puts the left eye in the left half and the right eye in the
    right half;
  - `parallaxBarrierPass` alternates rows, with the left eye on odd rows
    from the top;
  - `anaglyphPass` writes `clamp( Mₗ·L + Mᵣ·R )` with both eyes, with each
    eye alone, and after a change of algorithm and colour mode.
- **The rung** grades `webgpu_display_stereo` (the stereo effect, which is
  the page's default) against three's screenshot.

### 81.5 Not ported

- The inspector GUI. The example exposes the GUI's `onChange` handlers as
  `set_effect`, `set_eye_sep`, `set_anaglyph_algorithm`,
  `set_anaglyph_color_mode` and `set_plane_distance`, and the binary takes an
  `anaglyph` or `parallax_barrier` argument.
- `material.contextNode = context( builder.getSharedContext() )` on the
  composite quads. The port's quad materials build in their own context, as
  every other display node's do.
- `dispose()`. The targets and materials are dropped with the node.

## 82. `OITPassNode` (`webgpu_oit`)

`oit_pass( scene, camera )` ports `examples/jsm/tsl/display/OITPassNode.js`,
McGuire and Bavoil's weighted blended order-independent transparency. The
code is `src/nodes/display/oit_pass.rs` and the page is
`examples/webgpu_oit.rs`. Three subclasses `PassNode`. The port wraps one
and renders through its `render_with`, so the default pass saves and restores
exactly what `PassNode.updateBefore()` does. Inside it come two renders:

1. **The default pass**, into the pass's own target. It draws everything
   `isOITCapable()` rejects.
2. **The OIT pass**, into a second target with `count: 2` that shares the
   pass's depth texture. It draws only what qualifies, with `depthWrite` off,
   `autoClearDepth` off, `opaque` off and the scene's background taken away.
   The MRT is `accum: vec4( output.rgb * alpha, alpha ) * weight` into
   `rgba16float` with `One` / `One`, and `revealage: alpha` into `r8unorm`
   with `Zero` / `OneMinusSrcColor`. They clear to `( 0, 0, 0, 0 )` and
   `( 1, 1, 1, 1 )`. The default weight is equation (9): `alpha * clamp(
   0.03 / ( ( -z / 200 )^4 + 1e-5 ), 1e-2, 3e3 )`.

The node's value is the composite `vec4( mix( accum.rgb / max( accum.a, 1e-5
), beauty.rgb, revealage.r ), beauty.a )`.

### 82.1 What the renderer gained

- **The render-object function.** Three swaps
  `renderer.setRenderObjectFunction()` for each render. The port has no
  render-object hook, so it sets `Renderer.oit` (`OitRenderObjects::Default`
  or `Accumulate`). Three calls the function once per render item, before
  `renderObject()` splits a `DoubleSide` material into its back and front
  halves. The port's render loop filters *after* that split
  (`src/renderer/mod.rs`, the `self.oit` filter below the side split), but
  both halves carry the same material, so both go or neither does, as in
  three.
  `Accumulate` also forces `depth_write = false` on the draw's material copy.
- **MRT blend modes are `BlendMode`s.** `MRTNode.setBlendMode()` takes a full
  `BlendMode` in three. `BlendMode` is now public, with `BlendMode::new()` and
  `From<Blending>`, and `MrtNode::set_blend_mode` takes either one.
- **Attachment 0 under an MRT.** It goes through `getBlendMode(
  textures[ 0 ].name )`, as in three. A target's first attachment answers to
  `output` unless `RenderTarget::set_texture_name( 0, … )` names it
  otherwise; the OIT target names it `accum`. An unset `output` keeps the
  material's blending (three's `MaterialBlending` seed), and any other unset
  name gets none (`_noBlending`).
- **Per-attachment clear colours.** `MrtNode::set_clear_color` is
  `setClearColor()`. The render pass clears each attachment to the MRT's
  value for its name, and otherwise to the old defaults: the renderer's
  clear colour for attachment 0, `( 0, 0, 0, 1 )` for the rest.
- **Typed MRT members.** `getOutputType( index )` gives a member the
  attachment's channel count, and an integer format's `u32` / `i32`
  component (`getTextureType()`, `RenderTarget::output_types`). The `r8unorm` `revealage` is an `f32`
  `@location( 1 )` in three's dump (`output.m1 = Output.w;`), and now in the
  port too. `MrtContext.output_types` carries the types from the renderer to
  the builder.

### 82.2 Against three's dump

The page dumps seven modules (`m00`–`m06`) and four render pipelines. The
port builds the same four: the opaque knot, the OIT front and back sides (the
same blend states, `depthWriteEnabled: false`) and the composite.

- **The composite is built at each read, not into a var.** `renderOutput()`
  reads the pass node as `.rgb` and `.a`. Three's `PassNode.isCacheable()` is
  `false`, so the join comes out inline twice, `max` and `mix` included. The
  port returns the composite through a `CustomNode` whose `is_cacheable()` is
  `false` for the same reason. The bare join would be counted twice and
  hoisted into a `nodeVar`.
- **The lit materials.** `m01`, `m03` and `m04` are ordinary
  `MeshStandardMaterial`s above `outgoingLight`. They differ there only in
  ways §8 already lists (hoisted accumulator zeros, named lighting temps,
  where the indirect-diffuse block sits). The gates compare from
  `outgoingLight` on, which is the `Output` and both MRT members. The one
  OIT-specific line above it, the back side's `normalViewGeometry * -1.0`, is
  compared on its own. The `accum` member is written straight into
  `output.m0` rather than through `let nodeConst16`, per §8's "MRT member
  values are not promoted to a var".

### 82.3 The first frame

The OIT target is a render target of its own. On its first render,
`Renderer._renderScene()`'s "make sure a new render target has correct
default depth values" clears the depth it shares with the pass, just as on
`webgpu_deferred` (§27). So on the graded first frame the knot does not hide
the transparent planes and spheres. Three's reference shows the same, and
the port reproduces it. From the second frame on, the transparents are
depth-tested against the opaque depth. `tests/oit_frames.rs` asserts both.

### 82.4 Gates

- The `webgpu_oit` e2e rung: 0 of 100000 pixels. It also has a
  `steady_frame_builds_nothing` entry.
- `tests/nodes_display_wgsl.rs`:
  - `oit_composite_matches_three` against `m06`;
  - `oit_default_pass_matches_three` against `m01`;
  - `oit_accumulate_matches_three` against `m03`;
  - `oit_accumulate_back_side_matches_three` against `m04`.
- `tests/oit_frames.rs` uses two overlapping half-transparent quads and an
  opaque one, with `renderOrder` forcing each draw order in turn:
  - the overlap is the order-free average in the painter's-wrong order;
  - the OIT frame is byte-identical in both orders;
  - a plain `pass()` of the same scene changes with the order.

### 82.5 Not ported

- The WebGL backend's `renderTarget.samples = 0` branch of `setup()`. Only
  the WebGPU branch exists here: the OIT target takes the pass target's
  sample count.
- `isOITCapable()`'s `transmissionNode` clause, because the port's materials
  have no `transmissionNode`. Its `backdropNode` clause *is* ported:
  `is_oit_capable()` checks `material.backdrop_node`
  (`src/nodes/display/oit_pass.rs`).
- `PassNode`'s `autoClear` / `autoClearColor` / `autoClearStencil` copies.
  The port's `PassNode` carries `autoClearDepth` only. Three's defaults, all
  `true`, are what the renderer already has.
- `setMRT()` on the OIT pass node, which three applies to the default pass
  only.
- `dispose()`. The targets are freed when the last handle drops.
- The page's Inspector GUI. The example keeps `oit` and `opacity` as fields,
  with `set_oit()` and `set_opacity()`.

## 83. `Water2Mesh` (`webgpu_water`)

`Water2Mesh` (`addons::objects`) is `examples/jsm/objects/Water2Mesh.js`.
Upstream exports its `Mesh` subclass as `WaterMesh`, and the crate already
has a `WaterMesh` (§76), so the port takes the file's name, as three's own
docs do for the module. A `transparent` `MeshBasicNodeMaterial` (upstream's
bare `NodeMaterial`) has as its `colorNode` the private `WaterNode`. Two
normal maps are scrolled along a flow, either `flowDirection` or a flow
map's `rg * 2 - 1`. They are cross-faded on a half cycle so that neither
visibly resets. A Schlick Fresnel term then mixes a refraction with a planar
reflection, and the result is tinted by `color`. The six uniforms are public
`SettableValue`s on the struct, and `flowConfig` is one of them.

### 83.1 `WaterNode`

`WaterNode` is a `CustomNode` with `updateBeforeType = RENDER`. Its
`updateBefore( frame )` is `updateFlow( frame.deltaTime )`, which the port
also exposes as `Water2Mesh::update_flow`. `flowConfig.x` advances by
`flowSpeed * delta`, and `.y` stays half a cycle (0.075) ahead of it. When
`.x` reaches the cycle (0.15), both reset. When `.y` reaches it, `.y` wraps.
`.z` is the half cycle. The renderer's `NodeFrame` (§57) reports a
`deltaTime` of 0 on the first frame, so the graded frame has `flowConfig =
( 0, 0.075, 0.075 )` in both three and the port.
`tests/water2_frames.rs` steps the flow through a wrap and a reset with
pinned time.

The refraction is not a second render. It is `viewportSharedTexture(
viewportSafeUV( screenUV + offset ) )`, the pass drawn so far (§61). The
renderer splits the pass and copies the framebuffer just before the water's
draw, which is why the page gives the water `renderOrder = Infinity`.
`viewportSafeUV` falls back to the unoffset `screenUV` where the offset uv
lands on something nearer than the water.

The reflection is `reflector()`, offset by the same `normal.xz * 0.05`.
Upstream calls `this.waterBody.add( reflectionSampler.target )` inside
`setup()`, at the first build. As in §76.1, the port builds the graph at
construction and keeps the add's timing with `add_target_on_setup`. On the
first frame the target's world matrix is the identity, and the reflector
mirrors about `z = 0`. In `webgpu_water` that plane is culled, so three's
dump of the graded frame has no reflector pass, the reflection is black, and
the water is the tinted refraction. The port's first frame is the same.

### 83.2 WGSL

`tests/nodes_water_wgsl.rs` compares both branches of `WaterNode` with
three's dumps, which are committed verbatim:

* the `flowDirection` branch, `m18` / `m19` of `webgpu_water`, in
  `tests/fixtures/webgpu_water/water.*.wgsl`;
* the flow-map branch, which no example builds. It is `m03` / `m04` of
  `tools/dump-pages/water2_flow_map.html`, in
  `tests/fixtures/webgpu_water/water_flow_map.*.wgsl`.

The vertex stage matches statement for statement after the `VERTEX_`
sub-build is undone. The fragment matches from `// flow` to the opacity
multiply. Its uniform structs match by membership. Its texture and sampler
bindings match by their sorted types; their binding indices are not compared.
Every difference is an existing class:

* **`screenUV`** is read three times: by the refraction uv, by
  `viewportSafeUV`'s fallback, and by the reflector's `flipX()`. The port
  assigns it to a var once (§8). The test inlines it.
* **`screenUV.flipX()`** is parenthesised (§55.3).
* **The output clamp** is three's `let` and the port's `var` (§8). It is
  checked only for being present.

`webgpu_water`'s scene pass has an MRT, so the dump's tail also writes
`output.m0` / `output.m1`. The gate builds the material without one. That
changes nothing before the tail.

### 83.3 The page

`examples/webgpu_water.rs` follows the page. Its post-processing is an MRT
scene pass of `output` and `emissive`, then `bloom( emissive, 2 )` added to
the beauty, then `renderOutput()`, then `fxaa()`. The other shaders on the
page (the standard and physical materials, bloom, FXAA, the background and
the PMREM) are existing crate code. The new tests gate none of them except
the `Clutter` material's transmission term, below.

There are three ordering differences:

* The Ultra HDR environment is loaded synchronously, before the first frame.
  Upstream's `load()` callback can land after it.
* The renderer is created at the top of `init()`, not after the floors,
  because the background cube and the PMREM need it.
* The first render adds the mirror's target, as above.

The pool (`models/gltf/pool.glb`) needed two glTF loader fixes:

* **`transmissionTexture`.** The `Clutter` material is `transmission: 1`
  times a texture whose red channel is 0 almost everywhere. Only the light
  beams and circles transmit. The loader now reads the texture into the
  material's new `transmission_map`, and the node material multiplies its
  red channel into `transmission` as three's `transmissionMap` does.
  `tests/nodes_water_wgsl.rs` (`clutter_transmission_map_matches_three`)
  gates that term, the map's sample and `Transmission = ( <factor> *
  <sample>.x );`, line for line against three's `m17`, the `Clutter`
  material in the transmission pass. That dump is committed verbatim as
  `tests/fixtures/webgpu_water/clutter.fragment.wgsl`. The rest of the
  material is not gated: a full-fixture gate would need the page's lights
  and environment.
* **`occlusionTexture.strength`.** `SPWallsFloorStairs` sets it to 0, which
  three applies as `aoMapIntensity = 0`. The loader ignored it, so the AO map
  darkened the pool's interior and, through the refraction, the water. The
  water's mean colour was (18, 20, 19) against three's (62, 70, 63).
  `ao_map_intensity` now takes the strength.

Three's e2e skips the page (`'webgpu_water', // 1 min` in its exception
list), so it has no rung. Its first frame, scored informally with
`three_rs::testing::compare` (three's comparator, 0.1 % threshold), differs
from `examples/screenshots/webgpu_water.jpg` in 6 pixels (0.006 %). It
differs from a local dump of three's page in 0 pixels.

### 83.4 Not ported

- The page's `Inspector` panel. Its four controls are methods on the
  example: `set_color`, `set_scale`, `set_flow_x` and `set_flow_y`.
- Rebuilds. Three re-runs `setup()` on every material rebuild, which makes a
  new `reflector()` and adds another target. The port keeps one reflector
  for life.
- Swappable maps. Three's `normalMap0`, `normalMap1` and `flowMap` are
  `TextureNode`s whose `.value` can be replaced. The port stores `Texture`s.
- Missing normal maps. `Water2MeshOptions::new` requires both.
- `color` as a number or a CSS string. The option is a `Color`;
  `Color::from_hex` converts the page's `'#99e0ff'`.
- The `isWater` flag.

## 84. TSL sweep 6: the compute, storage and subgroup batch

The sweep ports the compute/storage rows that were still Absent, the
subgroup family, the two subgroup indices from the utils family, and
`attributeArray`. Every function is gated in `tests/nodes_tsl_batch.rs`
against a kernel or material that `tests/fixtures/tsl_batch/probe.html`
builds with three, dumped by `tools/dump-webgpu.mjs`. The compute probes go
through `renderer.compute( Fn( build )().compute( count ).setName( name ) )`
after `renderer.init()`, so they are dumped as
`m00N_compute_compute_<name>.wgsl`. Their fixtures are named
`<name>.compute.wgsl`.

### 84.1 The subgroup family

`SubgroupFunctionNode` is `Node::Subgroup { method, a, b }`, and
`src/nodes/tsl/gpgpu.rs` holds one function per export. The reductions and
scans are `subgroupAdd`/`Mul`/`And`/`Or`/`Xor`/`Min`/`Max` and their
`Inclusive`/`Exclusive` forms. The votes are `subgroupAll`, `subgroupAny`
and `subgroupBallot`, and there is `subgroupElect`. The broadcasts and
shuffles are `subgroupBroadcastFirst`, `subgroupBroadcast`,
`subgroupShuffle` and `subgroupShuffleXor`/`Up`/`Down`. The quad
operations are `quadSwapX`/`Y`/`Diagonal` and `quadBroadcast`.

The types follow `generateNodeType()` and `getInputType()`:

- `subgroupElect` is a `bool`.
- `subgroupBallot` is a `vec4<u32>`.
- Every other function takes the longer of its inputs' types. A matrix
  counts as length 0, and `b` wins a tie.

The parameters follow `generate()`:

- `subgroupBroadcast`, `subgroupShuffle` and `quadBroadcast` build `a` at
  the node's type. They build `b` as an `int` when it is a `float` (a lane
  id given as a JS number), and at the node's type otherwise.
- The mask and delta shuffles build `b` as a `uint`.
- The rest build both inputs at the input type.

A subgroup function in the vertex stage is an error. Three logs it and
goes on building; the port panics (`assert_ne!` in `generate_subgroup`).

Three exports these functions through `nodeProxyIntent`. As everywhere in
the port, the plain node is three's output.

### 84.2 `enable subgroups;` and the subgroup builtins

Building a subgroup function, or reading `subgroupSize`, `subgroupIndex` or
`invocationSubgroupIndex`, enables `subgroups` in that stage. This is
`enableSubGroups()`. The stage's `// directives` block then holds
`enable subgroups;`.

A compute entry point also takes the subgroup builtins three registers
through `getBuiltin( …, 'attribute' )`, ahead of its four fixed parameters.
It ends with `@builtin( subgroup_size ) subgroupSize : u32`, which three's
`getAttributes( 'compute' )` appends.

The §8 divergence still stands, but it is narrower now. Three emits the
directive and `subgroupSize` in every kernel on a device that has
`subgroups`. The port emits them only in a stage that uses them, so a
kernel without them still runs on any adapter. For a kernel that does use
them, the text is three's. `canonical_compute` strips the directive and the
parameter from three's side only for the probes that use neither.

Natively, `wgsl_source` (`src/renderer/programs.rs`) drops the
`enable subgroups;` line before naga sees it. naga 30 parses the directive
but refuses it as unimplemented, and gates the subgroup operations on
`Capabilities::SUBGROUP` instead.

The fragment stage has three's header:
`// global` / `diagnostic( off, derivative_uniformity );`, followed by the
`// directives` block.

`subgroupIndex` and `invocationSubgroupIndex` are compute-only. Three would
read them in the vertex stage as an attribute builtin, and in the fragment
stage through a varying. WGSL allows neither, so the port asserts instead.
`subgroupSize` read outside compute gives three's warning and `0u`.

### 84.3 The device feature

`Renderer::new` requests `wgpu::Features::SUBGROUP` when the adapter has it.
When the adapter lacks it, the device is still created; only subgroup
kernels are affected. `compute()` checks `ComputeProgram::subgroups`
against the device. Without the feature it logs three's
`The 'subgroups' feature is not supported by the current device.` once, and
dispatches nothing.

Three logs the same line, then hands the browser a module the browser
rejects. wgpu would panic on that module instead.

The warning is logged once per thread, across every renderer on it; three
logs it on every build that enables subgroups.

A material is guarded the same way. A fragment stage that builds a subgroup
function (`subgroup_fragment_matches_three`) sets `NodeProgram::subgroups`.
Without the feature, the renderer builds the program but creates no
pipeline for it, logs the same line, and skips the material's draws. naga
would otherwise fail to validate the module, with the directive stripped and
no `Capabilities::SUBGROUP`, and with no error scope wgpu's default handler
would panic. In a browser the material would be rejected.

The web build never has the feature: wgpu 30.0.1's WebGPU backend has no
`subgroups` entry in `FEATURES_MAPPING` (`src/backend/webgpu.rs:768`). So a
subgroup kernel or material is skipped there, with the message.

`tests/renderer_compute_subgroups.rs` (in `tests/gpu_only`) dispatches 256
invocations in workgroups of 128, each storing `subgroupAdd( 1u )` and
`subgroupSize`. It asserts:

- The size is a power of two in 1..=128, so every subgroup is full.
- Every invocation sees the same size.
- Every sum equals the size.

On an adapter without the feature, the test prints why and returns.

### 84.4 What naga 30 cannot run

The port's WGSL for these calls matches three's dump. naga 30 cannot run
three of them natively:

- **`subgroupElect()`.** naga's WGSL front end lists it as a keyword
  (`naga-30.0.1/src/keywords/wgsl.rs:430`), but `lower/mod.rs` has no arm
  for it. The `subgroupBallot` arm is at `:3675`. So a kernel that calls it
  fails to parse. The `subgroup_bits` gate checks the text against three's,
  then validates the same kernel without `subgroupElect` through naga.
- **`subgroupBroadcast`, `subgroupShuffle` and `quadBroadcast` ids.** WGSL
  takes an `i32` or a `u32` id. naga's `validate_subgroup_gather`
  (`src/valid/function.rs:718`) accepts only `u32`. Three's rules build the
  id as an `int`, or at the input type, where the id wins a tie. So any
  scalar `e` with a `u32` id validates, at the cost of converting `e` to
  `u32`; a vector `e` fails. `subgroup_shuffle_matches_three` checks three's
  `int` ids as text, then validates a `u32` variant.
  `subgroupBroadcast` and `quadBroadcast` also need a constant id. Three's
  `int`-from-number rule gives them one.

These three rows are Partial. The other subgroup functions pass naga with
`Capabilities::SUBGROUP`.

### 84.5 `quadBroadcast`'s arity

At 5f610f5 three declares `quadBroadcast` with `setParameterLength( 1 )`.
`quadBroadcast( e, id )` logs "parameter length exceeds limit" and drops
`id`. `generate()` then reads `getNodeType()` off the missing `bNode` and
throws. So three cannot build it, and there is no fixture.

The port takes the `id` that WGSL's `quadBroadcast` needs. It generates
what three's `QUAD_BROADCAST` arm was written to produce, and the
`quad_broadcast_validates` test validates that through naga.

### 84.6 `BarrierNode.setup()`

The subgroup probes start with `workgroupBarrier()`. Tint rejects a
subgroup call in non-uniform control flow, and the kernel's
`if ( instanceIndex >= count ) { return; }` guard makes everything after it
non-uniform. `webgpu_compute_reduce` calls a barrier first for the same
reason.

`BarrierNode.setup()` (`src/nodes/gpgpu/BarrierNode.js:37`) sets the
builder's `allowEarlyReturns` and `allowGlobalVariables` to `false`, and the
port now does the same. A compute kernel with any barrier:

- has no bounds check and no count uniform; and
- declares its vars inside `main` under `// local vars`, as
  `var nodeVarN : T;`, instead of as module `var<private>`s.

This brings the existing `workgroupBarrier`/`storageBarrier` kernels closer
to three, and no earlier gate changed.

As in three, the dispatch is still `ceil( count / workgroupSize )`
workgroups, so a barrier kernel whose count is not a multiple of its
workgroup size runs the tail invocations, and they index past `count`. The
kernel must guard its own accesses, e.g. `If( instanceIndex < count )`
around the stores after the barrier. `barrier_runs_the_tail` in
`tests/renderer_compute_subgroups.rs` pins this: 100 invocations in
workgroups of 64 run 128 times, and the guarded stores stay in range.

`textureBarrier()` is `barrier( 'texture' )` and is gated by its own probe.

### 84.7 The storage rows

- **`storageElement( storage, index )`** is `StorageArray::element`, which
  is what three's `.element()` builds.
- **`atomicFunc( method, pointer, value )`** is the general constructor the
  `atomicAdd` family already used. It was private before as
  `atomic_function`; now it is public under three's name.
- **`storageTexture3D( texture )`** is the existing `storage_texture_3d`,
  now gated through a `textureStore` probe. It has the one-argument form
  only, like `storage_texture`; the coordinate and value are
  `texture_store`'s.
- **`attributeArray( count, type )`** is `instancedArray` over a plain
  `StorageBufferAttribute`. A kernel sees the same storage buffer. The
  difference is `toAttribute()`, which steps once per vertex: the
  `InstanceBuffer` now carries `per_vertex`, and `vertex_buffers()` gives it
  `VertexStepMode::Vertex`. The stride is the padded storage stride, which
  is 16 for a `vec3`.

  `attribute_array_steps_per_vertex` checks the fragment body against
  three's and the step mode against an `instancedArray` twin. The attribute's
  `@location` is still the port's first-use order (§8): it is 0, where three
  puts it at 1 after `position`.

## 85. `SpecularHelpers.js`, `RNoise.js` and `ImportanceSampledEnvironment`

### 85.1 What three does

These three files are shared by the SSR-denoise stack
(`webgpu_postprocessing_ssr_denoise`): `SSRNode`'s stochastic mode,
`RecurrentDenoiseNode` and the environment fallback for rays that leave the
screen.

- `examples/jsm/tsl/utils/SpecularHelpers.js` exports two constants and a set
  of microfacet `Fn`s:
  - `ENV_RAY_LENGTH` (1e4) is the ray length SSR writes for an environment
    miss. `ENV_RAY_LENGTH_THRESHOLD` (1e3) is the test that separates misses
    from hits.
  - Five `Fn`s have a layout and become real WGSL functions:
    `SampleGGXVNDF` (bounded-VNDF GGX sampling, spherical-cap form),
    `getSpecularDominantFactor`, `equirectUvToDir`, `equirectDirPdf` and
    `misPowerHeuristic`.
  - The rest are plain `Fn`s whose bodies, `toVar()`s included, inline at
    every call: `D_GTR`, `SmithG`, `GeometryTerm`, `GGXVNDFPdf`, `F_Schlick`
    and `ggxReflectionSample`. The last returns a `struct()` of `reflectDir`,
    `sampleWeight`, `pdf`, `NdotV`, `alpha` and `f0`.
- `examples/jsm/tsl/utils/RNoise.js` exports `bindAnalyticNoise( resolution,
  seed )`. It returns a plain `Fn( [ uv, sampleIndex ] )` giving four
  independent R² dimensions: continuous over pixels for index 0, and
  tile-shifted into a 32×32 period for every other index.
- `examples/jsm/tsl/display/ImportanceSampledEnvironment.js` has two classes:
  - `EnvMapCDFGenerator` works on the CPU. `preprocessEnvMap()` clones the
    equirect map as RGBA half floats (float data converted as is, 8-bit data
    divided by 255, a `flipY` map's rows reversed). `updateFrom()` weights
    every texel by its Rec. 709 luminance alone; there is no `sin θ` term.
    It builds row and column CDFs in `Float32Array`s and inverts them by
    binary search into two `RedFormat` `HalfFloatType` `DataTexture`s with
    linear filtering, clamped on both axes:
    - the `height × 1` marginal table;
    - the `width × height` conditional table.

    The map itself repeats in `s` and is clamped in `t`.
  - `ImportanceSampledEnvironment` owns a generator and the `totalSum`,
    `size` and `intensity` uniforms. Its lookups are `sampleReflect`,
    `sampleEnvironmentBRDF` and `sampleEnvironmentMIS`. The MIS lookup
    combines the BRDF ray with a CDF-drawn direction under the power
    heuristic, inside `If( alpha > 0.01 )` and `If( envNdotL > 0.001 )`.
    Every map read is `texture( map, uv ).level( 0 )`. The `DataTexture` is
    `NearestFilter`, so that read is a `textureLoad` at `u32( 0.0 )`.

### 85.2 The port

- `crate::nodes::tsl` holds the helpers under snake_case names (e.g.
  `d_gtr`, `ggx_reflection_sample`, `mis_power_heuristic`), plus
  `ggx_reflection_struct()` for reading the sample's members. Each keeps
  three's layout or no-layout shape.
- RNoise is `bind_analytic_noise( resolution, seed )`, which returns an
  `impl Fn( uv, sample_index ) -> NodeRef`.
- `crate::nodes::display` holds `EnvMapCdfGenerator`,
  `ImportanceSampledEnvironment` and `EnvironmentLobe`, the struct three
  passes the BRDF and MIS lookups. `intensity()` is a `SettableValue`.

**The WGSL gates.** No page isolates these files, so
`tools/dump-pages/specular_helpers.html` builds six `convertToTexture()`
quads over an 8×4 float equirect. All the tests are in
`tests/nodes_display_wgsl.rs`:

- `m01`: `specular_ggx_reflection_sample` and `specular_sample_ggx_vndf`.
- `m03`: `specular_helpers`, plus function gates for `equirectUvToDir`,
  `equirectDirPdf`, `misPowerHeuristic` and `getSpecularDominantFactor`.
- `m04`: `analytic_noise`.
- `m05`, `m06` and `m08`: `env_sample_reflect`, `env_sample_brdf` and
  `env_sample_mis`, plus that module's `equirectDirPdf` and
  `misPowerHeuristic` functions.

The MIS path passes the `vec2` CDF UV to `equirectUV()`, and then uses the
`vec2` result as a direction. The port keeps both, so its
`vec3<f32>( nodeVar34, 0.0 ).z` and `vec3<f32>( nodeVar35, 0.0 )` widenings
are three's `vec3<f32>( nodeConst3, 0.0 ).z` and
`vec3<f32>( nodeConst4, 0.0 )`. Inside the two `If`s, three declares these
shared temporaries as `let nodeConstN`, while the port assigns module
`nodeVarN`s. The values and the fingerprint are the same.

**The CPU tables.** The module's unit tests check the tables for a 4×2
image against hand-computed values from three's arithmetic. They cover:

- the plain case;
- a `flipY` map;
- a second same-size update.

**Two gaps closed on the way.**

- `texture_level` on a `NearestFilter` 2D map used to emit a sampler-less
  `textureSampleLevel`. It now takes three's `generateTextureLod()` path: a
  `textureLoad` at `u32( level )` against a cached
  `textureDimensions( t, u32( level ) )`.
- `Texture::data_r16float` adds the `RedFormat` `HalfFloatType`
  `DataTexture` the tables use.

**Differences.**

- *Texture identity.* Three's `updateFrom()` makes new textures and points
  the existing nodes at them (`node.value = texture`). A texture node here
  holds its `Texture` and has no `value` to reassign. So a later
  `update_from` with an environment of the same size writes into the
  textures already bound. One of a different size allocates new textures,
  which only graphs built after it read, because the renderer cannot resize
  a texture in place.
- *Dispose.* `dispose()` drops the handles. A texture's GPU copy goes with
  its last handle.
- *Missing environment.* Building a lookup before `update_from` panics.
- *The struct `toVar()`.* The dump page calls `ggxReflectionSample( … )
  .toVar()`, and three copies the struct into a second var
  (`nodeVar50 = nodeVar49`) before reading members. The port reads them off
  the struct var `ggx_reflection_sample` builds, because a struct-typed
  `to_var` was not supported when this landed (§65.3 has since added it).
  The fingerprint is the same.

## 86. `SharpenNode` (`webgpu_postprocessing_ssr_denoise`)

### 86.1 What three does

`sharpen( node, sharpness = 0.2, denoise = false )` is a `SharpenNode` over
`convertToTexture( node )`. It is a plain `Node` with
`updateBeforeType = FRAME`, not a `TempNode`. It owns one half-float target
with no depth buffer, and its texture node is
`passTexture( this, target.texture )`. `updateBefore()` sizes the target to
the drawing buffer, then draws one quad, `Sharpen_RCAS`, into it with the
renderer's state reset around the draw.

The quad is AMD FidelityFX FSR 1's RCAS, as one inline `Fn()` with no layout:

- **The cross.** It finds the integer texel
  `ivec2( int( floor( uv · textureSize ) ) )` and `textureLoad`s it and its
  four edge neighbours.
- **The lobe.** It is negative, `max( -0.1875, min( max( lobeRGB ), 0 ) )`.
  The limiters are `min( ring, centre ) / ( 4 · max( ring ) )` and
  `( 1 - max( ring, centre ) ) / ( 4 · min( ring ) - 4 )`, so the result
  cannot leave the range of the ring and the centre. The lobe is then scaled
  by `con = exp2( -sharpness )`, so `sharpness` is in stops. 0 is the
  strongest setting, and each unit halves it. Three's doc comment says that
  2 is "no sharpening", but 2 is a quarter of the strength of 0.
- **Denoise.** `nzFactor` is `1 - 0.5 · saturate( |ring luma mean - centre
  luma| / luma range )`. `denoise.equal( true ).select( lobe · nzFactor,
  lobe )` applies it. The flag is `nodeObject( false )`, a constant, so the
  shader branches on `false == true`.
- **The resolve.** It is `( lobe · Σ ring + centre ) / ( 4 · lobe + 1 )`,
  and the centre's alpha is kept.

A number for `sharpness` is `nodeObject( 0.2 )`, a constant. The dump folds
it into the shader as `const nodeConst1 = exp2( ( - 0.2 ) )`, so a page that
passes a number has no uniform for it.

### 86.2 The port

`nodes::display::sharpen( node, sharpness, denoise )` wraps `node` in
`convert_to_texture` and keeps that `RttNode` alive in the node's state.
`SharpenNode::new( &Texture, sharpness, denoise )` is the constructor over a
texture already in hand, which is the case where three's `convertToTexture()`
passes a pass texture through. `sharpness` is `impl Into<NodeRef>`, which is
three's `(number|Node<float>)`. A Rust number is a constant, as in three. A
`uniform_settable` node is a value written between frames.
`tests/sharpen_frames.rs` drives it that way. `denoise` is a `bool`, which is
the constant three makes of it. `SharpenState` implements `NodeUpdate` and is
registered as the updater of the target's texture, as `TraaState` is (§63).
`set_size` is there, though `update_before` resizes every frame as three
does.

No graded page reaches it yet. `webgpu_postprocessing_ssr_denoise` calls it
once, as `sharpen( traa( … ), 0 )`, behind SSR, a denoiser and TRAA.
`tools/dump-pages/sharpen.html` isolates both variants:
`sharpen( scenePass, 0.2 )`, then `sharpen( a, 0.5, true )` over the `RTT` that
three's `convertToTexture()` makes of the first. The dump's `m03` and `m06`
are the fixtures of `sharpen_rcas_matches_three` and
`sharpen_rcas_denoise_matches_three`.

The port's WGSL is three's line for line, with two cosmetic differences:

- Three's `toConst()`s join the `Fn`'s stack where they are made. So
  `rcas()` lists them in a `block` in the JS order, which declares `con`
  second, `RCAS_LIMIT` after the ring's min and max, and so on. Without the
  block, the port would declare each one at its first read, inside the
  `select`'s two arms, and the centre tap would be read three times.
- Three declares the two all-constant values, `exp2( -0.2 )` and `0.1875`,
  as `const`. The port declares them as `let`. The five lumas are `nodeVar`s
  where three has `let nodeConst`s, which is the usual single-assignment
  difference (§8).

`tests/sharpen_frames.rs` sharpens a soft grey edge read straight to the
canvas. At sharpness 30 the output is the input. At 0 the foot of the edge
darkens and its shoulder lightens, and the flat regions do not move. At 1
the edge moves less in total than at 0. With `denoise`, no pixel moves
further than without it. After a resize the target follows the drawing
buffer.

## 87. `TemporalReprojectNode` (`webgpu_postprocessing_ssr_denoise`)

### 87.1 What three does

`temporalReproject( beauty, depth, normal, velocity, camera, options )` is the
temporal stage of `webgpu_postprocessing_ssr_denoise`'s denoiser. It is a
`Node` with `updateBeforeType = FRAME`, and its texture node is
`passTexture( this, resolve.texture )`. The options are `mode` (`'diffuse'`
or `'specular'`), `accumulate` (default `false`) and `hitPointReprojection`
(default `mode === 'specular'`). The uniforms are `maxFrames` (32),
`hitPointReprojection`, `clampIntensity` (1) and `flickerSuppression` (1).

- **Targets.** There are two half-float targets. The history also carries a
  `DepthTexture`, which becomes the previous frame's depth after a copy. The
  resolve is what the node outputs. A clone of the normal texture holds the
  previous frame's normals.
- **`updateBefore()`.** It rolls the current camera matrices into the
  previous ones and reads the camera. On a size change it resizes the
  targets, re-clones the normal and draws the seed quad (the beauty, clamped
  at zero) into the history. It renders the resolve quad and, with
  `accumulate`, copies the resolve into the history. Last, it copies the
  scene's depth and normal into the previous ones.
- **The history binding.** One `texture()` node reads the history. Its value
  is the internal history or, with `accumulate: false`, the texture given to
  `setHistoryTexture()` (on the page, the denoiser's output). On the frame
  after a resize, the external history is stale, so the freshly seeded
  internal one is bound for that frame (`_syncHistoryTextureBinding`).
- **The resolve.**
  - It discards the background (depth ≥ 1).
  - It reprojects along the velocity attachment with a 4-tap bilinear fetch.
    Each tap is weighted by how close the previous frame's reconstructed
    position lies to the current surface's plane, and how well the previous
    normal agrees.
  - It clips the history to the YCoCg mean ± γσ of the 3×3 neighbourhood.
    γ widens with stillness, and the samples are compressed by luminance
    first.
  - It lowers the confidence for reprojection stretch, clip distance and
    motion.
  - It writes the history colour with `1 / frameCount` in alpha. That alpha
    is the weight the downstream accumulating pass gives the current frame.
  - In `'specular'` mode, a Welford pass over the beauty's alpha (the SSR ray
    length) adds a second history at the reflection's parallax hit point,
    blended over the surface one by edge, curvature and environment
    probability.
- **The view offset.** `setup()` claims `renderPipelineState.viewOffsetOwner`
  without jittering: before the pipeline it hands the camera's projection to
  `velocity.setProjectionMatrix()`, and after it clears it.

### 87.2 The port

`nodes::display::temporal_reproject` builds the same graph.

**Gates.** The dump page `tools/dump-pages/temporal_reproject.html` builds
two nodes over one scene pass with an `output`, packed `normal` and
`velocity` MRT:

- `convertToTexture( temporalReproject( … ) )` with the defaults;
- the page's configuration, `{ mode: 'specular', accumulate: false }`, with
  `setHistoryTexture()` given the first node.

`tests/nodes_display_wgsl.rs` gates three of the modules:

- `temporal_reproject_seed`: the seed quad (`m03`);
- `temporal_reproject_resolve`: the diffuse resolve (`m05`);
- `temporal_reproject_resolve_specular`: the specular resolve (`m09`). It is
  structurally different from the diffuse one, so it is gated too;
- `temporal_reproject_layout_fns`: the four `Fn`s with layouts,
  `beautyTexelFromScreen`, `velocityToUVOffset`, `clipToAABB` and
  `projectWorldToUV`.

The other module-level `Fn`s inline in three, and each is an
`#[inline(never)]` helper here. In the diffuse resolve, the neighbourhood is
only read, so three emits it where it is first read; in the specular one,
`stdDevRayLength` is assigned, so it is a variable declared up front. The
port does the same (`to_var_intent` in specular mode only).

Three's `originalHistoryColor = vec3( historyColor.rgb )` is the same node as
`historyColor.rgb`. The clip-distance confidence therefore reads the colour
after it is pulled towards the clipped one, and so does the port.

`tests/temporal_reproject_frames.rs` runs `traa_frames`'s white box on the
GPU and checks the following:

- **The first frame is the beauty.** It has no usable previous depth, so
  every tap is rejected. The alpha is `1 / 2`.
- **The history ages with `accumulate`.** The box's alpha falls as
  `1 / (n + 1)` over eight frames, while its colour, the inside and the
  outside stay as they were.
- **A resize restarts the history.**
- **An all-black external history (`accumulate: false`).** It is replaced
  by the seeded internal one on the first frame and after a resize. On the
  second frame it is accepted across the box, where it is pulled halfway to
  `1 / 11` (the beauty, compressed by the neighbourhood's scale and
  decompressed by the history's), and the background stays black.

**Differences:**

- **The history binding.** A texture node here binds its texture when the
  graph is built. So `set_history_texture()` builds a second resolve quad
  over the external texture, and `update_before()` picks between the two
  quads where three swaps the node's value.
- **The previous depth.** It is the history target's `DepthTexture` from the
  start, as in `traa.rs`. Three starts from a 1×1 placeholder and repoints
  the uniform after the first copy. Either way, the first frame reads an
  unusable depth and falls back to the beauty.
- **The seed draw.** The seed quad is drawn into the history with its
  depth attached, so it clears that depth. The copy at the end of the same
  `update_before()` overwrites it.
- **The previous normal.** It is a render target of the normal's format, so
  it can be allocated and copied into, and it is resized on every restart.
- **The copies' guard.** The copies run when the normal attachment matches
  the drawing buffer. Three's guard is that the depth has an image; on its
  pages, the two coincide.
- **The view-offset hooks.** As with TRAA, `TemporalReprojectNode::attach(
  &mut RenderPipeline )` installs them behind `claim_view_offset()`.
  `_needsPostProcessingSync` has no counterpart, because the hooks exist
  before the first frame.
- **`dispose()`.** It drops the three targets' GPU textures and returns them
  to 1×1, so a node rendered again starts a fresh history.
- **`ENV_RAY_LENGTH` and `ENV_RAY_LENGTH_THRESHOLD`.** `SpecularHelpers.js`'s
  constants are private `const`s in the module until the `specular-helpers`
  branch lands them in `nodes::tsl`.
- **New TSL functions.** `texture_load_transformed` and
  `depth_texture_load_transformed` are three's `textureLoad( texture( map ),
  coord )`, whose coordinate goes through the map's uv transform. The taps
  read the history, previous depth and previous normal that way.

**Not ported:**

- an orthographic camera;
- a logarithmic or reversed depth buffer;
- a beauty that is an arbitrary node (three's `convertToTexture()`): pass a
  texture;
- a `RecurrentDenoiseNode` as the history: pass its texture.

## 88. `RecurrentDenoiseNode` (`webgpu_postprocessing_ssr_denoise`)

### 88.1 What three does

`recurrentDenoise( inputTexture, camera, options )` is a plain `Node` with
`updateBeforeType = FRAME`. It owns one half-float target with no depth
buffer, and its texture node is `passTexture( this, target.texture )`.
`updateBefore()` sizes the target to the drawing buffer and remembers
whether that changed it. It copies the camera's projection, its inverse,
`matrixWorldInverse` and `fov`, and sets `_noiseIndex` to the frame id.
When the input is a pass texture it asks for that pass first
(`frame.updateBeforeNode( textureNode.passNode )`), because the quad is
drawn here and not through the pipeline's output graph. A restart inits
and clears the target. Then one quad, `RecurrentDenoise`, is drawn with the
renderer's state reset around it.

The options are `depth`, `normal` (packed, unpacked by the node),
`metalRoughness` (x metalness, y roughness), `diffuse`, `raw`, `mode`
(`'diffuse'` or `'specular'`) and `accumulate`. `alphaSource`
(`'raylength'`, `'ao'` or `'none'`) is a plain property that `setup()`
reads, so it is compiled into the shader.

The fragment is `denoiseFn( uv() )`, an inline `Fn` that discards the
background (`depth >= 1`) and runs `runDenoise` otherwise:

- **The centre.** It reads the view and world normals, the input texel,
  the view position, the roughness and metalness, and the raw texel.
  `frameNum = 1 / texel.a` gives
  `aggressivity = 1 - getTemporalVarianceFactor( frameNum, 1 - strength )`.
- **Neighbourhood stats.** `getNeighborhoodStats` is a layouted `Fn` local
  to `setup()`. Over the raw texel and its four axis neighbours it takes
  an inverse-length-weighted mean ray length, where an environment miss
  counts as 0.25 and sets a flag. When `adaptiveTrust > 0` it also keeps a
  running luma mean and deviation. `'raylength'` calls it unconditionally.
  The other sources call it only when `adaptiveTrust > 0`, for the luma
  terms.
- **The radius.** `radius · 0.1` is scaled by ray length, view depth and
  `sqrt( roughness )` (`'specular'`), or by AO² and view depth
  (`'diffuse'`). It then closes toward 0.001 of itself as `aggressivity`
  rises.
- **The kernel frame.** `'specular'` spans the plane across the reflection
  of the specular dominant direction, with the tangent skewed by roughness
  at grazing angles. `'diffuse'` spans the tangent plane, from
  `normalize( cross( up, n ) )`.
- **The loop.** There are eight taps on a golden-angle Vogel disk, rotated
  per pixel by the analytic R² noise (`bindAnalyticNoise( resolution, 83 )`
  at `_noiseIndex`). Each tap is placed in view space and projected back to
  screen space, then mirrored into the frame. Its weight is
  `exp( -( kernelDiff · aggressivity + planeDistance · depthScale ) )`
  times `lobeNormalWeight`. `kernelDiff` sums four terms:
  - luma, always;
  - albedo, `diffuseColorDistance` scaled by metalness, only when
    `diffuse` is bound;
  - alpha, which is the AO ratio, or the hit-distance-factor difference
    with environment misses accepted when the neighbourhood has one;
  - roughness, in `'specular'` mode.

  After each tap, `radiusShrink` and `polarBias` feed back into the next.
  In the first five frames the weight leans toward dark taps, against
  fireflies. With `smoothDisocclusions`, a neighbour that is further along
  than the centre also pulls its frame count.
- **The resolve.** The colours are normalised. With `accumulate`, the frame
  weight `a` goes to alpha, and the colour is
  `karisTemporalBlend( denoised, denoisedRaw, a, … )`, an inverse-luminance
  blend whose flicker weighting is backed off where the neighbourhood is
  calm. A missing `raw` uses `mix()` instead. Without `accumulate`, the
  input's alpha passes through.

Thirteen module-level `Fn`s carry the maths. Twelve have layouts. `mapAo`,
which is `pow( x, 0.1 )`, has none and inlines.

### 88.2 The port

`nodes::display::recurrent_denoise( &Texture, camera, RecurrentDenoiseOptions )`
takes the input as a texture, which is what three's `toTextureNode()` reads
it through. The G-buffer options are `SampleFn`s (§65), which is three's
`node.sample( uv )`. `depth` is a `DepthTexture`, and `raw` is a `Texture`.
`set_alpha_source` rebuilds the quad material, as `SsrNode`'s
`set_blur_quality` does. The thirteen public uniforms are `SettableValue`s
with three's defaults. `smooth_disocclusions` is a bool uniform.
`RecurrentDenoiseState` implements `NodeUpdate` and is registered as the
updater of its target's texture. The input's pass is found in the frame's
texture-update registry (§57) and run through `update_before_node`, as
`SsrNode` does. Each layouted `Fn` is an `#[inline(never)]` helper cached in
a `thread_local`. The exception is `getNeighborhoodStats`, which closes over
the raw texture, the resolution and `alphaSource`, so each material builds
its own.

`tools/dump-pages/recurrent_denoise.html` builds a scene pass with the
page's MRT: `diffuseColor` carries metalness in alpha, and the packed normal
carries roughness. Over it runs a diffuse denoiser with `alphaSource = 'ao'`,
and then, as the output node, the page's specular configuration with
`alphaSource = 'raylength'` and `accumulate`, reading the first. The dump's
`m09` (diffuse) and `m05` (specular) are the fixtures of the gates:

- `recurrent_denoise_diffuse_matches_three` and
  `recurrent_denoise_specular_matches_three` gate the two bodies.
- Function gates cover `getNeighborhoodStats` in both of its variants,
  `karisTemporalBlend`, `lobeNormalFalloff`, `vogelDisk`,
  `diffuseColorDistance`, `computeHitDistFactor` and
  `getSpecularDominantDirection`.

Two details of the dump page differ from the brief:

- **`raw` is bound on the diffuse node.** In r187 a missing `raw` always
  throws, because `getNeighborhoodStats` is built for every `alphaSource`
  and calls `texture( null )`. So the page passes the scene colour as
  `raw`.
- **The specular node reads the diffuse node directly**, as the real page
  reads its temporal reprojection, so there is no `convertToTexture()`
  between them.

Like three, the port declares the ray-length sums of `getNeighborhoodStats`
only when they are read.

What differs from three:

- **A missing `raw`.** Three throws, as above. The port reads the input
  texture in its place, which is the fallback the source's own comment
  describes, and keeps three's `mix()` branch for the temporal blend.
- **`contextNode`.** `material.contextNode = context(
  builder.getSharedContext() )` is not ported. The quad material is built in
  the constructor, as `SharpenNode`'s is (§86).
- **`dispose()`** consumes the node. The texture registry holds it weakly,
  so the target's GPU texture goes with its last handle.
- **The camera** is a `PerspectiveCamera`, the only kind three copies a
  `fov` from.

One behaviour of three's is kept and worth knowing. In `'diffuse'` mode, a
view normal exactly along the view axis makes `normalize( cross( up, n ) )`
the normalisation of a zero vector. The `length < 1e-6` fallback does not
catch that result, so every tap lands off the surface and weighs nothing,
and the pixel passes through unfiltered.

`tests/recurrent_denoise_frames.rs` renders a box turned off the view axis.
Its unlit grey is modulated by ±10 % of a hash of the pixel and a
per-frame seed. The denoiser reads the beauty as `raw`, and its input is a
history texture that the test refills from the node's output after every
frame. The test advances the alpha from `1 / n` to `1 / ( n + 1 )`, which
is what `TemporalReprojectNode` does with a still camera. The test checks
the following:

- One frame cuts the face's variance to under a quarter of the input's
  (24.2 to 4.1) and keeps its mean within three levels.
- The silhouette stays within two pixels.
- Over thirteen frames of fresh noise the variance keeps dropping
  (4.1, 1.1, 0.6, 0.35), and no texel is NaN.
- A resize restarts the target at the new size.

## 89. `webgpu_postprocessing_ssr_denoise`, the denoised SSR chain

### 89.1 What three does

The page draws the Warkarma dungeon, lit by a shadowed sun and the quarry
HDR (background, environment, and the SSR's fallback for rays that leave the
screen). `scenePass` writes a four-attachment MRT: `output`, `diffuseColor`
as `vec4( diffuseColor.rgb, materialMetalness )`, `normal` as
`vec4( packNormalToRGB( normalView ).rgb, materialRoughness )`, and
`velocity`. The two packed attachments are 8-bit. The five nodes of §85-§88
and §65.3 then feed each other:

- **`ssr()`**, stochastic, with `diffuse`, the HDR as `environment`,
  importance sampling off and the ray-length alpha. It reads the depth, the
  unpacked normal and `metalRoughness` from the two alphas (§65.3).
- **`temporalReproject()`** in `'specular'` mode, without `accumulate`,
  reprojects the history onto the SSR's frame (§87).
- **`recurrentDenoise()`** in `'specular'` mode with `accumulate`,
  `alphaSource = 'raylength'` and the raw SSR as `raw`, filters the
  reprojection (§88).
- **The history loop.** `ssrNode.setHistory( denoiseNode, velocity )` and
  `temporalReprojectNode.historyTexture = denoiseNode` close it: the
  denoiser's output is the next frame's reprojection history and the SSR's
  multi-bounce input. Every node of the loop is a frame-level
  `updateBefore`, scheduled by the one that reads it, so a frame runs SSR,
  then the reprojection, then the denoiser, which is read by the output.
- **The output.** `vec4( denoise.rgb, ssr.a.greaterThan( 0 ).toVar() )` is
  added to the beauty, and `applyPostProcessing()` runs
  `sharpen( traa( applyGrading( source ), depth, velocity, camera ), 0 )`.
  `applyGrading` is AgX through `renderOutput()`, contrast about mid-grey,
  `saturation()` and gamma. TRAA's setup runs before the reprojection's, so
  TRAA owns the camera's view offset.

**The lighting patch.** The page replaces
`PhysicalLightingModel.prototype.indirectSpecular` with a wrapper that sets
`builder.context.radiance = vec3( 0 )` and, on a clearcoat model,
`clearcoatRadiance.assign( vec3( 0 ) )`, then calls the original. The
environment still supplies the diffuse irradiance; the specular comes from
SSR alone. `EnvironmentNode` still samples the radiance, which is dead code
in the dump.

### 89.2 The port

`examples/webgpu_postprocessing_ssr_denoise.rs` follows `init()` in order.
The MRT's two per-material members are deferred (§23) and read
`material_metalness_value()` / `material_roughness_value()`, which are new.
They return the node `MaterialNode.setup()` builds for the material being
set up (the uniform times the map's channel), installed once per setup, so
the material's own `Metalness` / `Roughness` and the MRT share one map
read. The node is wrapped in an empty `context()`: three's `MaterialNode` is
a `ReferenceNode`, counted at every read but never a var, so three spells
`object.nodeUniform5 * nodeVar1.z` out in `Metalness`, in
`DiffuseContribution` and in the MRT, over the one texture var.

The lighting patch is `MeshBasicNodeMaterial::environment_specular`, true by
default. `Physical::indirect_specular` reads it: false puts the constant in
place of `radiance` in the specular term, assigns the clearcoat radiance
zero on a clearcoat model, and skips the `radiance` zero-init when there is
no environment (the var is then never read). It is a program input. The
page's glTF callback sets it on every material it touches, which scopes
three's prototype-wide patch to the scene's materials.

The chain is wired as on the page. TRAA's beauty is a texture in the port,
so `convert_to_texture( applyGrading( … ) )` is explicit. `traa_node.attach`
runs before `temporal_reproject_node.attach`, so the reprojection's
view-offset hooks stand down and its velocity reads TRAA's jitter.

Three fixes the chain needed:

- **The denoiser's target is allocated before its input's pass runs.** On
  this page that pass reads the target as its history. Three's
  `Textures.updateTexture()` allocates a render-target texture the first
  time a binding reads it; `RecurrentDenoiseState` now calls
  `init_render_target` on a restart, before scheduling the input. The
  clear stays where three has it.
- **A struct-typed `VarIntent` declares its struct.** The reprojection's
  specular neighbourhood is a struct, and was declared `var nodeVarN :
  void`.
- **`saturation()` shares one `.rgb`.** Three's swizzle getter caches its
  `SplitNode`, which is no `TempNode`, so in the grading pass the swizzle is
  counted twice and the contrast expression it reads is spelled out at both
  reads. The port's `swizzle()` collapses a whole-vector swizzle into its
  node, which would be counted twice and hoisted; `saturation()` now builds
  a non-collapsing swizzle, and the builder drops its suffix on generation,
  as `SplitNode.generate()` drops an unnecessary one.

The gates (`tests/nodes_display_wgsl.rs`, fixtures
`webgpu_postprocessing_ssr_denoise_m*.wgsl`):

- `ssr_denoise_page_floor_matches_three` (`m14`, `Floor_Stone`): the
  `Roughness` statement, the metallic/dielectric mix and the MRT tail, plus
  the exact `Metalness` and `DiffuseContribution` lines. The rest of the
  body carries two §8 differences of every physical material with an
  environment, so it is not compared: the doubled accumulator zeros (issue
  #281), and a separate single/multi-scattering block for the irradiance's
  indirect diffuse.
- `ssr_denoise_page_ssr_matches_three` (`m20`),
  `ssr_denoise_page_denoise_matches_three` (`m22`),
  `ssr_denoise_page_grading_matches_three` (`m24`) and
  `ssr_denoise_page_sharpen_matches_three` (`m29`, sharpness 0): the
  fragment bodies.

The TRAA resolve and the RTT copy are the shaders of
`webgpu_postprocessing_traa_m05` and `webgpu_postprocessing_lensflare_m24`;
the reprojection's resolve is gated by
`temporal_reproject_resolve_specular_matches_three`.

What is gated off or not ported:

- `directionalLight.shadow.autoUpdate = false`: the shadow map is redrawn
  every frame, to the same result.
- The page's first TRAA/sharpen pair, which `updateOutputNode()` replaces
  before it renders, is built once. The model and HDR load synchronously.
- The GUI, the compare modes and the outputs other than `Combined`.
- The UV transforms are one per texture, where three has one per map slot,
  so uniform names differ.

`tests/ssr_denoise_frames.rs` runs the whole chain at 64×64 over a white
unlit box on a rough metal floor with the patched lighting, so the only
light on the floor is the box's reflection. The first frame is finite in
the SSR and denoise targets, the mirror image is lit and the far floor dark.
Over sixteen frames the reflection holds still (centroid within a pixel,
the lit count within 10 %, the mean within a dozen levels) while the
denoised floor's per-pixel variance over a window of four frames falls
below half its first value. A resize restarts the targets at the new size.
## 90. `TAAUNode` (`webgpu_upscaling_taau`)

### 90.1 What three does

`taau( beauty, depth, velocity, camera )` is TRAA's upsampling sibling. It is
a `TempNode` with `updateBeforeType = FRAME`, and its inputs come from a
scene pass drawn at a fraction of the canvas (the page uses
`setResolutionScale( 0.5 )`). Its output is always the drawing buffer's size.

- **Targets.** The history is a half-float target with two attachments,
  `TAAUNode.history.color` and `TAAUNode.history.lock`. The resolve target
  has one. A third, input-sized target exists only for its `DepthTexture`,
  the previous frame's depth.
- **Jitter.** The same 32 Halton (2, 3) offsets as TRAA, minus 0.5, through
  `camera.setViewOffset()` at the *input* size, behind the pipeline's
  `viewOffsetOwner`. The callbacks are registered from `setup()`, which runs
  inside the first `renderPipeline.render()`, after that frame's before
  callbacks. So the first frame is unjittered, but its after callback runs
  and advances the index to 1.
- **`updateBefore()`.** It rolls the previous camera matrices, writes this
  frame's, and on a size change seeds the history with `TAAU.seed`: the
  beauty sampled bilinearly at output UVs into colour, and 0 into lock. It
  renders `TAAU.resolve` into the resolve target, copies that into the
  history's colour, and copies the scene depth into the previous-depth
  target.
- **The resolve.** Each output pixel finds its closest input texel,
  `round( pIn - ( 0.5 + jitter ) )`. It reconstructs the current frame from
  the 3×3 texels around it with `exp( d² · -2.29 )` weights (a Gaussian fit
  to Blackman-Harris) and gathers their mean and variance on the way. It
  reads the velocity at the closest-depth texel of the 3×3 depth
  neighbourhood and reprojects the history along it. The history is
  disoccluded when the reprojected previous depth is more than
  `depthThreshold` behind, except on an edge. It is clipped to the mean ±
  γσ, with γ narrowing from 1 to 0.5 as motion grows. A *lock* keeps
  thin, high-contrast features unclipped. It is the larger of a
  `smoothstep` thin-feature term, zeroed off-screen or where the depth
  changed, and the history lock times 0.5 (0 on a disocclusion). The blend
  weight is 2.5% plus a motion term, or 1 with no valid history, through
  TRAA's `flickerReduction`.

Both materials write `outputStruct( color, lock )`. Into the
one-attachment resolve target the lock output goes nowhere, so the history
lock is only ever the seed's 0, and `lockNode.r` reads 0. On the first frame
the previous depth is unwritten (0) and the previous matrices are the
identity, so the background is disoccluded and takes the reconstruction,
and the model mostly keeps the bilinear seed. That is the frame the e2e
harness grades.

### 90.2 The port

`nodes::display::taau` builds the same graph, and `TaauState` implements
`NodeUpdate` as the updater of the resolve texture, as `TraaState` does
(§63). `TaauNode::attach( &mut RenderPipeline )` installs the jitter hooks
behind `RenderPipeline::claim_view_offset()`. The before hook skips its
first call, so the first frame is three's unjittered one. The materials
write the same two outputs into the same targets: wgpu accepts a fragment
stage with an output that has no attachment, and the dropped lock is what
three renders. `update_before()` follows three's order, after asking for the
scene pass first as TRAA does.

**`TAAUtils.js`.** The helpers TRAA and TAAU share, `sampleCurrentDepth`,
`samplePreviousDepth`, `clipAABB`, `flickerReduction` and the Halton
offsets, now live in `src/nodes/display/taa_utils.rs`, a crate-private
module both nodes import. TRAA's gates passed unchanged after the move.

**The gates** (`tests/nodes_display_wgsl.rs`) are against three's dump of the
page: `taau_seed_matches_three` (`m36`), `taau_resolve_matches_three`
(`m38`, the whole body), and `taau_clip_aabb_matches_three` and
`taau_flicker_reduction_matches_three`, which hold the resolve's two layout
functions to three's. The page's RCAS quad (`m40`) is byte-identical to the
existing `sharpen_rcas` fixture (§86), so it is not gated twice. The
remaining differences are cosmetic:

- Three's `toConst()`s print as `let nodeConstN`. The port prints the same
  values as `nodeVarN` assignments, the usual single-assignment difference
  (§8).
- Three casts the closest tap to `vec2<i32>` once, as `nodeConst3`. The port
  writes `vec2<i32>( nodeVar5 )` at each of the nine taps. The input size is
  a `to_const` placed after the four accumulators, so `textureDimensions`
  appears twice, as in three, and not at every use.

**The page.** `examples/webgpu_upscaling_taau.rs` passes
`sharpen( taauNode.getTextureNode(), 0.2 )` as a
`SharpenNode::new( &taau.texture(), float( 0.2 ), false )`. Three's 0.2 is
a number, and so a constant in the shader, and `sharpen()` would put an
`RTTNode` around a texture node that three's `convertToTexture()` passes
through. Three replaces `scene` after `renderer.init()`, and the model's
load callback adds it to the new scene. The port builds only that scene.

**Over frames,** `tests/taau_frames.rs` draws a white box at half of a
48×48 canvas:

- The output is canvas-sized while the pass is half-size.
- The first frame matches a plain bilinear resolve of the same pass, except
  for at most 16 pixels within 3 px of the silhouette.
- A static scene converges, and its blended pixels stay on the silhouette.
- A box that moves leaves no ghost in the region it vacated.

Not ported: orthographic cameras, logarithmic and reversed depth, an
`RTTNode` beauty and a velocity other than the global one.
## 91. `FSR1Node` (`webgpu_upscaling_fsr1`)

### 91.1 What three does

`fsr1( node, sharpness = 0.2, denoise = false )` is an `FSR1Node` over
`convertToTexture( node )`. It is AMD FidelityFX Super Resolution 1.0, a
spatial upscaler. Like `SharpenNode` (§86) it is a plain `Node` with
`updateBeforeType = FRAME`. It owns two half-float targets with no depth
buffer, `_easuRT` and `_rcasRT`, and its texture node is
`passTexture( this, _rcasRT.texture )`. `updateBefore()` sizes both targets
to the drawing buffer, then draws two quads with one `QuadMesh`, with the
renderer's state reset around the draws. The input's size is whatever the
input texture is. On the page that is a scene pass at
`setResolutionScale( 0.5 )`, half the canvas. `setSize( width, height )`
sizes the output.

- **`FSR1_EASU`** (edge-adaptive spatial upsampling) maps the output pixel
  into the input, finds the texel `fp = floor( pp )` and its fraction, and
  `textureLoad`s a 12-texel footprint around it: the 4×4 square without its
  corners. Two arrow helpers, which join the `Fn`'s stack as they run, do
  the work:
  - `_accumulateEdge` runs once per bilinear quadrant, `(b,e,f,g,j)`,
    `(c,f,g,h,k)`, `(f,i,j,k,n)` and `(g,j,k,l,o)`, weighted by the
    fraction. It takes the luma `r · 0.5 + g + b · 0.5` and adds an edge
    direction into `dir` and a squared, normalised edge length into `len`.
  - The direction is then normalised, with `select`s guarding a zero
    direction below `1 / 32768`. `len` is halved and squared, and that
    shapes an approximate Lanczos2 kernel into an ellipse along the edge
    (`stretch`, `len2`, `lob = 0.5 + ( 1/4 - 0.04 - 0.5 ) · len`,
    `clp = 1 / lob`).
  - `_accumulateTap` runs once per texel and adds `colour · w` into `aC` and
    `w` into `aW`.

  The result is `aC / aW`, clamped to the min and max of the four nearest
  texels, so the negative lobe cannot ring.
- **`FSR1_RCAS`** is `SharpenNode`'s quad (§86.1) over the EASU target,
  with the same lobe, limiters, `con = exp2( -sharpness )` and denoise
  branch. One difference is in the texel lookup. It reads the size as
  `vec2( textureSize( … ) )`, which is used twice, so three's usage cache
  declares it once, as `let nodeConst0 = vec2<f32>( textureDimensions( … ) )`.
  `SharpenNode` reads `textureSize( … ).x` and `.y` on integers.

`sharpness` and `denoise` are `nodeObject()`s. A number for `sharpness` is a
constant folded into the shader, as in `SharpenNode`, and `denoise` changes
only the literal in `false == true`, not the graph.

### 91.2 The port

`nodes::display::fsr1( node, sharpness, denoise )` wraps `node` in
`convert_to_texture` and keeps the `RttNode` alive. `Fsr1Node::new( &Texture,
sharpness, denoise )` is the constructor over a texture already in hand,
which is the case where three's `convertToTexture()` passes a pass texture
through. The page and `tests/fsr1_frames.rs` use it on
`scene_pass.texture()`. `sharpness` is a float node, and
`Fsr1Node::DEFAULT_SHARPNESS` is three's 0.2. `denoise` is a `bool`.
`Fsr1State` implements `NodeUpdate` and is registered as the updater of the
RCAS texture (§63, §86.2). `update_before` sizes both targets and draws both
quads, as three's does. `node()`, `texture()`, `easu_texture()` and
`set_size()` are three's texture node, the two targets' textures and
`setSize`.

The RCAS quad is `sharpen.rs`' `rcas()`, which takes a flag for the `vec2`
size form. Under that flag, `rcas()` makes the converted size a `toConst()`
listed first in its block. The port's conversion is not a cached node, so
without the `toConst()` it would inline `textureDimensions` twice. With it,
the port declares the same `let nodeConst0` three's cache does.

EASU is three's `Fn` statement for statement:

- `accumulate_edge` and `accumulate_tap` push their `toConst()`s and
  `addAssign()`s into the caller's statement list in the JS order.
- `easu()` lists the taps, the four quadrants, the kernel and the twelve
  accumulations in three's order in one `block`.
- The `select`s assign into `dir.x` and `dir`, as three's `.assign()` and
  `.mulAssign()` do.

The page's dump gives the two fixtures. Module `m36` is
`fsr1_easu_matches_three` and `m38` is `fsr1_rcas_matches_three`. Since
`denoise` does not change the graph, there is no denoise dump. Against the
dump the WGSL differs only cosmetically:

- The twelve EASU lumas and the five RCAS lumas are `nodeVar`s where three
  has `let nodeConst`s, which is the usual single-assignment difference
  (§8).
- RCAS's `exp2( -0.2 )` and `0.1875` are `let` where three has `const`, as
  in §86.2.

`tests/fsr1_frames.rs` draws a hard vertical edge with a half-resolution
scene pass and reads the result straight to the canvas. It checks that:

- both targets are at canvas size and the pass is at half of it;
- away from the edge the two greys come through unchanged;
- the steepest step per row is steeper than a bilinear upscale of the same
  pass texture: 3086 summed over 28 rows, against bilinear's 1764 and EASU
  alone's 2606;
- EASU alone, at sharpness 30, stays inside the edge's range;
- after a resize both targets follow the drawing buffer;
- the free `fsr1()` of a plain colour gives back that colour.

`webgpu_upscaling_fsr1` is ungraded. three.js scores 703 of 100000 pixels
against its own reference on this machine, twice, which is over the 0.1%
limit. The port's rung is ignored, and it scores 698.

Not ported: `material.contextNode = context( builder.getSharedContext() )`.
Both quad materials are built in the constructor, as `RttNode`'s is.
## 92. `DenoiseNode`

### 92.1 What three does

`denoise( node, depthNode, normalNode, camera )` is a `DenoiseNode` over
`convertToTexture( node )`. It is a plain `Node` with
`updateBeforeType = FRAME`, and `updateBefore()` only copies the input
texture's size into the `_resolution` uniform. Its output is inline: the
node is the denoised colour, built in `setup()` from three plain `Fn`s
(`denoiseSample`, `denoise` and `output`), so nothing becomes a WGSL
function.

- **The centre.** `output` reads the depth, the view normal and the texel.
  The sky (`depth >= 1`) and pixels without a normal (`dot( n, n ) == 0`)
  pass the texel through. The rest go to the `Else` branch, which writes an
  unnamed `property( 'vec4' )`.
- **The rotation.** A 64×64 RGBA `DataTexture` of simplex noise
  (`generateDefaultNoise()`, built with `math/SimplexNoise.js` seeded by
  `Math.random`, nearest filtering, repeat wrapping) is tiled over the
  screen. One channel of it gives the angle of a `mat2` rotation:
  `noiseTexel.element( index.mod( 4 ).mul( 2 ).mul( PI ) )`. The index is a
  float, so `ArrayElementNode` builds it as `u32( … )`. That puts the
  channel at 0, 6, 12 or 18, so any `index` other than a multiple of 4 reads
  past the end of a `vec4`. The default `index` is 0, which reads `.x`.
- **The taps.** Sixteen sample vectors come from
  `generateDenoiseSamples( 16, 2, 1 )`, a two-ring spiral, in a
  `uniformArray`. Each tap is rotated, scaled by `radius` and divided by
  the resolution. Its weight is the product of three similarities: luma,
  `max( 1 - |Δluma| / lumaPhi, 0 )`; depth plane,
  `max( 1 - |dot( Δview, n )| / depthPhi, 0 )`; and normal,
  `pow( max( dot( n, nᵢ ), 0 ), normalPhi )`. The weighted colours and
  weights are summed, the sum is divided by the total weight when it is
  positive, and the centre's alpha is kept.
- **No normal.** With `normalNode = null`, `getNormalFromDepth` rebuilds the
  normal from four neighbouring depth taps.

All four phis and `radius` default to 5. No r187 page calls `denoise()`.
`webgpu_postprocessing_ssr_denoise` uses `recurrentDenoise` (§88).

### 92.2 The port

`nodes::display::denoise( &input, &depth, normal, &camera )` returns a
`DenoiseNode`. `input` is a texture already in hand: a pass attachment, or
the texture of the `convert_to_texture` that three's `denoise()` wraps
around a node. `normal` is an `Option<SampleFn>`, and `None` takes the
`getNormalFromDepth` path. `lumaPhi`, `depthPhi`, `normalPhi`, `radius` and
`index` are public `SettableValue`s.

Two Live uniforms take the place of `updateBefore()`. `_resolution` is read
from the input texture's size at upload time. The projection inverse
follows the camera by reference. So the node needs no `NodeUpdate`.

The noise texture is `generate_default_noise( 64 )`, built with
`addons::simplex_noise::SimplexNoise`. The port puts `SimplexNoise` next to
`ImprovedNoise` in `src/addons/`, where the parity table lists it. It is a
line-for-line port of three's 2D, 3D and 4D noise. Its unit test checks the
permutation table and twelve values against three's JS fed the same
Park–Miller sequence. Three seeds it from `Math.random`, so its noise
texture changes on every load. The port seeds it from
`testing::DeterministicRandom`, the sequence the harness pins
`Math.random` to. The gates compare WGSL only.

`tools/dump-pages/denoise.html` draws a scene pass with
`mrt( { output, normal: normalView } )` and two quads:
`denoise( output, depth, normal, camera )`, and the same with `null`
chained after it through `convertToTexture()`. The dump's `m03` and `m05`
are the fixtures of `denoise_matches_three` and
`denoise_from_depth_matches_three`.

To match the `u32( … )` around the element index, the builder now formats a
float `Element` index as `u32`, as `ArrayElementNode.generate()` does. It
had emitted the float bare. No other gate had a float index.

The fingerprints match. The cosmetic differences are:

- three's unnamed `property( 'vec4' )` is a `nodeVar`, and the port's
  `property` needs a name, so it is `denoiseResult`;
- the port declares `vec3<f32>( nodeVar.xyz )` where three folds the
  redundant `vec3( texel.rgb )` to `nodeVar.xyz`;
- the usual `let nodeConst` versus `nodeVar` single-assignment difference
  (§8).

`tests/denoise_frames.rs` uses a plane painted with a one-pixel
checkerboard of two greys, and a nearer white plane over the right half.
The variance of the checkerboard drops from about 650 to about 6, and its
mean moves by two levels. The white plane stays white next to the edge, and
the checkerboard beside it is not pulled towards white. All of this holds
with and without a normal input. The test sets `depthPhi = 0.1`: at
three's default of 5, a 0.8-unit step in depth still keeps 84% of a tap's
weight.

## 93. `SSAONode` and `depthAwareBlur` (`webgpu_postprocessing_ao`, SSAO mode)

### 93.1 What three does

`ssao( depthNode, normalNode, camera )` is an `SSAONode`. It is a plain
`Node` with `updateBeforeType = FRAME`, two `RedFormat` targets
(`_aoRenderTarget` and `_blurRenderTarget`, sized
`max( 1, round( resolutionScale · drawingBuffer ) )`, with
`resolutionScale = 0.5` by default), and two materials.

- **`SSAO.AO`** is one plain `Fn`. It reads the depth into a var and
  discards the sky. It then makes vars of the view position, the normalised
  view normal, `phi = interleavedGradientNoise( screenCoordinate ) · 2π`,
  and the fragment's clip position. Then comes
  `Loop( { start: int( 0 ), end: samples, type: 'int' } )`, whose end is the
  `samples` uniform itself, so changing it rebuilds nothing. Each sample
  takes `vogelDiskSample( i, samples, phi ) · radius` in the view plane,
  adds its projection to the clip position, finds the screen uv with
  `getScreenPositionFromClip`, and reads one depth there. Occlusion
  accumulates `max( cos θ - bias, 0 ) · radius / ( radius + dist )`. The
  output is `clamp( 1 - occlusion / samples · intensity, 0, 1 )`, a float.
- **`SSAO.Blur`** is `depthAwareBlur( _blurInput, depth, _blurDirection,
  camera, blurSharpness, radius )`. That is a five-tap loop from `int( -2 )`
  to `int( 3 )`, with weight `exp( -½ i² ) · exp( -|viewZᵢ - viewZ| /
  radius · sharpness )`. `viewZ` comes from `perspectiveDepthToViewZ`, or
  from `logarithmicDepthToViewZ` with a logarithmic depth buffer. Near and
  far are `reference( 'near' / 'far', camera )`. The result is
  `sum / max( weightSum, 0.0001 )`.
- **`updateBefore()`** resets the renderer state, sizes both targets, clears
  to white and draws the AO. With `blurEnabled` it then draws the blur
  twice: horizontally from the AO target into the blur target, and
  vertically back into the AO target. Between the draws it swaps
  `_blurInput.value` and `_blurDirection`. So `getTextureNode()` is always
  the AO target's texture, blurred or not.

Defaults: radius 0.5, intensity 1, bias 0.025, samples 16, blurSharpness 2.
`webgpu_postprocessing_ao` uses it when the GUI's `aoType` is `SSAO`, at
resolution scale 1 with MSAA and no TRAA.

### 93.2 The port

`nodes::display::ssao( &depth, normal, &camera )` returns an `SsaoNode`, and
`nodes::tsl::depth_aware_blur( input, &depth, direction, &camera,
sharpness, radius )` is the blur. `normal` is a `SampleFn`, which is three's
`sample( uv => … )`. The five uniforms are public `SettableValue`s. The
`samples` uniform is the loop's end, as in three. `set_resolution_scale`
and `set_blur_enabled` stand in for the two plain fields.

`SsaoState` implements `NodeUpdate` and is registered as the updater of the
AO texture, as `TraaState` is (§63). Its `update_before` runs the
pre-pass first, with the AO context lifted as in `GtaoState`. The normal
is a sampler, not a texture, so it finds the pass through the depth
attachment the pass owns. The draws then follow three's order. Near and
far, the projection matrix and its inverse are Live uniforms that read the
camera by reference.

Three swaps one blur material's input texture between the two draws. The
port has two blur materials, one per input texture, each with its own
direction uniform. They build the same WGSL.

`tools/dump-pages/ssao.html` draws a pre-pass and `ssao()`. The dump's
`m03` (`SSAO.AO`) and `m04` (`SSAO.Blur`) are the fixtures of
`ssao_matches_three` and `ssao_blur_matches_three`. With `blurEnabled =
false` the blur material is skipped, and no graph changes. The
fingerprints match. The differences are:

- **The targets.** The port has no `RedFormat`, so both targets are
  `rgba8unorm`, read through `.x`, as `GtaoNode`'s are. Three's AO output
  is `@location( 0 ) color: f32` with `output.color = clamp( … )`. The
  port's is a `vec4<f32>`, with `output.color = vec4<f32>( clamp( … ) )`.
  For the same reason, three's blur reads `textureSample( … ).x` into a
  float var, and the port reads the `vec4` and takes `.x` where it is used.
- **The blur's order.** Three's `weight` is built first at the
  `sum.addAssign( input.r · weight )`, after the input sample, so its
  `let nodeConst` follows the sample. The port declares `fi`, `sampleUv`
  and `weight` as statements of the loop body, so `weight` comes before
  the sample, and the uniforms are numbered in that order.
- **Single assignment.** The usual `let nodeConst` versus `nodeVar`
  difference (§8) applies.

Not ported: the logarithmic-depth branches of both files (the port has no
logarithmic depth buffer), `contextNode`, and `dispose()`.

The page's SSAO mode is not wired into `examples/webgpu_postprocessing_ao.rs`.
It needs the scene pass to render with 4 MSAA samples, which three sets as
`scenePass.options.samples`. The port's `PassNode` takes the renderer's
sample count and has no per-pass one, so the mode waits for that.

`tests/ssao_frames.rs` uses the white box on a white floor of
`gtao_frames`, at resolution scale 1:

- The sky keeps the white clear.
- No pixel is NaN.
- The crease at the box's foot is darker than the open floor (209 against
  255), both raw and blurred.
- The blur cuts the mean squared difference between neighbouring pixels
  from 11.5 to 4.3.

## 94. `webgpu_loader_gltf_transmission` (stacked transmission, `alphaMode: MASK`, Draco)

### 94.1 What three does

The page loads `IridescentDishWithOlives.glb` through `GLTFLoader` with a
`DRACOLoader` installed, under the same `royal_esplanade_2k.hdr.jpg` as
§26: `scene.background` and `scene.environment` are the one PMREM, with
`backgroundBlurriness = 0.35`. ACES at exposure 1, a 45° camera at
`( 0, 0.4, 0.7 )`, an `OrbitControls` on `( 0, 0.1, 0 )` with `autoRotate`
(`autoRotateSpeed = -0.75`) and damping, and an `AnimationMixer` playing the
file's one clip (`glassCover rotation`, a LINEAR quaternion track on the
non-skinned `glassCover_animation` node) from a `Timer`. Four materials:

| material | extensions / flags | what it exercises |
| --- | --- | --- |
| `glassDish` | `KHR_materials_transmission` (1), `_volume` (thickness 0.01), `_specular` (`specularColorFactor [ 2, 2, 2 ]` + texture), roughness 0.07, `COLOR_0` | the transmission pass |
| `glassCover` | `KHR_materials_transmission` (1), `_ior` (1.5), `_volume` (thickness 0.1 + `thicknessTexture`), `_specular` (`[ 3, 3, 3 ]` + texture), normal map at `scale` 2 | the transmission pass, a second time, stacked over the first |
| `olives` | base colour / metallic-roughness / normal / occlusion maps, `COLOR_0` | the opaque half of the split |
| `goldLeaf` | `alphaMode: MASK`, `alphaCutoff` 0.5, `COLOR_0` | the alpha test |

Every primitive is `KHR_draco_mesh_compression`, which the file lists in
`extensionsRequired`. `GLTFLoader` sets `materialParams.alphaTest =
alphaCutoff` for `MASK`, and `NodeMaterial.setupDiffuseColor()` then
discards on `diffuseColor.a <= materialAlphaTest` — a uniform
(`reference( 'alphaTest', 'float' )`), not a literal.

Two things the asset's name suggests and the file does not have:
`KHR_materials_iridescence` (the look is the dish's `specularColorTexture`
at factor 2), and `doubleSided` glass (so `needsDoublePass()` is false).

Two details decide the graded frame. The renderer takes one transmission
split and one opaque copy for the whole render list, so the cover and the
dish both read the same copy and neither sees the other through itself. And
`render()` calls `controls.update()` with no delta, which is
`_getAutoRotationAngle( null )`'s frame-count branch (`2π / 60 / 60 *
autoRotateSpeed` per call): the pinned clock does not stop it, so the graded
camera is the one after `init()`'s update and the first frame's, each a
damped step.

### 94.2 The port

`examples/webgpu_loader_gltf_transmission.rs`, carried forward from the
`rung-gltf-transmission` branch, where it could not run: the branch had no
Draco decoder, and before its required-extension guard (since landed as
#125) the file loaded into four meshes of zeros, a Draco primitive's
accessors having no `bufferView`. On main the decoder in `src/loaders/draco`
reads the file, and nothing in the material, transmission or lighting code
needed to change. The example now drives the page's `OrbitControls` with
its settings and `update( None )` in `init()` and `animate()` (the branch
had a plain `lookAt`, which drops the two auto-rotation steps), and a
`Timer` for `mixer.update( timer.getDelta() )`, which is 0 on the graded
frame (the clip's first keyframe, as in `webgpu_skinning`).

What is gated:

- the rung, `webgpu_loader_gltf_transmission` in `tests/e2e/main.rs`: 6 of
  100000 pixels against three's reference, which three itself passes here
  (0.0%, twice). It is on the `steady_frame_builds_nothing` list: frames
  two and three build, compile and upload nothing.
- `gltf_transmission_gold_leaf_alpha_test_matches_three` in
  `tests/nodes_display_wgsl.rs`: the gold leaf's material, loaded from the
  page's own file, against three's `goldLeaf` fragment module (`m12` of the
  page's dump, `webgpu_loader_gltf_transmission_m12_gold_leaf.wgsl`). The
  fingerprints of the base-colour-times-`COLOR_0` statement (the attribute is
  a `VEC4` and is read whole), the opacity multiply and the alpha-test
  condition, plus the exact lines `if ( ( DiffuseColor.w <=
  object.nodeUniform4 ) ) {` and `DiffuseColor.w = 1.0;` — the cutoff is a
  member of the object uniform struct, not a literal, and an opaque material
  forces its alpha to 1 after the test.

What this page grades for the first time on the ladder: two stacked
transmissive meshes over one opaque copy, a `thicknessTexture`, a
`specularColorTexture` with a factor above 1, glTF `COLOR_0` as a `vec4`, an
`alphaMode: MASK` material, an `AnimationMixer` on a non-skinned node, and a
Draco-compressed glTF through the full renderer.

What it does not grade: iridescence (#229), the double-sided transmission
pass, and `attenuationDistance` (the volume extension here leaves it at
infinity).

## 95. `webgpu_loader_gltf_iridescence`: a thin film over the specular lobe

`KHR_materials_iridescence` puts a thin dielectric film on top of the
material's specular interface. Light that reaches the base has crossed the film
twice, and the reflections from its two interfaces interfere. The colour that
comes back depends on the film's optical thickness, which is why the Khronos
lamp shifts from magenta to green across its shade.

### 95.1 What three does

Three uses Belcour and Barla's model, in five pieces of
`PhysicalLightingModel.js`: `evalIridescence`, `evalSensitivity`,
`Fresnel0ToIor` / `IorToFresnel0`, the `useIridescence` branch of `start()`,
and the `iridescenceF0` argument of `computeMultiscattering()`. `BRDF_GGX` has
a sixth, the `USE_IRIDESCENCE` blend towards `iridescenceFresnel`.

* `evalIridescence` has a `setLayout()`, so it is a WGSL `fn`, and its body
  has control flow. `If( cosTheta2Sq.lessThan( 0 ), () => { return vec3( 1.0 ); } )`
  is an early return on total internal reflection. `Loop( { start: 1, end: 2,
  condition: '<=', name: 'm' }, … )` sums the two non-DC Airy terms into `I`,
  which was declared with `toVar()` ahead of the loop together with `Cm`.
  `phi12` and `phi23` are `.select()`s.
* `start()` evaluates the film twice: once against the dielectric base
  (`specularColor`) and once against the metallic one (`diffuseColor.rgb`).
  It turns each result into an F0 with `Schlick_to_F0` at `dotNVi`.
  `computeMultiscattering()` then blends its `f0` towards that F0:
  `const Fr = iridescenceF0 ? iridescence.mix( f0, iridescenceF0 ) : f0;`.
* `MaterialNode.IRIDESCENCE_THICKNESS` reads `iridescenceThicknessRange[1]`
  when there is no map. With a map it reads
  `max.sub( min ).mul( map.g ).add( min )`, where `min` is one `reference`
  read twice, and the channel is green. `MaterialNode.IRIDESCENCE` has no map
  branch, so glTF's `iridescenceTexture` goes unused.
* `useIridescence` is `iridescence > 0`. A material that sets an IOR and a
  thickness range but leaves the factor at 0 builds the shader it built
  before.

### 95.2 The port

All six pieces are in `src/materials/physical.rs`. The glTF loader parses the
extension into `GltfIridescence` (defaults 0, 1.3, `[ 100, 400 ]`) and sets
`iridescence`, `iridescence_ior`, `iridescence_thickness_range` and
`iridescence_thickness_map` on a physical material. It parses
`iridescenceTexture` too, and nothing reads it, as in three.

* The loop is `loop_options( "m", I32, 1, 2, "<=", … )`, so the header is
  three's `m <= 2`.
* `I` and `Cm` are `to_var`s, and a port var is written at its first read.
  Without a fix, that read is inside the loop body, so both were reset on
  every iteration and the lamp's shade showed no film at all (656 pixels on
  the rung). `eval_iridescence_body` pushes the two var nodes as statements of
  its `block()` before the loop, the way `ssr.rs` does, so their initial
  values land where three's `toVar()` calls put them.
* `Schlick_to_F0` is the existing `schlick_to_f0`.
* With a map, the thickness shares one `…ThicknessMin` uniform node between
  its two reads, so it is one uniform as in three. `…ThicknessMax` is
  declared first, because three builds that `reference` first.
* `iridescenceFresnel` is built but never emitted on this page. There are no
  lights, so `direct()` and `BRDF_GGX` never run, and three's dump has no
  `BRDF_GGX` either. It is ported so the first lit iridescent page is not
  quietly different.

Gates:

* `nodes_display_wgsl::gltf_iridescence_lamp_matches_three` against
  `webgpu_loader_gltf_iridescence_m14_lamp_iridescence.wgsl` (the
  `IridescenceLampIridescence` material's fragment). It compares
  `Region::Function("evalIridescence")`, the `Iridescence`,
  `IridescenceIOR` and `IridescenceThickness` assigns, and the metallic
  `mix( DiffuseColor.xyz, Schlick_to_F0( … ) )`. It does not compare the whole
  body, for the reason below.
* `gltf_loader::iridescence_lamp_materials` checks all three of the lamp's
  materials: the factors, IORs, thickness ranges, and the `NoColorSpace`
  thickness maps.
* The e2e rung scores 0 of 100000 pixels.

What differs:

* **The dielectric F0's temp.** Three calls `computeMultiscattering` with the
  dielectric F0 once, in `start()`. Its whole `Fr` is one shared temp:

  ```
  let nodeConst3 = mix( SpecularColor, Schlick_to_F0( evalIridescence( 1.0, IridescenceIOR, nodeConst2, IridescenceThickness, SpecularColor ), 1.0, nodeConst2 ), Iridescence );
  ```

  The port also builds a separate dielectric `singleScattering` /
  `multiScattering` pair for indirect diffuse (the §8 "indirect-diffuse
  block" item). So the dielectric F0 has two readers. `Schlick_to_F0` lands in
  its own temp, and the `mix` is rebuilt for each reader:

  ```
  nodeVar8 = Schlick_to_F0( evalIridescence( 1.0, IridescenceIOR, nodeVar7, IridescenceThickness, SpecularColor ), 1.0, nodeVar7 );
  nodeVar9 = mix( SpecularColor, nodeVar8, Iridescence );
  …
  nodeVar20 = mix( SpecularColor, nodeVar8, Iridescence );
  ```

  The values are the same. The metallic F0 has one reader in both, and its
  statement is gated.

The page itself (`examples/webgpu_loader_gltf_iridescence.rs`) has no lights,
only the PMREM of `venice_sunset_1k.hdr` as environment and its cube as
background. The detail that took it from 1548 pixels to 0 is the camera.
OrbitControls auto-rotates at −0.5. With no `deltaTime`, each `update()` turns
`2π / 3600 · speed`. Three's page calls `update()` three times before the
screenshot: in `init()` after setting `autoRotate`, through its explicit
`render()` in `init()`, and in the single animation frame the harness fires.
The port makes the same three calls. Dispersion and retroreflection, the last
two `PhysicalLightingModel` flags, are still off for every material.
## 96. `webgpu_materials_transmission` — an alpha map, and two transmission copies

The transmission sphere page (`examples/webgpu_materials_transmission.rs`,
`docs/webgpu_materials_transmission-progress.md`) is a `transmission: 1`,
`DoubleSide`, `transparent` sphere in front of the royal esplanade, with no
lights. It reuses §26's transmission graph whole. It adds an alpha map, and it
showed two renderer gaps in how the transmission textures are filled. Graded
at 16 of 100000; `tests/nodes_transmission_wgsl.rs` gates both halves of the
split against three's `m12` (back) and `m14` (front).

### 96.1 `alphaMap` is `materialOpacity`'s second operand, read red

`MaterialNode.js`' `OPACITY` scope is

```js
const opacityNode = this.getFloat( scope );
if ( material.alphaMap && material.alphaMap.isTexture === true ) {
    node = opacityNode.mul( this.getTexture( 'alpha' ) );
}
```

`opacityNode` is a `float` and `getTexture()` is a `vec4`, so the product is a
`vec4`. The scope's type is `float`, so the builder narrows it on the way out,
and narrowing takes the **first** component. Three's dump writes it as
`DiffuseColor.w = ( vec4<f32>( DiffuseColor.w ) * ( vec4<f32>( opacity ) *
alphaSample ) ).x;`. An `alphaMap` on the WebGPU path is therefore read
through its *red* channel. `WebGLRenderer` reads green
(`diffuseColor.a *= texture2D( alphaMap, vAlphaMapUv ).g`). The port follows
the node path (`node_material::material_opacity_for()`), and the gate checks
the two lines. On this page the map is white or fully transparent, so the
channels agree; on a coloured map they would not.

### 96.2 The page's canvas texture

`generateTexture()` is a 2×2 canvas, cleared to `rgba( 0, 0, 0, 0 )` and then
`fillRect( 0, 1, 2, 1 )` in white, so the *bottom* row is opaque. As a
`CanvasTexture` it has `flipY = true`, `NoColorSpace` and mipmaps. The page sets
`magFilter = NearestFilter`, `wrapS = wrapT = RepeatWrapping` and
`repeat.set( 1, 3.5 )`. The port writes the same four texels top row first and
lets the uploader's `flipY` do what the canvas upload does. The 3.5 repeats over
the sphere's `v` make the seven bands.

### 96.3 Two transmission textures, each copied at its first read

`getTransmissionSample()` picks its source by the material's side
(`PhysicalLightingModel.js`):

```js
const viewportBackSideTexture = viewportMipTexture();
const viewportFrontSideTexture = viewportOpaqueMipTexture();
// …
const vTexture = material.side === BackSide ? viewportBackSideTexture : viewportFrontSideTexture;
```

They are two `ViewportTextureNode`s, with two `FramebufferTexture`s. Each node's
`updateBefore()` copies the framebuffer into its texture and generates mips.
`updateBeforeType` is `RENDER`, and `NodeFrame` keys it on the texture that
`updateReference()` returns, so each texture is copied once per render, at the
first draw that reads it. `_renderTransparents()` draws the transmissive
`DoubleSide` list with `side = BackSide` first and then the transparent list
with `side = FrontSide`. So:

- the back texture is copied before the back faces go down, and holds the
  opaque frame (here, the background);
- the front texture is copied *after* the back faces, so the front face of the
  glass refracts the sphere's own back. The back face holds the ceiling lights'
  reflections and the blue and red at the left limb.

The port had one texture, copied before the first transmissive draw and bound
to both halves. That left the lower opaque band of the sphere about 33 levels
darker than three's, and scored 208. The renderer now keeps a second mipped
texture (`Renderer::back_side_frame`) for materials drawn `BackSide`. Each item
gets the texture for its side. `draw()` queues one copy per distinct texture,
at the index of the first item that reads it. Copying the same texture twice
in one pass is what `NodeFrame` prevents. Most pages are unchanged: a
front-only transmissive scene still makes one copy, at the same draw.

What the port still does not do is `RenderList.transparentDoublePass`. Three
splits every transmissive `DoubleSide` material, `transparent` or not, and draws
*all* back faces before *any* front face. The port splits only transparent
ones (`_renderObjectDirect()`'s rule), per object, in list order. A single
object draws in the same order either way. Two transmissive spheres, or an
opaque `DoubleSide` glass, would not. No graded page has either.

### 96.4 The copies' nearest mag filter

`new FramebufferTexture()` sets `magFilter = NearestFilter`.
`ViewportTextureNode` then overrides only `minFilter`
(`LinearMipmapLinearFilter`). The port used to make the copy linear in both.
This matters: `textureBicubicLevel` reads the `floor( lod )` level with an
explicit `textureSampleLevel( …, level )`. Wherever the LOD is below 1, that is
level 0, where the sampler magnifies, so three's eight taps there are point
samples. With the fix the page went from 208 to 205 pixels. The copy timing in
§96.3 accounts for the rest.

### 96.5 The LOD

"Transmission with `roughness: 0`" sounds like a level-0 read and is not one.
`log2( cameraViewport.z ) * applyIorToRoughness( Roughness, ior )` is
`9.64 * Roughness` at 800 px wide. `Roughness` is `max( roughness, 0.045 )`
plus the geometric roughness from `dpdx( normalViewGeometry )`, and
`applyIorToRoughness` scales it by `clamp( 2 * ior - 2, 0, 1 )`, 1 at
`ior: 1.5`. The sphere reads about mip 0.5 at its centre and climbs steeply
towards the limb. Every transmissive pixel on the page is a mipped read,
blended between `floor` and `ceil` by `fract( lod )`.

### 96.6 Remaining differences in the shader

These are equivalent, and the gate's module comment lists them:

- Three writes `let nodeConstN` where the port writes `nodeVarN` (§8).
- Three reads one `specularIntensity` uniform for both `SpecularColor` and
  `SpecularF90`. The port reads two uniforms with the same value.
- `textureBicubicLevel`: three packs the two levels' sizes into one `vec4`
  (`xy` for `floor( lod )`, `zw` for `ceil( lod )`). The port computes each
  level separately, with the same arithmetic per component.

The flip is static in both: the back half writes
`normalView = ( normalViewGeometry * vec3<f32>( -1.0 ) )`.

### 96.7 What this page does *not* test

It is still a scene with no lights. No graded example calls
`PhysicalLightingModel.direct()` on a transmissive material, so transmission
under a light is untested. So are dispersion and the multi-object
`transparentDoublePass` order (§96.3).
