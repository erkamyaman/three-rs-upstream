//! Port of `three.js/src/nodes/display/PassNode.js`.
//!
//! `pass( scene, camera )` is a `TempNode` that owns a `RenderTarget`, renders
//! the given scene into it once per frame from `updateBefore()`, and evaluates
//! to the target's colour texture. Its `setup()` returns a `PassTextureNode`,
//! which is itself a `TempNode`, so a pass **used as a value** contributes two
//! vars to the generated shader — `nodeVarN = textureSample( … ); nodeVarN+1 =
//! nodeVarN;` — and `.a` is taken on the outer one. `to_var( texture_uv( … ) )`
//! reproduces that exactly ([`PassNode::node`]).
//!
//! `passNode.getTextureNode()` is the *inner* node on its own, so it emits one
//! var and no copy ([`PassNode::texture_node`]). `webgpu_postprocessing_masking`
//! takes the first form and `webgpu_postprocessing_difference` the second; both
//! dumps show the difference.
//!
//! `PassTextureNode` also calls `setUpdateMatrix( false )`, so a pass samples
//! the raw `uv()` varying with no texture matrix — unlike `texture( map )`,
//! which carries a `mat3x3` in the object uniform block.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::cameras::RenderCamera;
use crate::core::{Layers, ObjectRef};
use crate::nodes::node::SettableValue;
use crate::nodes::tsl::{
    pass_depth_texture, perspective_depth_to_view_z, texture_uv, to_var, uniform_settable, uv,
    view_z_to_orthographic_depth,
};
use crate::nodes::{MrtNode, NodeRef, NodeUpdate, NodeUpdateType, Type};
use crate::objects::Scene;
use crate::textures::{DepthTexture, TextureFilter, TextureType};

/// `PassNode`'s depth output name.
pub const DEPTH_ATTACHMENT: &str = "depth";

use super::render_target::{RenderTarget, RenderTargetOptions, OUTPUT_ATTACHMENT};
use super::Renderer;

/// `pass( scene, camera )`.
///
/// A handle: clones share one pass. The pass renders its scene from
/// `updateBefore()` (`NodeUpdateType.FRAME`), which the renderer fires the
/// first time in a frame that a draw samples one of the pass's textures, as
/// three's does (`docs/nodes.md` §57). The nested render is its own submit,
/// so the GPU runs it before the pass that samples it.
///
/// The scene and camera are shared handles, given by [`pass`] or
/// [`PassNode::set_scene`]: the node holds them across frames, as three's
/// `this.scene` / `this.camera` do. A pass without them never renders; the
/// explicit `render()` that used to cover that case was removed in 0.2.0
/// (`docs/api.md` decision 10).
#[derive(Clone)]
pub struct PassNode(Rc<PassState>);

/// The handle reads through to what it shares, so the accessors below read
/// the pass's fields as they did before it was a handle.
impl std::ops::Deref for PassNode {
    type Target = PassState;

    fn deref(&self) -> &PassState {
        &self.0
    }
}

/// A shared scene, as a pass holds it.
pub type SceneRef = Rc<RefCell<Scene>>;
/// A shared camera, as a pass holds it.
pub type CameraRef = Rc<RefCell<dyn RenderCamera>>;

/// What a [`PassNode`] handle shares.
pub struct PassState {
    render_target: RenderTarget,
    node: NodeRef,
    /// `PassNode._previousTextureNodes` — the node for the *other* texture
    /// behind an output name, memoised like `_textureNodes` so that two asks
    /// compose one node.
    previous_texture_nodes: RefCell<HashMap<String, NodeRef>>,
    /// `PassNode._mrt` — the MRT the renderer is given for the duration of this
    /// pass's own render.
    mrt: RefCell<Option<MrtNode>>,
    /// `PassNode._textureNodes` — one node per named attachment, memoised so
    /// that two `getTextureNode( name )` calls compose the *same* node and the
    /// builder sees one texture, not two.
    texture_nodes: RefCell<HashMap<String, NodeRef>>,
    /// `PassNode._viewZNodes` — memoised like the texture nodes, so two asks
    /// compose one graph.
    view_z_nodes: RefCell<HashMap<String, NodeRef>>,
    /// `PassNode._linearDepthNodes`.
    linear_depth_nodes: RefCell<HashMap<String, NodeRef>>,
    /// `PassNode.scope === PassNode.DEPTH` — what [`depth_pass`] makes: the
    /// pass used as a value is its linear depth, not its colour.
    depth_scope: Cell<bool>,
    /// `PassNode._cameraNear` / `_cameraFar`: `uniform( 0 )` a piece, written
    /// from the pass's camera in `updateBefore()`. They are object-group
    /// uniforms of whatever material samples the pass, which is why the fog
    /// composite's shader reads `object.nodeUniform1` / `object.nodeUniform2`.
    camera_near: (NodeRef, SettableValue),
    camera_far: (NodeRef, SettableValue),
    /// `PassNode.autoClearDepth`.
    auto_clear_depth: bool,
    samples: Option<u32>,
    /// Whether the depth attachment is this pass's own. A pass handed another
    /// pass's depth texture must not resize it — the owner already did, and
    /// `set_size` on a shared handle would drop the contents this pass exists
    /// to read.
    owns_depth_texture: bool,
    /// `PassNode._layers`.
    layers: RefCell<Option<Layers>>,
    /// `PixelationPassNode.pixelSize` — the target is the drawing buffer's
    /// size divided by this, floored. 1 for every other pass.
    size_divisor: std::cell::Cell<u32>,
    /// `PassNode._resolutionScale` — the target is `Math.floor( size *
    /// resolutionScale )`. 1 by default; `RetroPassNode` sets 0.25.
    resolution_scale: Cell<f64>,
    /// The render-object function the pass installs on the renderer for the
    /// length of its own render, as `RetroPassNode.updateBefore()` does
    /// around `super.updateBefore()`. `None` leaves the renderer's as it is.
    render_object_function: RefCell<Option<Rc<dyn super::RenderObjectFunction>>>,
    /// `PassNode.opaque` / `.transparent` / `lighting.enabled`.
    opaque: Cell<bool>,
    transparent: Cell<bool>,
    lighting_enabled: Cell<bool>,
    /// `PassNode.contextNode`'s `getShadow`, from `builtinShadowContext(
    /// shadowNode, light )`.
    context_shadow: RefCell<Option<ShadowContext>>,
    /// `PassNode.contextNode`'s `getAO`, from `builtinAOContext( ao )`.
    context_ao: RefCell<Option<crate::materials::AoContext>>,
    /// `this.scene` / `this.camera`.
    scene: RefCell<Option<(SceneRef, CameraRef)>>,
}

/// `builtinShadowContext( shadowNode, light )`'s `getShadow` hook, as a pass
/// installs it on the renderer for the duration of its render: which light
/// it applies to, and the node it multiplies that light's shadowed colour
/// by. See [`PassNode::set_context_shadow`].
#[derive(Clone)]
pub(crate) struct ShadowContext {
    /// `light` — compared by identity, as three's `light === shadowLight`.
    pub light: ObjectRef,
    /// `shadowNode`.
    pub shadow: NodeRef,
}

/// `pass( scene, camera )`: a pass that renders `scene` through `camera`
/// whenever a draw samples it.
pub fn pass(scene: SceneRef, camera: CameraRef) -> PassNode {
    let node = PassNode::new();
    node.set_scene(scene, camera);
    node
}

/// `depthPass( scene, camera )` — `new PassNode( PassNode.DEPTH, scene,
/// camera )`: a pass whose [`node`](PassNode::node) is the scene's depth as
/// `[0,1]` linear depth between the camera's clip planes
/// ([`linear_depth_node`](PassNode::linear_depth_node)).
pub fn depth_pass(scene: SceneRef, camera: CameraRef) -> PassNode {
    let node = pass(scene, camera);
    node.depth_scope.set(true);
    node
}

/// `pass( scene, camera, options )`'s options object, as far as the ported
/// pages use it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PassOptions {
    /// Explicit sample count. None follows the renderer, Some(0) disables MSAA.
    pub samples: Option<u32>,
    /// Disable when a pass only writes colour and never samples its own depth.
    pub depth_buffer: bool,
    /// `options.minFilter` — the pass's colour texture's minification filter.
    pub min_filter: TextureFilter,
    /// `options.magFilter` — the pass's colour texture's magnification filter.
    pub mag_filter: TextureFilter,
    /// `options.depthTexture` — `depthTexture = options.depthTexture || new
    /// DepthTexture()`. A pass given another pass's depth attachment renders
    /// *into* it, which is how `webgpu_deferred`'s transparent pass depth-tests
    /// against the opaque G-buffer it never drew.
    pub depth_texture: Option<DepthTexture>,
    /// `options.autoClearDepth`, copied onto `renderer.autoClearDepth` for the
    /// duration of the pass. `false` keeps the shared depth attachment's
    /// contents (`loadOp: "load"`).
    pub auto_clear_depth: bool,
}

impl Default for PassOptions {
    /// `RenderTarget`'s own defaults: `LinearFilter` on both sides, a fresh
    /// `DepthTexture`, and `autoClearDepth` on.
    fn default() -> Self {
        Self {
            samples: None,
            depth_buffer: true,
            min_filter: TextureFilter::Linear,
            mag_filter: TextureFilter::Linear,
            depth_texture: None,
            auto_clear_depth: true,
        }
    }
}

impl Default for PassNode {
    fn default() -> Self {
        Self::new()
    }
}

impl PassNode {
    /// `new PassNode( PassNode.COLOR, scene, camera )`: a 1×1 `RenderTarget`
    /// with `{ type: HalfFloatType }` plus a `DepthTexture` named `depth`,
    /// resized to the drawing buffer on the first frame.
    pub fn new() -> Self {
        Self::new_with_options(PassOptions::default())
    }

    /// `pass( scene, camera, options )` — the third argument, which three
    /// spreads over `renderTarget.texture` and so over every attachment
    /// `getTexture( name )` clones from it.
    ///
    /// The filter pair is not cosmetic: `webgpu_mrt` passes `NearestFilter` on
    /// both sides, which makes all four attachments unfilterable, and the
    /// composite shader that samples them is generated with `textureLoad` and
    /// no samplers at all (`docs/nodes.md` §23).
    pub fn new_with_options(options: PassOptions) -> Self {
        let render_target = RenderTarget::new_with_options(
            1,
            1,
            RenderTargetOptions {
                // `PassNode.setup()` then overwrites this with
                // `renderer.getOutputBufferType()`, which is `HalfFloatType`.
                texture_type: TextureType::HalfFloat,
                samples: 0,
                depth_buffer: options.depth_buffer,
                min_filter: options.min_filter,
                mag_filter: options.mag_filter,
            },
        )
        .expect("three-rs: PassNode's render target is a HalfFloat colour type");
        if options.depth_buffer {
            render_target.set_depth_texture(options.depth_texture.clone().unwrap_or_default());
        }

        // `getTextureNode()`'s node — the `PassTextureNode` — and the
        // `PassNode` that wraps it. Both are `TempNode`s, which is why a pass
        // *used as a value* contributes two vars and `getTextureNode()` one;
        // sharing the inner node keeps them one texture to the builder.
        let texture_node = texture_uv(&render_target.texture(), uv());
        let node = to_var(None, texture_node.clone());

        let texture_nodes = HashMap::from([(OUTPUT_ATTACHMENT.to_string(), texture_node)]);

        let camera_near = uniform_settable(Type::F32, vec![0.0]);
        let camera_far = uniform_settable(Type::F32, vec![0.0]);

        let pass = Self(Rc::new(PassState {
            render_target,
            node,
            previous_texture_nodes: RefCell::new(HashMap::new()),
            mrt: RefCell::new(None),
            texture_nodes: RefCell::new(texture_nodes),
            view_z_nodes: RefCell::new(HashMap::new()),
            linear_depth_nodes: RefCell::new(HashMap::new()),
            depth_scope: Cell::new(false),
            camera_near,
            camera_far,
            auto_clear_depth: options.auto_clear_depth,
            samples: options.samples,
            owns_depth_texture: options.depth_buffer && options.depth_texture.is_none(),
            layers: RefCell::new(None),
            size_divisor: std::cell::Cell::new(1),
            resolution_scale: Cell::new(1.0),
            render_object_function: RefCell::new(None),
            opaque: Cell::new(true),
            transparent: Cell::new(true),
            lighting_enabled: Cell::new(true),
            context_shadow: RefCell::new(None),
            context_ao: RefCell::new(None),
            scene: RefCell::new(None),
        }));
        // `PassTextureNode.passNode`: a draw that binds one of the pass's
        // textures has the pass among its update-before nodes. The depth
        // attachment only when it is this pass's own: a pass rendering into
        // another's depth must not be taken for its producer.
        pass.link(pass.0.render_target.texture().id());
        if pass.0.owns_depth_texture {
            pass.link(pass.depth_texture().id());
        }
        pass
    }

    /// Register `texture_id` as filled by this pass's `updateBefore()`.
    fn link(&self, texture_id: usize) {
        crate::nodes::frame::register_texture_update(texture_id, &self.0);
    }

    /// `passNode.scene = scene; passNode.camera = camera` — what the pass
    /// renders from `updateBefore()`.
    pub fn set_scene(&self, scene: SceneRef, camera: CameraRef) {
        *self.0.scene.borrow_mut() = Some((scene, camera));
    }

    /// `PixelationPassNode.pixelSize = n` — the render target becomes
    /// `floor( drawingBuffer / n )` on the next render. Crate-private: only
    /// [`PixelationPassNode`](crate::nodes::display::PixelationPassNode)
    /// overrides `setSize()` in three.js.
    pub(crate) fn set_size_divisor(&self, divisor: u32) {
        self.size_divisor.set(divisor);
    }

    /// `passNode.setResolutionScale( resolutionScale )` — the render target
    /// becomes `Math.floor( drawingBuffer * resolutionScale )` on the next
    /// render. `RetroPassNode` renders at a quarter of the canvas this way.
    pub fn set_resolution_scale(&self, resolution_scale: f64) {
        self.resolution_scale.set(resolution_scale);
    }

    /// `passNode.getResolutionScale()`.
    pub fn resolution_scale(&self) -> f64 {
        self.resolution_scale.get()
    }

    /// Install `function` on the renderer for the length of every render of
    /// this pass — `renderer.setRenderObjectFunction( … )` around
    /// `super.updateBefore( frame )`, with the previous function put back
    /// after.
    pub(crate) fn set_render_object_function(
        &self,
        function: Option<Rc<dyn super::RenderObjectFunction>>,
    ) {
        *self.render_object_function.borrow_mut() = function;
    }

    /// The pass's depth attachment, sampled at `coord` — the tap
    /// `getTextureNode( 'depth' ).sample( coord )` makes.
    pub fn depth_texture_node_at(&self, coord: NodeRef) -> NodeRef {
        crate::nodes::tsl::pass_depth_texture_uv(&self.depth_texture(), coord)
    }

    /// `passNode.setLayers( layers )` — the camera layer mask this pass renders
    /// with. `Layers::default()` (layer 0 only) is what `webgpu_deferred`'s
    /// opaque and transparent passes set, to keep the resolve quad on layer 2
    /// out of them.
    pub fn set_layers(&self, layers: Layers) {
        *self.layers.borrow_mut() = Some(layers);
    }

    /// `passNode.opaque` — `false` skips the opaque half of the render list,
    /// and with it the skybox.
    pub fn set_opaque(&mut self, opaque: bool) {
        self.0.opaque.set(opaque);
    }

    /// `passNode.transparent`.
    pub fn set_transparent(&mut self, transparent: bool) {
        self.0.transparent.set(transparent);
    }

    /// `passNode.lighting = new Lighting(); passNode.lighting.enabled = false`
    /// — the pass renders every material with an empty light list.
    pub fn set_lighting_enabled(&mut self, enabled: bool) {
        self.0.lighting_enabled.set(enabled);
    }

    /// `passNode.contextNode = builtinShadowContext( shadow, light )` — every
    /// material this pass draws that receives `light`'s shadow multiplies
    /// `shadow` (a `float` node, typically another pass's texture read at
    /// `screenUV`) into that light's colour, after the shadow map's own
    /// factor: three's `getShadow` returns `shadowColorNode.mul( shadow )`
    /// for that light and every other light's `shadowColorNode` untouched.
    ///
    /// Like three's, the hook only runs where `AnalyticLightNode.setupShadow()`
    /// does — `light.castShadow`, `object.receiveShadow` and
    /// `renderer.shadowMap.enabled` — so an object that receives no shadow
    /// map receives none of `shadow` either.
    ///
    /// `webgpu_postprocessing_sss`: `scenePass.contextNode =
    /// builtinShadowContext( sssPass.getTextureNode().sample( screenUV ).r,
    /// dirLight )`.
    ///
    /// The node is part of each receiving material's program key, so
    /// replacing it builds new programs; keep one node for the pass's
    /// lifetime.
    pub fn set_context_shadow(&self, shadow: NodeRef, light: &ObjectRef) {
        *self.0.context_shadow.borrow_mut() = Some(ShadowContext {
            light: light.clone(),
            shadow,
        });
    }

    /// `passNode.contextNode = null` after a
    /// [`set_context_shadow`](Self::set_context_shadow): the page's
    /// "Shadow Maps only" output.
    pub fn clear_context_shadow(&self) {
        *self.0.context_shadow.borrow_mut() = None;
    }

    /// `passNode.contextNode = builtinAOContext( ao )` — every
    /// non-transparent material this pass draws multiplies `ao` (a `float`
    /// node, typically another pass's texture read at `screenUV`) into its
    /// `AmbientOcclusion`, on top of its own `aoMap` when it has one. The
    /// lighting models then occlude their indirect light by it, exactly as
    /// they would by an `aoMap`.
    ///
    /// `webgpu_postprocessing_ao`:
    /// `scenePass.contextNode = builtinAOContext( aoPass.getTextureNode()
    /// .sample( screenUV ).r )`.
    ///
    /// The node is part of each material's program key, so replacing it
    /// builds new programs; keep one node for the pass's lifetime.
    pub fn set_context_ao(&self, ao: NodeRef) {
        *self.0.context_ao.borrow_mut() = Some(crate::materials::AoContext { node: ao, gi: None });
    }

    /// `builtinGIContext( ao, gi )`. Opaque materials receive diffuse
    /// irradiance in addition to the ambient occlusion context.
    pub fn set_context_gi(&self, ao: NodeRef, gi: NodeRef) {
        *self.0.context_ao.borrow_mut() = Some(crate::materials::AoContext::with_gi(ao, gi));
    }

    /// `passNode.getTexture( 'depth' )` — the pass's own depth attachment.
    ///
    /// Three seeds `_textures[ 'depth' ]` in the constructor when the target
    /// has a depth buffer and throws from `getTexture()` for any other pass;
    /// this panics for a colour-only pass, as in Three.js.
    pub fn depth_texture(&self) -> DepthTexture {
        self.render_target
            .depth_texture()
            .expect("three-rs: a colour-only PassNode has no DepthTexture")
    }

    /// `passNode.getViewZNode( name )` — the depth attachment read back as a
    /// view-space z.
    ///
    /// `perspectiveDepthToViewZ( getTextureNode( name ), cameraNear,
    /// cameraFar )`. Only `'depth'` exists as a name here: a custom depth
    /// output would be an extra colour attachment, which no ported page asks
    /// for.
    pub fn view_z_node(&self, name: &str) -> NodeRef {
        if let Some(node) = self.view_z_nodes.borrow().get(name) {
            return node.clone();
        }
        assert_eq!(
            name, DEPTH_ATTACHMENT,
            "three-rs: PassNode::view_z_node only knows the 'depth' output"
        );
        let node = perspective_depth_to_view_z(
            pass_depth_texture(&self.depth_texture()),
            self.camera_near.0.clone(),
            self.camera_far.0.clone(),
        );
        self.view_z_nodes
            .borrow_mut()
            .insert(name.to_string(), node.clone());
        node
    }

    /// `passNode.getLinearDepthNode( name )` — [`view_z_node`](Self::view_z_node)
    /// as `viewZToOrthographicDepth( viewZ, cameraNear, cameraFar )`: `0` at
    /// the near plane, `1` at the far one, linear in between.
    pub fn linear_depth_node(&self, name: &str) -> NodeRef {
        if let Some(node) = self.linear_depth_nodes.borrow().get(name) {
            return node.clone();
        }
        let node = view_z_to_orthographic_depth(
            self.view_z_node(name),
            self.camera_near.0.clone(),
            self.camera_far.0.clone(),
        );
        self.linear_depth_nodes
            .borrow_mut()
            .insert(name.to_string(), node.clone());
        node
    }

    /// `passNode.setMRT( mrt )`.
    ///
    /// The names the MRT writes are *not* what creates the attachments —
    /// `getTextureNode( name )` is, exactly as in three.js, where
    /// `MRTNode.setup()` silently drops an output whose name is not among
    /// `renderTarget.textures`. `webgpu_postprocessing_bloom_selective` asks
    /// for `getTextureNode( 'bloomIntensity' )` and so gets the second
    /// attachment; a page that set the MRT and never sampled the extra output
    /// would render single-attachment, in three.js too.
    pub fn set_mrt(&self, mrt: MrtNode) {
        *self.mrt.borrow_mut() = Some(mrt);
    }

    /// `passNode.getMRT()`.
    pub fn mrt(&self) -> Option<MrtNode> {
        self.mrt.borrow().clone()
    }

    /// `passNode.getTextureNode( name )` — the node for one named colour
    /// attachment, creating the attachment on first ask
    /// (`PassNode.getTexture()`).
    ///
    /// Unlike [`PassNode::node`] this is **one** var, not two: a
    /// `PassTextureNode` is what the graph holds, and the `PassNode` it builds
    /// from its own `setup()` is then built only that once — `hasDependencies`
    /// is false, so `TempNode` gives it no var of its own. `pass( scene, camera )`
    /// used directly is the case with two, because there the graph holds the
    /// `PassNode` as well and its usage count reaches two.
    ///
    /// `getTextureNode()` with no argument is that direct use,
    /// [`PassNode::node`]; `getTextureNode( 'output' )` is this, on the same
    /// `renderTarget.textures[ 0 ]`.
    pub fn texture_node(&self, name: &str) -> NodeRef {
        if let Some(node) = self.texture_nodes.borrow().get(name) {
            return node.clone();
        }
        // `PassNode`'s constructor seeds `_textures.depth` with the depth
        // attachment, so `getTextureNode( 'depth' )` is a tap on *that* and
        // not a new colour attachment. `webgpu_deferred`'s resolve material
        // reads it for both its `discard` and its `depthNode`.
        if name == DEPTH_ATTACHMENT {
            let node = pass_depth_texture(&self.depth_texture());
            self.texture_nodes
                .borrow_mut()
                .insert(name.to_string(), node.clone());
            return node;
        }
        let texture = if name == crate::renderer::OUTPUT_ATTACHMENT {
            self.render_target.texture()
        } else {
            self.render_target.add_texture(name)
        };
        self.link(texture.id());
        let node = texture_uv(&texture, uv());
        self.texture_nodes
            .borrow_mut()
            .insert(name.to_string(), node.clone());
        node
    }

    /// `passNode.getPreviousTextureNode( name )` — the node for the frame
    /// *before* this one on that output.
    ///
    /// `PassNode.updateBefore()` calls `toggleTexture()` for every name that
    /// has one **before** it renders, so on the very first frame the scene is
    /// drawn into one of the pair and the node named "previous" points at the
    /// other, which nothing has ever rendered into: a zero-initialised
    /// texture. `webgpu_postprocessing_difference` grades exactly that frame,
    /// so its `|previous − current|` is `|0 − current|` and the whole image is
    /// a saturated version of the box. Rendering the previous buffer, or
    /// swapping in the other order, is a different picture.
    pub fn previous_texture_node(&self, name: &str) -> NodeRef {
        if let Some(node) = self.previous_texture_nodes.borrow().get(name) {
            return node.clone();
        }
        // `if ( this._textureNodes[ name ] === undefined ) this.getTextureNode(
        // name );` — the attachment has to exist before its shadow does.
        let _ = self.texture_node(name);
        let texture = self.render_target.add_previous_texture(name);
        self.link(texture.id());
        let node = texture_uv(&texture, uv());
        self.previous_texture_nodes
            .borrow_mut()
            .insert(name.to_string(), node.clone());
        node
    }

    /// `passNode.getTexture( name )`.
    pub fn texture_named(&self, name: &str) -> crate::textures::Texture {
        self.render_target.add_texture(name)
    }

    /// The pass used as a value — `PassNode.setup()`: the colour texture
    /// (`getTextureNode()`), or for a [`depth_pass`] the linear depth
    /// (`getLinearDepthNode()`).
    pub fn node(&self) -> NodeRef {
        if self.depth_scope.get() {
            self.linear_depth_node(DEPTH_ATTACHMENT)
        } else {
            self.node.clone()
        }
    }

    /// `pass( … ).context( { getUV: () => coord } )` — the pass used as a
    /// value, tapped at `coord` instead of the default `uv()`. The same
    /// spelling as `RttNode::sample`, `SsaoNode::sample` and
    /// `SssNode::sample`: the output texture read at the caller's uv.
    ///
    /// Three reaches this through the builder context: `TextureNode.setup()`
    /// asks `builder.context.getUV` for a tap that has no uv of its own, so a
    /// `.context( { getUV } )` around the pass moves its tap. The port fixes
    /// a tap's uv when the tap is made (`texture()` reads the context at
    /// construction, not at build; #352 is the general fix), so this is the
    /// narrow spelling: a second tap on the same output texture at the uv the
    /// caller gives. The nested render is keyed by that texture
    /// (`register_texture_update`), so a draw that samples this tap fires the
    /// pass exactly as one that samples [`node`](Self::node) does.
    ///
    /// The tap is the texture node alone, not a `TempNode` var over it as
    /// [`node`](Self::node) is: three's `ContextNode` is no `TempNode`, and
    /// the `PassNode` under it is read once, so its dump has the one var
    /// `TextureNode.generate()` makes (`nodeVar0 = textureSample( … );
    /// DiffuseColor = nodeVar0;`).
    ///
    /// `webgpu_portal` is the caller: a plane's `colorNode` is a pass of a
    /// second scene read at `screenUV`, so the portal shows that scene as if
    /// seen through the plane.
    pub fn sample(&self, coord: NodeRef) -> NodeRef {
        assert!(
            !self.depth_scope.get(),
            "three-rs: sample() is for a colour pass; a depth_pass() has no uv"
        );
        texture_uv(&self.render_target.texture(), coord)
    }

    /// `pass( … ).a` — the `a` of [`node`](Self::node), so a [`depth_pass`]
    /// swizzles its linear depth as three's `PassNode` in depth scope does.
    pub fn a(&self) -> NodeRef {
        self.node().a()
    }

    /// `renderTarget.texture`.
    pub fn texture(&self) -> crate::textures::Texture {
        self.render_target.texture()
    }

    /// `passNode.renderTarget` — the accumulator an `SSAAPassNode` clones and
    /// then draws into. `pub(crate)` because a `RenderTarget` is a handle and
    /// handing one out would let an application render into a pass's target
    /// behind its back.
    pub(crate) fn render_target(&self) -> &RenderTarget {
        &self.render_target
    }

    /// The render a pass's explicit `render()` used to do, before it was
    /// removed in 0.2.0 (`docs/api.md` decision 10): for the passes that
    /// wrap a `PassNode` and render it themselves (`SsaaPassNode`'s samples,
    /// the toon outline).
    pub(crate) fn render_scene(
        &self,
        renderer: &mut Renderer,
        scene: &mut Scene,
        camera: &mut dyn RenderCamera,
    ) {
        let (near, far) = (camera.near(), camera.far());
        self.0.render_with(renderer, near, far, |renderer| {
            renderer.render(scene, camera)
        });
    }

    /// `PassNode.updateBefore()`'s bracket — the target sized to the
    /// drawing buffer, its samples, the previous textures, `cameraNear` /
    /// `cameraFar`, `setRenderTarget()` / `setMRT()` and their restore —
    /// around a render of the caller's: `StereoPassNode`'s two eyes.
    pub(crate) fn render_with(
        &self,
        renderer: &mut Renderer,
        near: f64,
        far: f64,
        render: impl FnOnce(&mut Renderer),
    ) {
        self.0.render_with(renderer, near, far, render);
    }
}

impl PassState {
    /// `PassNode.updateBefore( frame )`: size the target to the drawing buffer,
    /// then `renderer.setRenderTarget( this.renderTarget ); renderer.render(
    /// this.scene, this.camera )` with the previous target restored after.
    ///
    /// `render` is the `renderer.render( this.scene, this.camera )` call, so
    /// that a pass holding its scene in a `RefCell` can render it through a
    /// shared borrow (see [`update_before`](NodeUpdate::update_before)).
    /// `OITPassNode` renders twice inside it.
    pub(crate) fn render_with(
        &self,
        renderer: &mut Renderer,
        near: f64,
        far: f64,
        render: impl FnOnce(&mut Renderer),
    ) {
        let (width, height) = renderer.drawing_buffer_size();
        // `PixelationPassNode.setSize()`: `Math.floor( size / pixelSize )`
        // before `PassNode.setSize()` — a divisor of 1 is `PassNode`'s own.
        let divisor = self.size_divisor.get().max(1);
        let (width, height) = (width / divisor, height / divisor);
        // `PassNode.setSize()`: `Math.floor( this._width *
        // this._resolutionScale )`, where `updateBefore()` has set `_width`
        // from `renderer.getDrawingBufferSize()`, which carries the pixel
        // ratio. Kept at one texel or more: a zero-sized target is invalid
        // in wgpu, where three's WebGPU backend would fail the frame.
        let scale = self.resolution_scale.get();
        let (width, height) = if scale == 1.0 {
            (width, height)
        } else {
            (
                ((f64::from(width) * scale).floor() as u32).max(1),
                ((f64::from(height) * scale).floor() as u32).max(1),
            )
        };
        self.render_target
            .set_size_keeping_depth(width, height, !self.owns_depth_texture);
        // `PassNode.setup()`: `renderTarget.samples = renderer.samples`.
        self.render_target
            .set_samples(self.samples.unwrap_or_else(|| renderer.samples()));

        // `for ( const name in this._previousTextures ) this.toggleTexture(
        // name );` — before the render, not after.
        for name in self.previous_texture_nodes.borrow().keys() {
            self.render_target.toggle_texture(name);
        }

        // `this._cameraNear.value = camera.near; this._cameraFar.value =
        // camera.far;`
        self.camera_near.1.set(vec![near]);
        self.camera_far.1.set(vec![far]);

        // `const currentRenderTarget = renderer.getRenderTarget()` and the
        // rest of the save, restored when the scope drops.
        let mut renderer = renderer.save_state();

        renderer.set_render_target(Some(self.render_target.clone()));
        renderer.set_mrt(self.mrt.borrow().clone());
        renderer.auto_clear_depth = self.auto_clear_depth;
        renderer.opaque = self.opaque.get();
        renderer.transparent = self.transparent.get();
        renderer.lighting_enabled = self.lighting_enabled.get();
        // `renderer.contextNode = context( { ...renderer.contextNode
        // .getFlowContextData(), ...this.contextNode.getFlowContextData() } )`
        // — the pass's `getShadow` and `getAO` each win over an outer one,
        // and an outer one survives a pass that sets none.
        if let Some(shadow) = self.context_shadow.borrow().clone() {
            renderer.context_shadow = Some(shadow);
        }
        if let Some(ao) = self.context_ao.borrow().clone() {
            renderer.context_ao = Some(ao);
        }
        renderer.camera_layers = *self.layers.borrow();
        if let Some(function) = self.render_object_function.borrow().clone() {
            renderer.render_object_function = Some(function);
        }

        render(&mut renderer);
    }
}

impl NodeUpdate for PassState {
    /// `this.updateBeforeType = NodeUpdateType.FRAME`.
    fn update_before_type(&self) -> NodeUpdateType {
        NodeUpdateType::Frame
    }

    /// `PassNode.updateBefore( frame )`. A pass with no scene has nothing to
    /// render, and does not count, so it is tried again at the next draw.
    ///
    /// The scene and camera are borrowed shared, not mutably: a pass's scene
    /// can draw a material that samples another pass over the same scene
    /// (the deferred page's resolve quad reads the opaque pass), and that
    /// nested render borrows them again while the outer one holds them.
    fn update_before(&self, renderer: &mut Renderer) -> bool {
        let Some((scene, camera)) = self.scene.borrow().clone() else {
            return false;
        };
        let (near, far) = {
            let camera = camera.borrow();
            (camera.near(), camera.far())
        };
        self.render_with(renderer, near, far, |renderer| {
            renderer.render(&scene.borrow(), &camera)
        });
        true
    }

    /// `PassNode.setup()`: `renderTarget.samples = renderer.samples`, ahead
    /// of the pass's own render. A material that binds this pass's depth
    /// texture (`getViewZNode()`) is built on the same call that discovers
    /// the binding (`docs/nodes.md` §57.5), so the multisample flag the
    /// builder reads has to be right before `updateBefore()` ever runs, not
    /// after — this is what three's `setup()` does during graph analysis
    /// and `render_with` alone cannot reproduce.
    fn sync_before_build(&self, samples: u32) {
        self.render_target
            .set_samples(self.samples.unwrap_or(samples));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fog_pass_can_disable_msaa_while_the_scene_inherits_it() {
        for (samples, expected) in [(None, 4), (Some(0), 0), (Some(1), 1)] {
            let pass = PassNode::new_with_options(PassOptions {
                samples,
                ..PassOptions::default()
            });
            pass.sync_before_build(4);
            assert_eq!(pass.render_target().samples(), expected);
        }
    }

    /// `dump-difference/dump.json` has two quad bind groups: 63, built with
    /// the previous node on texture 4, and 64 — the one pass 0 actually binds
    /// — with the current node on texture 4 (the rendered target) and the
    /// previous node on texture 59, which no pass ever writes. So the two
    /// nodes name two different textures, and only one of them is an
    /// attachment.
    ///
    /// No GPU: this is the target's own bookkeeping, before any render.
    #[test]
    fn the_previous_texture_is_never_a_colour_attachment() {
        let pass = PassNode::new();
        let current = pass.texture_node(OUTPUT_ATTACHMENT);
        let previous = pass.previous_texture_node(OUTPUT_ATTACHMENT);

        assert_ne!(current.key(), previous.key());

        let attachments: Vec<usize> = pass
            .render_target()
            .textures()
            .iter()
            .map(|texture| texture.id())
            .collect();
        assert_eq!(attachments.len(), 1);
        assert_eq!(attachments[0], pass.render_target().texture().id());

        let shadow = pass.render_target().add_previous_texture(OUTPUT_ATTACHMENT);
        assert!(!attachments.contains(&shadow.id()));
    }

    /// Both accessors are memoised, so a page that asks twice composes one
    /// node and the builder sees one texture — `_textureNodes` /
    /// `_previousTextureNodes`.
    #[test]
    fn the_texture_nodes_are_memoised() {
        let pass = PassNode::new();
        assert_eq!(
            pass.texture_node(OUTPUT_ATTACHMENT).key(),
            pass.texture_node(OUTPUT_ATTACHMENT).key()
        );
        assert_eq!(
            pass.previous_texture_node(OUTPUT_ATTACHMENT).key(),
            pass.previous_texture_node(OUTPUT_ATTACHMENT).key()
        );
    }
}
