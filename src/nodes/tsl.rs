//! Port of `three.js/src/nodes/tsl/` plus the accessor modules TSL re-exports
//! (`Position`, `Normal`, `Camera`, `Object3DNode`, `MaterialNode`, `UV`,
//! `TextureNode`, `Oscillators`, `ColorAdjustment`, …).
//!
//! JS property access becomes a method call (`.rgb()`, `.x()`), and the
//! accessor singletons become zero-argument functions, so ported example code
//! still reads like the original:
//!
//! ```ignore
//! hue(saturation(tex.rgb(), mouse.x().one_minus()), mouse.y())
//! ```

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::builder::{current_context, push_context};
use super::node::{
    BufferNode, BufferSource, Builtin, ContextValue, CustomNode, FnDef, InstanceBuffer, Lazy,
    LiveValue, Node, NodeRef, Object3DScope, SampleMode, SettableValue, Type, UniformGroup,
    UniformNode, UniformSource, VarDef, VaryingDef,
};
use crate::materials::{MeshBasicNodeMaterial, Side};
use crate::math::{Color, Matrix3};
use crate::textures::{
    CubeDepthTexture, CubeTexture, DataArrayTexture, DataTexture, DepthTexture, Texture,
};

pub use super::node::{Interpolation, TextureSource};

mod depth_aware_blur;
mod gpgpu;
mod lighting;
mod rnoise;
mod specular_helpers;
mod utils;
mod wrappers;
pub use depth_aware_blur::depth_aware_blur;
pub use gpgpu::*;
pub use lighting::*;
pub use rnoise::*;
pub use specular_helpers::*;
pub use utils::*;
pub use wrappers::*;

// ---------------------------------------------------------------------------
// sub-builds and the build context (`docs/nodes.md` §7)
// ---------------------------------------------------------------------------

/// Cache key shared by every cache below that holds a node reading
/// `normalView`: `(sub_build_layer, normal_value_id, flat_shading,
/// material_side)`. The flat-shading flag belongs in it because
/// `normalViewGeometry` reads it and `negateOnBackSide()` is skipped when it
/// is set, so two materials that differ only there must not share a cached
/// node; the side is there for the same reason. The fifth flag is
/// `builder.geometry.hasAttribute( 'tangent' )`, which picks the attribute
/// tangent frame over the derivative one.
type NormalViewKey = (
    Option<&'static str>,
    Option<usize>,
    bool,
    Side,
    bool,
    Option<usize>,
);

/// `overrideNodes( [ [ target, value ], … ] )` — `OverrideContextNode.js`.
///
/// Three keys the overrides on the *node objects* `positionView`,
/// `positionViewDirection` and `normalView`, and `Node.getShared()` swaps the
/// replacement in the first time the build reaches one, so every later use is
/// the replacement inlined. This port's TSL is eager and those three accessors
/// are functions, so the map is a struct of the three the ladder needs and the
/// accessors read it directly. See `docs/nodes.md` §27.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct OverrideNodes {
    /// Replaces `positionView` for the material's whole setup.
    pub position_view: Option<NodeRef>,
    /// Replaces `positionViewDirection` for the material's whole setup.
    pub position_view_direction: Option<NodeRef>,
    /// Replaces `normalView` for the material's whole setup.
    pub normal_view: Option<NodeRef>,
}

impl std::hash::Hash for OverrideNodes {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        for node in [
            &self.position_view,
            &self.position_view_direction,
            &self.normal_view,
        ] {
            node.as_ref().map(|n| n.key()).hash(state);
        }
    }
}

/// Install an [`OverrideNodes`] for the duration of one material's setup —
/// `renderer.contextNode` / `material.contextNode` in three, which live for
/// exactly that long.
pub(crate) fn with_override_nodes<R>(
    overrides: Option<&OverrideNodes>,
    f: impl FnOnce() -> R,
) -> R {
    let _overrides = push_context(|cx| cx.override_nodes = overrides.cloned());
    f()
}

/// The override for one of the three accessors, or `None` outside an override
/// context.
fn override_node(pick: fn(&OverrideNodes) -> &Option<NodeRef>) -> Option<NodeRef> {
    current_context(|cx| cx.override_nodes.as_ref().and_then(|o| pick(o).clone()))
}

thread_local! {
    /// `normalViewGeometry`'s node per flat-shading flag — the stand-in for
    /// three.js' per-build `nodeData`, which gives the two forms of the
    /// accessor's `Fn( … ).once()` separate cache entries.
    static NORMAL_VIEW_GEOMETRY: RefCell<HashMap<bool, NodeRef>> = RefCell::new(HashMap::new());
    /// `normalView`'s node per (layer, normal value) — the stand-in for
    /// three.js' per-build `nodeData` plus its `subBuildsCache`.
    static NORMAL_VIEW: RefCell<HashMap<NormalViewKey, NodeRef>> =
        RefCell::new(HashMap::new());
    /// `tangentView` / `bitangentView`, keyed the same way.
    static TANGENT_VIEW: RefCell<HashMap<NormalViewKey, (NodeRef, NodeRef)>> =
        RefCell::new(HashMap::new());
    /// `normalWorld`, keyed the same way: it reads `normalView`, so a plain
    /// singleton would bake in whichever material was built first and then
    /// re-assign `normalView` from the geometric normal in every later one.
    static NORMAL_WORLD: RefCell<HashMap<NormalViewKey, NodeRef>> =
        RefCell::new(HashMap::new());
    /// `positionView` / `modelViewProjection` per context value — three.js' own
    /// `Fn( … ).once()` cache is per build, so a second material in the same
    /// process must not inherit the first one's node.
    static POSITION_VIEW: RefCell<HashMap<Option<usize>, (NodeRef, NodeRef)>> =
        RefCell::new(HashMap::new());
}

/// `NodeBuilder.getSubBuildProperty( name )`: inside a layer a var's name is
/// prefixed with the layer's, which is where `NORMAL_normalView` comes from.
fn sub_build_name(name: &str) -> String {
    match current_context(|cx| cx.sub_build) {
        Some(layer) => format!("{layer}_{name}"),
        None => name.to_string(),
    }
}

/// `context( node, { … } )` — `ContextNode.js`. `node` is built with
/// `value`'s keys merged into `builder.context`, and the keys in force before
/// are restored after it.
///
/// What reads the keys is whatever is *set up* while `node` is being built: an
/// inlined `Fn()`'s body ([`range_fog_factor`] reads `getViewZ`) or a
/// [`CustomNode::setup`]. A node already built when `context` is called was
/// set up under the context of its own construction, as a JS node that has
/// already been built once keeps its `nodeData`. See `docs/nodes.md` §45.
pub fn context(node: impl Into<NodeRef>, value: ContextValue) -> NodeRef {
    NodeRef::new(Node::Context {
        node: node.into(),
        value: Rc::new(value),
    })
}

/// `replaceDefaultUV( callback, node )` — `ContextNode.js`: `node` built with
/// `getUV` in the context, so that every texture tap in it that has no uv of
/// its own reads `uv` instead of `uv()`.
///
/// The taps that honour it are the ones whose uv is decided when they are
/// built, not when they are made: a [`CustomNode`] that asks
/// `builder.context( "getUV" )` — the
/// [`RetroPassNode`](crate::nodes::display::RetroPassNode)'s texture, which is
/// what `webgpu_postprocessing_retro` wraps — and a [`texture`] call made
/// inside one's `setup`. A tap already made, `pass( … )`'s among them, has its
/// uv. Three's `callback` may be a function of the texture node; the port
/// takes the uv itself, which is what `() => uv` amounts to. See
/// `docs/nodes.md` §79.
pub fn replace_default_uv(uv: impl Into<NodeRef>, node: impl Into<NodeRef>) -> NodeRef {
    context(node, ContextValue::new().set("getUV", uv))
}

/// `isolate( node )` — `IsolateNode.js`: `node` is built in a `NodeCache` of
/// its own whose parent is the current one. A node that the subgraph reaches
/// for the first time is counted, set up and declared there, so the same node
/// reached again outside is a stranger to it; a node already known outside
/// is shared. `cache( node, false )`, the deprecated parentless form, is not
/// ported.
pub fn isolate(node: impl Into<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Isolate { node: node.into() })
}

/// `new MyNode( … )` for a [`CustomNode`] defined outside the crate.
pub fn custom(node: impl CustomNode + 'static) -> NodeRef {
    NodeRef::new(Node::Custom(Rc::new(node)))
}

/// `subBuild( node, name )` — build `f`'s nodes inside the named layer.
fn in_sub_build<R>(layer: &'static str, f: impl FnOnce() -> R) -> R {
    let _layer = push_context(|cx| cx.sub_build = Some(layer));
    f()
}

/// Install the material's `normalNode` as `builder.context.setupNormal` for the
/// duration of `f` — `NodeMaterial.setup()` does exactly this before flowing
/// either stage. Returns what `f` returns.
pub(crate) fn with_material_normal<R>(
    normal: Option<NodeRef>,
    flat_shading: bool,
    side: Side,
    f: impl FnOnce() -> R,
) -> R {
    let _material = push_context(|cx| {
        cx.setup_normal = normal;
        cx.flat_shading = flat_shading;
        cx.material_side = side;
    });
    f()
}

/// `builder.geometry.hasAttribute( 'tangent' )` for the whole of one
/// material's setup — installed at the top of `NodeMaterial.setup()`, because
/// the material's own normal node is built before the flow starts and already
/// reads the TBN frame.
pub(crate) fn with_tangent_attribute<R>(has_tangent: bool, f: impl FnOnce() -> R) -> R {
    let _tangent = push_context(|cx| cx.has_tangent = has_tangent);
    f()
}

/// `builder.camera.isOrthographicCamera` for the whole of one material's
/// setup. Three reads `builder.camera` directly; the port's flow is built
/// before the builder exists, so the renderer hands the camera's kind down
/// through `SetupContext::orthographic` and this installs it.
pub(crate) fn with_orthographic_camera<R>(orthographic: bool, f: impl FnOnce() -> R) -> R {
    let _camera = push_context(|cx| cx.orthographic_camera = orthographic);
    f()
}

/// `builder.material.side` alone, for the window in which
/// `NodeMaterial.setupNormal()` builds the material's normal node. three.js
/// calls `setupNormal()` lazily from inside the build, so the side is already
/// in scope there; the port builds the node up front and so has to open the
/// scope explicitly, or a `DoubleSide` material's TBN frame would be built
/// front-sided and then cached.
pub(crate) fn with_material_side<R>(side: Side, f: impl FnOnce() -> R) -> R {
    let _side = push_context(|cx| cx.material_side = side);
    f()
}

/// `negateOnBackSide( vector )` — `FrontFacingNode.js`. A back-sided material
/// inverts the vector outright; a double-sided one scales it by
/// `faceDirection`, so only the back-facing fragments flip. `normalView` and
/// the tangent frame both go through it, which is why a `DoubleSide` material's
/// dump multiplies three vectors by the same `( f32( isFront ) * 2 - 1 )`.
fn negate_on_back_side(vector: NodeRef) -> NodeRef {
    match current_context(|cx| cx.material_side) {
        Side::Front => vector,
        Side::Back => vector.mul(float(-1.0)),
        Side::Double => vector.mul(face_direction()),
    }
}

/// `directionToFaceDirection( vector )` — `FrontFacingNode.js`, the r185
/// deprecated name of `negateOnBackSide()`: `vector` as is for a front-sided
/// material, negated for a back-sided one, and scaled by `faceDirection` for
/// a double-sided one.
///
/// Three reads `builder.material.side` while it builds; the port builds the
/// node before any material is in scope, so the caller passes the side
/// (`docs/nodes.md` §68.3).
pub fn direction_to_face_direction(vector: NodeRef, side: Side) -> NodeRef {
    match side {
        Side::Front => vector,
        Side::Back => vector.mul(float(-1.0)),
        Side::Double => vector.mul(face_direction()),
    }
}

/// `builder.context.setupPositionView = () => this.setupPositionView( builder )`
/// (`NodeMaterial.js:472`), installed for the whole of the material's setup.
/// `SpriteNodeMaterial` is the only override the ladder needs, and it returns a
/// **`vec4`** rather than the base class' `vec3`, which is why `v_positionView`
/// is `vec4<f32>` in the galaxy dump.
pub(crate) fn with_material_position_view<R>(value: Option<NodeRef>, f: impl FnOnce() -> R) -> R {
    let _position_view = push_context(|cx| cx.setup_position_view = value);
    f()
}

/// `positionView` and `modelViewProjection`, built together because both hang
/// off the same `builder.context` entry.
fn position_view_pair() -> (NodeRef, NodeRef) {
    let value = current_context(|cx| cx.setup_position_view.clone());
    let key = value.as_ref().map(|v| v.key());
    if let Some(pair) = POSITION_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return pair;
    }
    // `NodeMaterial.setupPositionView()`: `modelViewMatrix.mul( positionLocal ).xyz`.
    let view = value.unwrap_or_else(|| {
        model_view_matrix()
            .mul(vec4_join(vec![position_local(), float(1.0)]))
            .xyz()
    });
    let view = to_varying(Some("v_positionView"), view);
    // `NodeMaterial.setupModelViewProjection()`.
    let mvp = to_varying(
        Some("v_modelViewProjection"),
        camera_projection_matrix().mul(view.clone()),
    );
    let pair = (view, mvp);
    POSITION_VIEW.with(|m| m.borrow_mut().insert(key, pair.clone()));
    pair
}

// ---------------------------------------------------------------------------
// constructors
// ---------------------------------------------------------------------------

fn constant(ty: Type, values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::Const { ty, values })
}

/// `float( x )`.
pub fn float(v: impl Into<f64>) -> NodeRef {
    constant(Type::F32, vec![v.into()])
}

/// `int( x )`.
pub fn int(v: i64) -> NodeRef {
    constant(Type::I32, vec![v as f64])
}

/// `bool( v )` — a `true` / `false` literal.
pub fn boolean(v: bool) -> NodeRef {
    constant(Type::Bool, vec![f64::from(u8::from(v))])
}

/// `vec2( x, y )`.
pub fn vec2(x: impl Into<f64>, y: impl Into<f64>) -> NodeRef {
    constant(Type::Vec2, vec![x.into(), y.into()])
}

/// `vec3( x, y, z )`.
pub fn vec3(x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>) -> NodeRef {
    constant(Type::Vec3, vec![x.into(), y.into(), z.into()])
}

/// `vec3( x )` — the splat form.
pub fn vec3s(x: impl Into<f64>) -> NodeRef {
    let x = x.into();
    constant(Type::Vec3, vec![x, x, x])
}

/// `vec4( x, y, z, w )`.
pub fn vec4(x: impl Into<f64>, y: impl Into<f64>, z: impl Into<f64>, w: impl Into<f64>) -> NodeRef {
    constant(Type::Vec4, vec![x.into(), y.into(), z.into(), w.into()])
}

/// `vec4( node, w )` — `JoinNode`.
pub fn join(ty: Type, args: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Join { args, ty })
}

/// `vec2( a, b )` — `JoinNode` into a `vec2`.
pub fn vec2_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec2, args)
}

/// `vec3( a, b )` where the components add up: `vec3<f32>( x, yz )`.
pub fn vec3_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec3, args)
}

/// `vec4( vec3Node, w )`.
pub fn vec4_join(args: Vec<NodeRef>) -> NodeRef {
    join(Type::Vec4, args)
}

/// `array( […] ).element( i )`'s array half — `QuadMesh`'s `vertexNode`.
pub fn const_array(values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::ConstArray {
        element_ty: Type::F32,
        values,
    })
}

/// `array( [ vec2( … ), … ] )` — a literal array of vectors, `values` holding
/// each element's components in turn. `depthAwareBlend`'s Poisson disk is the
/// one user: `array< vec2<f32>, 8 >( vec2<f32>( 0.493393, 0.394269 ), … )`,
/// indexed by a loop's `i` through [`NodeRef::element_node`].
pub fn const_array_of(element_ty: Type, values: Vec<f64>) -> NodeRef {
    assert_eq!(
        values.len() % element_ty.components().max(1),
        0,
        "three-rs: const_array_of takes whole elements"
    );
    NodeRef::new(Node::ConstArray { element_ty, values })
}

/// `array( [ … ] )` held in a `var<private> nodeVarN : array< f32, N >`.
///
/// Three emits the same literal as [`const_array`] does, but a `TempNode` the
/// flow reads more than once is promoted to a var, and `BloomNode`'s composite
/// reads its five bloom factors five times (`dump/m11`). `Node::ArrayVar` is
/// not a kind the builder promotes on its own, so — as with `radial_blur`'s
/// result — the caller asks for the var.
pub fn array_var(values: Vec<f64>) -> NodeRef {
    NodeRef::new(Node::ArrayVar {
        element_ty: Type::F32,
        values,
    })
}

/// `attribute( name, type )`.
pub fn attribute(name: &'static str, ty: Type) -> NodeRef {
    NodeRef::new(Node::Attribute { name, ty })
}

/// `uniform( value )` — a plain value uniform in the object group.
pub fn uniform_value(ty: Type, values: Vec<f64>) -> NodeRef {
    uniform(UniformSource::Value(values), ty, UniformGroup::Object, None)
}

/// `uniform( value )` whose value can be written between draws:
/// `SSAAPassNode`'s `this.sampleWeight.value = …`. The returned cell is the
/// handle; the node is the graph's view of it and never changes identity, so
/// the eight accumulation draws of a frame share one program.
pub fn uniform_settable(ty: Type, values: Vec<f64>) -> (NodeRef, SettableValue) {
    let cell = SettableValue::new(values);
    let node = uniform(
        UniformSource::Settable(cell.clone()),
        ty,
        UniformGroup::Object,
        None,
    );
    (node, cell)
}

/// A `uniform()` whose value is recomputed from the render object it is about
/// to be drawn for — the whole of a `Node` with `updateType =
/// NodeUpdateType.OBJECT` wrapping a `uniform()`, which is what
/// `webgpu_instance_uniform`'s `InstanceUniformNode` is.
///
/// The callback is three's `update( frame )` with `frame.object`. It runs once
/// per draw, just before the object group's bytes are written, so twelve meshes
/// sharing one material still get twelve different values out of one program.
pub fn uniform_object(
    ty: Type,
    update: impl Fn(&crate::core::Object3D) -> Vec<f64> + 'static,
) -> NodeRef {
    uniform(
        UniformSource::ObjectUpdate(crate::nodes::node::ObjectUpdate::new(update)),
        ty,
        UniformGroup::Object,
        None,
    )
}

/// [`uniform_object`] for a node whose `update( frame )` reads more than
/// `frame.object` — `webgpu_occlusion`'s `OcclusionNode`, which asks
/// `frame.renderer.isOccluded( testObject )`. See [`NodeFrame`].
///
/// [`NodeFrame`]: crate::nodes::NodeFrame
pub fn uniform_frame(
    ty: Type,
    update: impl Fn(&crate::nodes::NodeFrame) -> Vec<f64> + 'static,
) -> NodeRef {
    uniform(
        UniformSource::ObjectUpdate(crate::nodes::node::ObjectUpdate::with_frame(update)),
        ty,
        UniformGroup::Object,
        None,
    )
}

/// `userData( name, inputType )` — `UserDataNode`, a `ReferenceNode` on the
/// render object's own `userData`: an object-group `uniform()` whose value is
/// `object.userData[ name ]`, re-read before every draw
/// (`NodeUpdateType.OBJECT`), so every object sharing the material gets its
/// own value out of one program. `webgpu_sprites` drives each sprite's
/// `rotationNode` with it.
///
/// three's `ReferenceNode` walks a dotted `name` (`'a.b'`) and also accepts an
/// explicit `userData` object in place of the render object's; the ladder uses
/// neither, so the port takes a flat key on the render object. A number or a
/// numeric array is read as the uniform's components; a missing key or any
/// other value reads as zero, where three would write `undefined` and trip
/// over it.
pub fn user_data(name: &str, ty: Type) -> NodeRef {
    let name = name.to_owned();
    let length = ty.components();
    uniform_object(ty, move |object| {
        let mut values = match object.user_data.get(&name) {
            Some(serde_json::Value::Number(n)) => vec![n.as_f64().unwrap_or(0.0)],
            Some(serde_json::Value::Array(items)) => {
                items.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect()
            }
            _ => Vec::new(),
        };
        values.resize(length, 0.0);
        values
    })
}

/// `uniform( value, type )` — the low-level constructor every uniform
/// accessor in this module builds on; `source` says where the renderer reads
/// the value from.
pub fn uniform(
    source: UniformSource,
    ty: Type,
    group: UniformGroup,
    name: Option<&'static str>,
) -> NodeRef {
    NodeRef::new(Node::Uniform(Rc::new(UniformNode {
        source,
        ty,
        group,
        name: std::cell::Cell::new(name),
    })))
}

/// `node.toVar( name )`. The name passes through `sub_build_name()`, so a var
/// declared while a sub-build layer is open takes the layer's prefix.
pub fn to_var(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Var(Rc::new(VarDef {
        name: name.map(sub_build_name),
        value,
        ty,
    })))
}

/// `node.toConst( name )` — a WGSL `let`. Same shape as [`to_var`], but the
/// value is written once where it is declared, so it takes its own
/// `nodeConstN` counter and no `var<private>` declaration.
pub fn to_const(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Let(Rc::new(VarDef {
        name: name.map(sub_build_name),
        value,
        ty,
    })))
}

/// `node.toVarIntent()` — what `pow()`, `mix()` and the other
/// `nodeProxyIntent` functions wrap their result in — for a node that is then
/// assigned to.
///
/// Three's intent var is transparent until an `assign()` targets it: built as
/// a value it is its inner node, and built as an assignment target it becomes
/// a function-scope `var nodeVarN : T = …;` (`NodeVar.local`). The port
/// decides at construction rather than at build, so this is the second form
/// only, and a caller uses it where the JS goes on to `.mulAssign()` (or any
/// other assign) the result of one of those functions — `SkyMesh`'s
/// `Lin.mulAssign( … )` is the first. Everywhere else the plain node already
/// is three's output.
pub fn to_var_intent(value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::VarIntent(Rc::new(VarDef {
        name: None,
        value,
        ty,
    })))
}

/// `toVar( name )` for a var that keeps its name inside a sub-build layer.
/// Three prefixes only the nodes a layer is *tagged on* — the accessors that
/// declare the layer and their ancestors — so a var built inside one of those
/// accessors, like `tangentViewFrame`, stays unprefixed.
fn to_var_untagged(name: &'static str, value: NodeRef) -> NodeRef {
    let ty = value.ty();
    NodeRef::new(Node::Var(Rc::new(VarDef {
        name: Some(name.to_string()),
        value,
        ty,
    })))
}

/// `node.toVarying( name )`.
pub fn to_varying(name: Option<&'static str>, value: NodeRef) -> NodeRef {
    to_varying_with_interpolation(name, value, Interpolation::Default)
}

/// `varying( value, name ).setInterpolation( type, sampling )`. The choice
/// belongs to this varying, so another use of the same input can sample it
/// differently. Perspective interpolation requires floating-point values.
pub fn to_varying_with_interpolation(
    name: Option<&'static str>,
    value: NodeRef,
    interpolation: Interpolation,
) -> NodeRef {
    let ty = value.ty();
    if matches!(
        interpolation,
        Interpolation::PerspectiveCentroid | Interpolation::PerspectiveSample
    ) {
        assert!(
            matches!(ty, Type::F32 | Type::Vec2 | Type::Vec3 | Type::Vec4),
            "three-rs: perspective interpolation requires float scalars or vectors"
        );
    }
    let varying = Rc::new(VaryingDef {
        name,
        value,
        ty,
        flat: matches!(ty, Type::U32 | Type::I32),
    });
    NodeRef::new(match interpolation {
        Interpolation::Default => Node::Varying(varying),
        mode => Node::InterpolatedVarying(varying, mode),
    })
}

/// `outputStruct( ...members )` — `OutputStructNode`, for a material's
/// `outputNode`: the fragment stage writes `members[ i ]` to `@location( i )`,
/// each as its own type. See [`Node::OutputStruct`].
pub fn output_struct(members: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::OutputStruct { members })
}

/// `property( type, name )`.
pub fn property(name: &'static str, ty: Type) -> NodeRef {
    NodeRef::new(Node::Property { name, ty })
}

// ---------------------------------------------------------------------------
// operators
// ---------------------------------------------------------------------------

const COMPARISONS: [&str; 6] = ["==", "!=", "<", "<=", ">", ">="];

/// `&&` / `||` — `OperatorNode` gives them a `bool` result without padding
/// either operand.
const LOGICAL: [&str; 2] = ["&&", "||"];

/// `OperatorNode.getNodeType()` plus the operand padding
/// `NodeBuilder.format()` performs: `mat4 * vec3` becomes
/// `mat4 * vec4( v, 1.0 )`.
fn binary(op: &'static str, a: NodeRef, b: NodeRef) -> NodeRef {
    let (ta, tb) = (a.ty(), b.ty());

    if LOGICAL.contains(&op) {
        return NodeRef::new(Node::Op {
            op,
            a,
            b,
            ty: Type::Bool,
        });
    }

    if COMPARISONS.contains(&op) {
        let n = ta.components().max(tb.components());
        let ty = if n == 1 {
            Type::Bool
        } else {
            Type::vector_of(Type::Bool, n)
        };
        return NodeRef::new(Node::Op { op, a, b, ty });
    }

    // matrix * vector: the result is a vector as wide as the matrix, and a
    // too-short vector is padded with 1.0 (`NodeBuilder.format`).
    if ta.is_matrix() && !tb.is_matrix() && tb.components() > 1 {
        let want = match ta {
            Type::Mat4 => 4,
            Type::Mat2 => 2,
            _ => 3,
        };
        let ty = Type::vector_of(Type::F32, want);
        let b = pad(b, want);
        return NodeRef::new(Node::Op { op, a, b, ty });
    }

    // vector * matrix: the row-vector form three.js uses for inverse-transpose
    // transforms (`vec4( n, 0.0 ) * cameraViewMatrix`).
    // A *scalar* times a matrix is not this: `OperatorNode.generate()` keeps
    // `typeA = 'float'` and scales the matrix (`skinWeight.x * boneMat`), so it
    // must not be padded into a row vector.
    if tb.is_matrix() && !ta.is_matrix() && ta.components() > 1 {
        let want = match tb {
            Type::Mat4 => 4,
            Type::Mat2 => 2,
            _ => 3,
        };
        let ty = Type::vector_of(Type::F32, want);
        let a = pad(a, want);
        return NodeRef::new(Node::Op { op, a, b, ty });
    }

    let ty = if ta.is_matrix() {
        ta
    } else if tb.is_matrix() || tb.components() > ta.components() {
        tb
    } else {
        ta
    };

    NodeRef::new(Node::Op { op, a, b, ty })
}

/// `NodeBuilder.format( snippet, 'vec3', 'vec4' )` — pad with 1.0.
fn pad(node: NodeRef, want: usize) -> NodeRef {
    let have = node.ty().components();
    if have >= want {
        return node;
    }
    let mut args = vec![node];
    for _ in have..want - 1 {
        args.push(float(0.0));
    }
    args.push(float(1.0));
    join(Type::vector_of(Type::F32, want), args)
}

fn math(name: &'static str, args: Vec<NodeRef>, ty: Type) -> NodeRef {
    NodeRef::new(Node::Math { name, args, ty })
}

/// `all( x )` — whether every component of a boolean vector is true.
pub fn all(x: impl Into<NodeRef>) -> NodeRef {
    math("all", vec![x.into()], Type::Bool)
}

/// `mix( a, b, t )`.
pub fn mix(a: impl Into<NodeRef>, b: impl Into<NodeRef>, t: impl Into<NodeRef>) -> NodeRef {
    let (a, b, t) = (a.into(), b.into(), t.into());
    let ty = if b.ty().components() > a.ty().components() {
        b.ty()
    } else {
        a.ty()
    };
    math("mix", vec![a, b, t], ty)
}

/// `dot( a, b )`.
pub fn dot(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math("dot", vec![a.into(), b.into()], Type::F32)
}

/// `cross( a, b )`.
pub fn cross(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    let a = a.into();
    let ty = a.ty();
    math("cross", vec![a, b.into()], ty)
}

/// `refract( i, n, eta )`.
pub fn refract(i: impl Into<NodeRef>, n: impl Into<NodeRef>, eta: impl Into<NodeRef>) -> NodeRef {
    let i = i.into();
    let ty = i.ty();
    math("refract", vec![i, n.into(), eta.into()], ty)
}

/// `ceil( x )`.
pub fn ceil(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("ceil", vec![x], ty)
}

/// `reflect( i, n )`.
pub fn reflect(i: impl Into<NodeRef>, n: impl Into<NodeRef>) -> NodeRef {
    let i = i.into();
    let ty = i.ty();
    math("reflect", vec![i, n.into()], ty)
}

/// `floor( x )`.
pub fn floor(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("floor", vec![x], ty)
}

/// `fract( x )`.
pub fn fract(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("fract", vec![x], ty)
}

/// `sign( x )`.
pub fn sign(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("sign", vec![x], ty)
}

/// `exp2( x )`.
pub fn exp2(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("exp2", vec![x], ty)
}

/// `log2( x )` — `MathNode.LOG2`.
pub fn log2(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("log2", vec![x], ty)
}

/// `log( x )` — the natural logarithm, `MathNode.LOG`.
pub fn log(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("log", vec![x], ty)
}

/// `exp( x )` — `MathNode.EXP`.
pub fn exp(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("exp", vec![x], ty)
}

/// `min( a, b )` as a free function, to match [`max`].
pub fn min_of(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    let a = a.into();
    let ty = a.ty();
    math("min", vec![a, b.into()], ty)
}

/// `length( v )` — a scalar out of any vector.
pub fn length(v: impl Into<NodeRef>) -> NodeRef {
    math("length", vec![v.into()], Type::F32)
}

/// `a.distance( b )` — `MathNode.DISTANCE`, a scalar out of two vectors.
///
/// Both operands are widened to the wider of the two, not to the `f32` result:
/// `screenUV.distance( 0.5 )` is `distance( uv, vec2<f32>( 0.5 ) )`, and the
/// splat of the scalar is what the builder's `distance` arm is for.
pub fn distance(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    math("distance", vec![a.into(), b.into()], Type::F32)
}

/// `TWO_PI` — `three.js/src/nodes/math/MathUtils.js`. A `float` const node, so
/// `TWO_PI.div( 3 )` is emitted as the division, never folded.
pub fn two_pi() -> NodeRef {
    float(std::f64::consts::TAU)
}

/// `rotate( position, rotation )` — `RotateNode.setup()`
/// (`src/nodes/utils/RotateNode.js`), with its default `'XYZ'` order.
///
/// The `vec2` branch:
///
/// ```ignore
/// mat2( cos, sin, sin.negate(), cos ).mul( position )
/// ```
///
/// `cos`/`sin` are one node each, used twice, so both become `nodeVarN` temps.
///
/// The `vec3` branch builds one `mat4` per axis and chains them in the
/// order's letters, `X.mul( Y ).mul( Z ).mul( vec4( position, 1 ) ).xyz`.
/// Every `rotation.x` / `cos( rotation.x )` there is a fresh node in three,
/// so each is emitted inline; only `rotation` itself is shared (twelve uses),
/// which is what makes the builder hoist it into a temp.
pub fn rotate(position: impl Into<NodeRef>, rotation: impl Into<NodeRef>) -> NodeRef {
    let (position, rotation) = (position.into(), rotation.into());
    match position.ty() {
        Type::Vec2 => {
            let cos_angle = rotation.cos();
            let sin_angle = rotation.sin();
            join(
                Type::Mat2,
                vec![
                    cos_angle.clone(),
                    sin_angle.clone(),
                    sin_angle.negate(),
                    cos_angle,
                ],
            )
            .mul(position)
        }
        Type::Vec3 => {
            let r = &rotation;
            let row = |args: Vec<NodeRef>| join(Type::Vec4, args);
            let mat4 = |rows: Vec<NodeRef>| join(Type::Mat4, rows);
            let zero = || float(0.0);
            let rotation_x = mat4(vec![
                vec4(1.0, 0.0, 0.0, 0.0),
                row(vec![zero(), r.x().cos(), r.x().sin(), zero()]),
                row(vec![zero(), r.x().sin().negate(), r.x().cos(), zero()]),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            let rotation_y = mat4(vec![
                row(vec![r.y().cos(), zero(), r.y().sin().negate(), zero()]),
                vec4(0.0, 1.0, 0.0, 0.0),
                row(vec![r.y().sin(), zero(), r.y().cos(), zero()]),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            let rotation_z = mat4(vec![
                row(vec![r.z().cos(), r.z().sin(), zero(), zero()]),
                row(vec![r.z().sin().negate(), r.z().cos(), zero(), zero()]),
                vec4(0.0, 0.0, 1.0, 0.0),
                vec4(0.0, 0.0, 0.0, 1.0),
            ]);
            rotation_x
                .mul(rotation_y)
                .mul(rotation_z)
                .mul(vec4_join(vec![position, float(1.0)]))
                .xyz()
        }
        ty => panic!("three-rs: rotate() of a {ty:?}"),
    }
}

/// `abs( x )`.
pub fn abs(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("abs", vec![x], ty)
}

/// `fwidth( x )`. `WGSLNodeBuilder`'s method table maps `dFdx`/`dFdy` but not
/// `fwidth`, so `MathNode.FWIDTH` reaches WGSL as the builtin of the same name.
pub fn fwidth(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("fwidth", vec![x], ty)
}

/// `x.mod( y )` on floats. WGSL has no `%` for floats the way three.js' node
/// system means it, so `MathNode` emits a helper; see `wgsl::MOD_FLOAT_SNIPPET`.
pub fn mod_float(x: impl Into<NodeRef>, y: impl Into<NodeRef>) -> NodeRef {
    math("tsl_mod_float", vec![x.into(), y.into()], Type::F32)
}

/// `smoothstep( low, high, x )` — `MathNode.SMOOTHSTEP`, typed (and its
/// operands built) as `MathNode.getInputType()`: `smoothstep( 0, 1, uv )` is
/// `smoothstep( vec2<f32>( 0.0 ), vec2<f32>( 1.0 ), uv )`.
pub fn smoothstep(
    low: impl Into<NodeRef>,
    high: impl Into<NodeRef>,
    x: impl Into<NodeRef>,
) -> NodeRef {
    let (low, high, x) = (low.into(), high.into(), x.into());
    let ty = wrappers::math_input_type(&[&low, &high, &x]);
    math("smoothstep", vec![low, high, x], ty)
}

/// `dFdx( x )` — WGSL `dpdx`.
pub fn dpdx(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("dpdx", vec![x], ty)
}

/// `dFdy( x )`. `WGSLNodeBuilder`'s method table maps `dFdy` to the string
/// `'- dpdy'`, so the emitted call carries the sign flip that takes WGSL's
/// framebuffer-down derivative back to GLSL's up convention.
pub fn dpdy(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("- dpdy", vec![x], ty)
}

/// Port of `three.js/src/nodes/procedural/Checker.js`. An `Fn()` with no
/// layout, so it inlines: `sign( mod( floor( uv.x * 2 ) + floor( uv.y * 2 ), 2 ) )`.
pub fn checker(coord: impl Into<NodeRef>) -> NodeRef {
    let uv = coord.into().mul(2.0);
    let cx = floor(uv.x());
    let cy = floor(uv.y());
    sign(mod_float(cx.add(cy), 2.0))
}

/// Port of `three.js/src/nodes/display/ViewportDepthNode.js`'
/// `perspectiveDepthToViewZ( depth, near, far )` with `reversedDepthBuffer`
/// off: `near * far / ( ( far - near ) * depth - far )`.
pub fn perspective_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (depth, near, far) = (depth.into(), near.into(), far.into());
    near.clone()
        .mul(far.clone())
        .div(far.clone().sub(near).mul(depth).sub(far))
}

/// Port of `ViewportDepthNode.js`' `viewZToPerspectiveDepth( viewZ, near,
/// far )` with `reversedDepthBuffer` off: `( near + viewZ ) * far / ( ( far -
/// near ) * viewZ )`.
pub fn view_z_to_perspective_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (view_z, near, far) = (view_z.into(), near.into(), far.into());
    near.clone()
        .add(view_z.clone())
        .mul(far.clone())
        .div(far.sub(near).mul(view_z))
}

/// Port of `PostProcessingUtils.js`' `getViewPosition( screenPosition,
/// depth, projectionMatrixInverse )` for the WebGPU coordinate system: the
/// view-space position a screen uv and its depth unproject to.
pub fn get_view_position(
    screen_position: NodeRef,
    depth: NodeRef,
    projection_matrix_inverse: NodeRef,
) -> NodeRef {
    let screen_position = vec2_join(vec![screen_position.x(), screen_position.y().one_minus()])
        .mul(2.0)
        .sub(1.0);
    let clip_space_position = vec4_join(vec![vec3_join(vec![screen_position, depth]), float(1.0)]);
    let view_space_position = projection_matrix_inverse.mul(clip_space_position);
    view_space_position.xyz().div(view_space_position.w())
}

/// `getScreenPositionFromClip( clipPosition )` — `PostProcessingUtils.js`: a
/// clip-space position's screen uv, y down. A `Fn()` with a layout, so it
/// is a WGSL function.
pub fn get_screen_position_from_clip(clip_position: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("getScreenPositionFromClip"),
                vec![("clipPosition", Type::Vec4)],
                Type::Vec2,
                |args| {
                    let clip = &args[0];
                    let screen = to_var(None, clip.xy().div(clip.w()).mul(0.5).add(0.5));
                    block(
                        vec![screen.clone()],
                        vec2_join(vec![screen.x(), screen.y().one_minus()]),
                    )
                },
            )
        })
    });
    call(&def, vec![clip_position])
}

/// `getScreenPosition( viewPosition, projectionMatrix )` —
/// `PostProcessingUtils.js`: the screen uv a view-space position projects
/// to, `y` flipped (three flips it unconditionally, on every backend). The
/// uv before the flip is a `toVar()`.
pub fn get_screen_position(view_position: NodeRef, projection_matrix: NodeRef) -> NodeRef {
    let sample_clip_pos = projection_matrix.mul(vec4_join(vec![view_position, float(1.0)]));
    let sample_uv = to_var(
        None,
        sample_clip_pos
            .xy()
            .div(sample_clip_pos.w())
            .mul(0.5)
            .add(0.5),
    );
    vec2_join(vec![sample_uv.x(), sample_uv.y().one_minus()])
}

/// `getNormalFromDepth( uv, depthTexture, projectionMatrixInverse )` —
/// `PostProcessingUtils.js`: a view-space normal reconstructed from a depth
/// texture, each axis' derivative taken from whichever neighbour pair is the
/// more continuous (the 2-tap extrapolation test of
/// `https://atyuwen.github.io/posts/normal-reconstruction/`).
pub fn get_normal_from_depth(
    uv: NodeRef,
    depth_texture: &DepthTexture,
    projection_matrix_inverse: NodeRef,
) -> NodeRef {
    let size = texture_size(TextureSource::Depth(depth_texture.clone()), int(0));
    let p = to_var(None, uv.clone().mul(size.clone()).to(Type::IVec2));
    let load = |coord: NodeRef| to_var(None, depth_texture_load(depth_texture, coord));
    let c0 = load(p.clone());
    let l2 = load(p.clone().sub(ivec2(2, 0)));
    let l1 = load(p.clone().sub(ivec2(1, 0)));
    let r1 = load(p.clone().add(ivec2(1, 0)));
    let r2 = load(p.clone().add(ivec2(2, 0)));
    let b2 = load(p.clone().add(ivec2(0, 2)));
    let b1 = load(p.clone().add(ivec2(0, 1)));
    let t1 = load(p.clone().sub(ivec2(0, 1)));
    let t2 = load(p.sub(ivec2(0, 2)));
    let delta = |near: &NodeRef, far: NodeRef| {
        to_var(
            None,
            abs(float(2.0).mul(near.clone()).sub(far).sub(c0.clone())),
        )
    };
    let dl = delta(&l1, l2.clone());
    let dr = delta(&r1, r2.clone());
    let db = delta(&b1, b2.clone());
    let dt = delta(&t1, t2.clone());
    let ce = to_var(
        None,
        get_view_position(uv.clone(), c0.clone(), projection_matrix_inverse.clone()),
    );
    let at = |coord: NodeRef, depth: NodeRef| {
        get_view_position(coord, depth, projection_matrix_inverse.clone())
    };
    let texel_x = || vec2_join(vec![float(1.0).div(size.x()), float(0.0)]);
    let texel_y = || vec2_join(vec![float(0.0), float(1.0).div(size.y())]);
    let dpdx = dl.clone().less_than(dr.clone()).select(
        ce.clone().sub(at(uv.clone().sub(texel_x()), l1.clone())),
        ce.clone()
            .negate()
            .add(at(uv.clone().add(texel_x()), r1.clone())),
    );
    let dpdy = db.clone().less_than(dt.clone()).select(
        ce.clone().sub(at(uv.clone().add(texel_y()), b1.clone())),
        ce.clone().negate().add(at(uv.sub(texel_y()), t1.clone())),
    );
    // The `toVar()`s are declared in the JS order, not at first read.
    block(
        vec![p, c0, l2, l1, r1, r2, b2, b1, t1, t2, dl, dr, db, dt, ce],
        cross(dpdx, dpdy).normalize(),
    )
}

/// `getParallaxCorrectNormal( normal, cubeSize, cubePos )` —
/// `getParallaxCorrectNormal.js`, box-projected cube mapping: `normal` bent
/// so that a cube map captured at `cubePos` reads as the inside of a box of
/// `cubeSize` around it, from `positionWorld`.
pub fn get_parallax_correct_normal(
    normal: NodeRef,
    cube_size: NodeRef,
    cube_pos: NodeRef,
) -> NodeRef {
    let n_dir = to_var(None, normal.normalize());
    let toward = |half: f64| {
        to_var(
            None,
            cube_size
                .clone()
                .mul(half)
                .add(cube_pos.clone())
                .sub(position_world())
                .div(n_dir.clone()),
        )
    };
    let rbmax = toward(0.5);
    let rbmin = toward(-0.5);
    let rbminmax = to_var(None, vec3(0.0, 0.0, 0.0));
    let axis = |c: &'static str| {
        rbminmax.swizzle(c).assign(
            n_dir
                .swizzle(c)
                .greater_than(float(0.0))
                .select(rbmax.swizzle(c), rbmin.swizzle(c)),
        )
    };
    let correction = to_var(None, rbminmax.x().min(rbminmax.y()).min(rbminmax.z()));
    let box_intersection = to_var(
        None,
        position_world().add(n_dir.clone().mul(correction.clone())),
    );
    // The `toVar()`s are declared in the JS order, not at first read.
    let axes = vec![axis("x"), axis("y"), axis("z")];
    let mut statements = vec![
        n_dir.clone(),
        rbmax.clone(),
        rbmin.clone(),
        rbminmax.clone(),
    ];
    statements.extend(axes);
    statements.extend([correction, box_intersection.clone()]);
    block(statements, box_intersection.sub(cube_pos))
}

/// `viewZToOrthographicDepth( viewZ, near, far )` — `ViewportDepthNode.js`:
/// `( viewZ + near ) / ( near - far )`, the view-space z mapped to `[0,1]`
/// between the clip planes.
pub fn view_z_to_orthographic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    view_z.into().add(near.clone()).div(near.sub(far))
}

/// `viewZToReversedOrthographicDepth( viewZ, near, far )` —
/// `ViewportDepthNode.js`: `( viewZ + far ) / ( far - near )`, the
/// orthographic depth for a reversed depth buffer.
pub fn view_z_to_reversed_orthographic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    view_z.into().add(far.clone()).div(far.sub(near))
}

/// `orthographicDepthToViewZ( depth, near, far )` — `ViewportDepthNode.js`
/// with `reversedDepthBuffer` off: `( near - far ) * depth - near`.
pub fn orthographic_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let near = near.into();
    near.clone().sub(far.into()).mul(depth.into()).sub(near)
}

/// `viewZToReversedPerspectiveDepth( viewZ, near, far )` —
/// `ViewportDepthNode.js`: `near * ( viewZ + far ) / ( viewZ * ( near - far
/// ) )`.
pub fn view_z_to_reversed_perspective_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let (view_z, near, far) = (view_z.into(), near.into(), far.into());
    near.clone()
        .mul(view_z.clone().add(far.clone()))
        .div(view_z.mul(near.sub(far)))
}

/// `viewZToLogarithmicDepth( viewZ, near, far )` — `ViewportDepthNode.js`:
/// Ulrich's logarithmic depth with `K = 1`, `log2( -viewZ / near ) / log2(
/// far / near )`, `near` clamped to `1e-6` in a `toVar()`.
pub fn view_z_to_logarithmic_depth(
    view_z: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let near = to_var(None, near.into().max(1e-6));
    let numerator = log2(view_z.into().negate().div(near.clone()));
    let denominator = log2(far.into().div(near));
    numerator.div(denominator)
}

/// `logarithmicDepthToViewZ( depth, near, far )` — `ViewportDepthNode.js`:
/// the inverse of [`view_z_to_logarithmic_depth`], `-( e ^ ( depth * log(
/// far / near ) ) * near )`.
pub fn logarithmic_depth_to_view_z(
    depth: impl Into<NodeRef>,
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
) -> NodeRef {
    let near = near.into();
    let exponent = depth.into().mul(log(far.into().div(near.clone())));
    float(std::f64::consts::E).pow(exponent).mul(near).negate()
}

/// `linearDepth()` — `ViewportDepthNode.LINEAR_DEPTH` with no value: the
/// fragment's own depth, `viewZToOrthographicDepth( positionView.z,
/// cameraNear, cameraFar )`.
pub fn linear_depth() -> NodeRef {
    view_z_to_orthographic_depth(position_view().z(), camera_near(), camera_far())
}

/// `linearDepth( value )` — a depth-buffer value made linear:
/// `viewZToOrthographicDepth( perspectiveDepthToViewZ( value, cameraNear,
/// cameraFar ), cameraNear, cameraFar )`.
///
/// **Divergence**: three picks the formula from `camera.isPerspectiveCamera`
/// at build time and passes the value through untouched for an orthographic
/// camera. The port's builder does not see the camera, so this is the
/// perspective formula always; every page that reads it renders through a
/// `PerspectiveCamera`.
pub fn linear_depth_of(value: impl Into<NodeRef>) -> NodeRef {
    let view_z = perspective_depth_to_view_z(value, camera_near(), camera_far());
    view_z_to_orthographic_depth(view_z, camera_near(), camera_far())
}

/// `Fog.js`' `getViewZNode( builder )`: `builder.context.getViewZ` if an
/// enclosing [`context`] installed one, else `positionView.z`. Read inside a
/// fog factor's deferred body (see [`fog_factor_fn`]), so `positionView` is
/// the building material's own and the context is the one the builder has
/// pushed by then.
fn fog_view_z() -> NodeRef {
    current_context(|cx| cx.extra.get("getViewZ").cloned()).unwrap_or_else(|| position_view().z())
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `rangeFogFactor( near, far )`:
/// `smoothstep( near, far, viewZ.negate() )`, where `viewZ` is
/// `builder.context.getViewZ` or `positionView.z` (three's `getViewZNode`). So
/// `range_fog_factor( 2.7, 4.0 ).context( ContextValue::new().set(
/// "getViewZ", scene_pass_view_z ) )` is the page's own spelling
/// (`docs/nodes.md` §45).
///
/// Like three's, the factor reads `positionView` when the *material* is built,
/// not when the fog is made: it is an inline `Fn()` whose body
/// `resolve_fog_factor` runs inside the material's setup, so a
/// `SpriteNodeMaterial` fogs by its billboarded `v_positionView`
/// (`docs/nodes.md` §41).
pub fn range_fog_factor(near: impl Into<NodeRef>, far: impl Into<NodeRef>) -> NodeRef {
    let (near, far) = (near.into(), far.into());
    fog_factor_fn(move || range_fog_factor_with_view_z(near.clone(), far.clone(), fog_view_z()))
}

/// `Fog.js`' factors are `Fn()`s whose `getViewZNode( builder )` runs during
/// the material's build, when `builder.context.setupPositionView` is the
/// material's own. The port's graph is eager, so the body is held in an
/// inline, argument-less call and run by [`resolve_fog_factor`] inside
/// `NodeMaterial` setup's position-view scope. A factor that reaches the
/// builder unresolved (used outside `scene.fogNode`, or wrapped in a
/// [`context`]) is inlined there, with the base class' `positionView`, which
/// is what it read before.
fn fog_factor_fn(body: impl Fn() -> NodeRef + 'static) -> NodeRef {
    call(&inline_fn(0, Type::F32, move |_| body()), Vec::new())
}

/// Runs a fog factor's deferred body (see [`range_fog_factor`]) in the
/// current material's context. Any other node is returned as it is.
pub(crate) fn resolve_fog_factor(factor: &NodeRef) -> NodeRef {
    resolve_fn_call(factor)
}

/// Runs an argument-less inline `Fn()` call's body in the current material's
/// context; any other node is returned as it is.
///
/// three.js runs every `Fn` body lazily, inside the build of the material that
/// uses it, so `normalWorld` in a `material.outputNode = Fn( … )( output )`
/// reads *that* material's `normalView` — normal-mapped and `DoubleSide`-
/// negated for a GLTF body. The port's graph is eager: built at the call site,
/// with no material in scope, `normal_world()` keys on the bare geometric
/// normal and the fragment re-assigns `normalView = normalViewGeometry` just
/// ahead of it. Holding the body in an argument-less call and resolving it here,
/// inside `NodeMaterial` setup, is the same deferral [`resolve_fog_factor`]
/// already gives `scene.fogNode`.
pub(crate) fn resolve_fn_call(node: &NodeRef) -> NodeRef {
    match node.node() {
        Node::Call { def, args } if !def.layout && args.is_empty() => (def.body)(&[]),
        _ => node.clone(),
    }
}

/// `rangeFogFactor( near, far ).context( { getViewZ: () => viewZ } )`, with
/// the override passed as an argument.
///
/// The form the port had before [`context`] existed (`docs/nodes.md` §24.3);
/// the generated WGSL is the same as the context form's.
pub fn range_fog_factor_with_view_z(
    near: impl Into<NodeRef>,
    far: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    smoothstep(near, far, view_z.into().negate())
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `densityFogFactor( density )`,
/// the exponential squared fog `FogExp2` builds:
/// `density.mul( density, viewZ, viewZ ).negate().exp().oneMinus()`.
///
/// `viewZ` is `positionView.z.negate()` (or `builder.context.getViewZ`, as
/// in [`range_fog_factor`]), read twice. three.js' usage count turns it into a
/// `let nodeConstN`; the port's builder does not promote a negation on usage
/// (`docs/nodes.md` §8, "`toConst` on the shadow filter"), so the const is
/// taken here by hand and the WGSL is the same.
///
/// Deferred to the material's build as [`range_fog_factor`] is.
pub fn density_fog_factor(density: impl Into<NodeRef>) -> NodeRef {
    let density = density.into();
    fog_factor_fn(move || density_fog_factor_with_view_z(density.clone(), fog_view_z()))
}

/// [`density_fog_factor`] over an explicit view-space z, the
/// `.context( { getViewZ } )` form [`range_fog_factor_with_view_z`] documents.
pub fn density_fog_factor_with_view_z(
    density: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    let density = density.into();
    let view_z = to_const(None, view_z.into().negate());
    exp(density
        .clone()
        .mul(density)
        .mul(view_z.clone())
        .mul(view_z)
        .negate())
    .one_minus()
}

/// Port of `three.js/src/nodes/fog/Fog.js`'
/// `exponentialHeightFogFactor( density, height )`: fog only below the world
/// height `height`, thickening with the depth below it times the view distance.
///
/// ```js
/// const distance = height.sub( positionWorld.y ).max( 0 ).toConst();
/// const m = distance.mul( viewZ ).toConst();
/// return density.mul( density, m, m ).negate().exp().oneMinus();
/// ```
pub fn exponential_height_fog_factor(
    density: impl Into<NodeRef>,
    height: impl Into<NodeRef>,
) -> NodeRef {
    let (density, height) = (density.into(), height.into());
    fog_factor_fn(move || {
        exponential_height_fog_factor_with_view_z(density.clone(), height.clone(), fog_view_z())
    })
}

/// [`exponential_height_fog_factor`] over an explicit view-space z.
pub fn exponential_height_fog_factor_with_view_z(
    density: impl Into<NodeRef>,
    height: impl Into<NodeRef>,
    view_z: impl Into<NodeRef>,
) -> NodeRef {
    let density = density.into();
    let view_z = view_z.into().negate();
    let distance = to_const(None, height.into().sub(position_world().y()).max(0.0));
    let m = to_const(None, distance.mul(view_z));
    exp(density.clone().mul(density).mul(m.clone()).mul(m).negate()).one_minus()
}

/// Port of `three.js/src/nodes/fog/Fog.js`' `fog( color, factor )`. The node it
/// mixes into is the material's output, supplied at setup time, so the pair is
/// carried as a `FogNode` and unpacked by `NodeMaterial::setup_output()`:
/// `vec4( mix( output.rgb, fogColor, factor ), output.a )`.
pub fn fog(color: impl Into<NodeRef>, factor: impl Into<NodeRef>) -> FogNode {
    FogNode {
        color: color.into(),
        factor: factor.into(),
    }
}

/// `scene.fogNode = fog( color, factor )`.
#[derive(Clone)]
pub struct FogNode {
    /// The fog color the output is mixed towards.
    pub color: NodeRef,
    /// How much fog to mix in, 0 (none) to 1 (fully fogged).
    pub factor: NodeRef,
}

/// By node identity — `fogNode.getCacheKey()`'s share of the render object's
/// dynamic cache key. A new `fog( … )` is a new program, as in three.js; a
/// uniform inside the same one is not.
impl std::hash::Hash for FogNode {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.color.key().hash(state);
        self.factor.key().hash(state);
    }
}

/// `LightsNode`'s four render-group uniforms for the point light at `index` of
/// the renderer's light list. Creating them here rather than inside
/// `phong.rs` keeps every `UniformSource` in one module.
pub(crate) fn light_color_intensity(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightColorIntensity(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn light_cutoff_distance(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightCutoffDistance(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn light_decay(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightDecay(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// The point light at `index` of the renderer's light list's **view-space**
/// position render-group uniform — `LightsNode`'s per-light view position.
pub fn light_view_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightViewPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// The two half extents of an area light in this render's camera space.
pub(crate) fn light_half_axes(index: usize) -> [NodeRef; 2] {
    [
        UniformSource::LightHalfWidth(index),
        UniformSource::LightHalfHeight(index),
    ]
    .map(|source| uniform(source, Type::Vec3, UniformGroup::Render, None))
}

/// `HemisphereLightNode`'s two extra render-group uniforms: the ground colour
/// (already multiplied by the light's intensity) and the light's **world**
/// position, which `lightPosition( light )` resolves to.
pub(crate) fn light_ground_color(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightGroundColor(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `lightPosition( light )` — `light.matrixWorld`'s translation.
pub fn light_world_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightWorldPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `lightTargetPosition( light )` — `light.target.matrixWorld`'s translation.
pub fn light_target_position(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightTargetPosition(index),
        Type::Vec3,
        UniformGroup::Render,
        None,
    )
}

/// `SpotLightNode.coneCosNode`.
pub(crate) fn light_cone_cos(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightConeCos(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `SpotLightNode.penumbraCosNode`.
pub(crate) fn light_penumbra_cos(index: usize) -> NodeRef {
    uniform(
        UniformSource::LightPenumbraCos(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `lightShadowMatrix( light )`.
///
/// One node per light, as three caches it in `light.userData.shadowMatrix`:
/// two reads of the same light's matrix in one shader share a uniform.
pub fn shadow_matrix(index: usize) -> NodeRef {
    thread_local! {
        static CACHE: RefCell<HashMap<usize, NodeRef>> = RefCell::new(HashMap::new());
    }
    CACHE.with(|c| {
        c.borrow_mut()
            .entry(index)
            .or_insert_with(|| {
                outside_sub_build(|| {
                    uniform(
                        UniformSource::ShadowMatrix(index),
                        Type::Mat4,
                        UniformGroup::Render,
                        None,
                    )
                })
            })
            .clone()
    })
}

/// `lightProjectionUV( light, position )` — `Lights.js`: `position` through
/// the light's shadow matrix, perspective-divided. Three's `position`
/// defaults to `positionWorld`; pass it. The light is named by its index,
/// as for [`shadow_matrix`].
pub fn light_projection_uv(light: usize, position: NodeRef) -> NodeRef {
    let position = if position.ty() == Type::Vec3 {
        vec4_join(vec![position, float(1.0)])
    } else {
        position
    };
    let spot_light_coord = shadow_matrix(light).mul(position);
    spot_light_coord.xyz().div(spot_light_coord.w())
}

/// `directPointLight( { color, lightVector, cutoffDistance, decayExponent } )`
/// — `PointLightNode.js`: the `( lightDirection, lightColor )` pair a point
/// light contributes, `lightColor` attenuated by
/// `getDistanceAttenuation()`.
pub fn direct_point_light(
    color: NodeRef,
    light_vector: NodeRef,
    cutoff_distance: NodeRef,
    decay_exponent: NodeRef,
) -> (NodeRef, NodeRef) {
    use crate::materials::phong::{
        distance_attenuation_no_cutoff, distance_attenuation_with_cutoff,
    };
    // `getDistanceAttenuation` is an `If`/`Else`; three re-emits the
    // `length()` in each branch, so each branch gets its own node here
    // (one shared node would be hoisted into a var per scope).
    let attenuation = cutoff_distance.greater_than(0.0).select(
        distance_attenuation_with_cutoff(
            length(light_vector.clone()),
            cutoff_distance,
            decay_exponent.clone(),
        ),
        distance_attenuation_no_cutoff(length(light_vector.clone()), decay_exponent),
    );
    (light_vector.normalize(), color.mul(attenuation))
}

/// `PointShadowNode`'s shadow camera clipping planes —
/// `uniform( 'float' ).onRenderUpdate( () => shadow.camera.near / far )`.
pub(crate) fn shadow_camera_near(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCameraNear(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

pub(crate) fn shadow_camera_far(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowCameraFar(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'bias', 'float', shadow )`.
pub(crate) fn shadow_bias(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowBias(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'normalBias', 'float', shadow )`.
pub(crate) fn shadow_normal_bias(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowNormalBias(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'radius', 'float', shadow )`.
pub(crate) fn shadow_radius(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowRadius(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'blurSamples', 'float', shadow )` — read by the two VSM blur
/// passes only.
pub(crate) fn shadow_blur_samples(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowBlurSamples(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'mapSize', 'vec2', shadow )`.
pub(crate) fn shadow_map_size(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowMapSize(index),
        Type::Vec2,
        UniformGroup::Render,
        None,
    )
}

/// `reference( 'intensity', 'float', shadow )`.
pub(crate) fn shadow_intensity(index: usize) -> NodeRef {
    uniform(
        UniformSource::ShadowIntensity(index),
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `materialMetalness` / `materialRoughness`.
pub fn material_metalness() -> NodeRef {
    uniform(
        UniformSource::MaterialMetalness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIOR` / `materialSpecularIntensity` / `materialSpecularColor` —
/// `MeshPhysicalNodeMaterial.setupSpecular()`'s three uniforms.
pub fn material_ior() -> NodeRef {
    uniform(
        UniformSource::MaterialIor,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialSpecularIntensity`.
pub fn material_specular_intensity() -> NodeRef {
    uniform(
        UniformSource::MaterialSpecularIntensity,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialSpecularColor`.
pub fn material_specular_color() -> NodeRef {
    uniform(
        UniformSource::MaterialSpecularColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialSheen` — `MaterialNode.SHEEN`'s two halves. Three multiplies them
/// in the shader (`sheenColor.mul( sheen )`, with its own "Move this mul() to
/// CPU" note beside it), and the dumps carry both uniforms, so the port does
/// the same.
pub fn material_sheen() -> NodeRef {
    uniform(
        UniformSource::MaterialSheen,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

pub(crate) fn material_sheen_color() -> NodeRef {
    uniform(
        UniformSource::MaterialSheenColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialSheenRoughness` — the raw uniform. `MaterialNode.SHEEN_ROUGHNESS`
/// clamps it to `[ 0.0001, 1 ]`; see [`crate::materials::setup`].
pub fn material_sheen_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialSheenRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIridescence` — `MaterialNode.IRIDESCENCE`, the bare uniform:
/// three gives it no map branch (glTF's `iridescenceTexture` reaches
/// `material.iridescenceMap` and is then never read).
pub fn material_iridescence() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescence,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialIridescenceIOR` — `MaterialNode.IRIDESCENCE_IOR`.
pub fn material_iridescence_ior() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceIor,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `reference( '1', 'float', material.iridescenceThicknessRange )` — the
/// maximum film thickness, which `MaterialNode.IRIDESCENCE_THICKNESS` builds
/// first and, with no thickness map, reads alone.
pub fn material_iridescence_thickness_max() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceThicknessMax,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `reference( '0', 'float', material.iridescenceThicknessRange )` — the
/// minimum film thickness, read only with a thickness map.
pub fn material_iridescence_thickness_min() -> NodeRef {
    uniform(
        UniformSource::MaterialIridescenceThicknessMin,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialDiffuseRoughness` — `MaterialNode.DIFFUSE_ROUGHNESS` without a
/// map, the raw uniform. `setupVariants()` clamps it into `DiffuseRoughness`.
pub fn material_diffuse_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialDiffuseRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialNormalScale` — a `vec2`.
/// `materialAnisotropyVector` — `vec2( anisotropy * cos( anisotropyRotation ),
/// anisotropy * sin( anisotropyRotation ) )`, which three keeps as one uniform
/// (`MaterialProperties.js` updates it from the two material fields).
pub fn material_anisotropy_vector() -> NodeRef {
    uniform(
        UniformSource::MaterialAnisotropyVector,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoat`.
pub fn material_clearcoat() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoat,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoatRoughness`.
pub fn material_clearcoat_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoatRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialTransmission`.
pub fn material_transmission() -> NodeRef {
    uniform(
        UniformSource::MaterialTransmission,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialDispersion`.
pub fn material_dispersion() -> NodeRef {
    uniform(
        UniformSource::MaterialDispersion,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialThickness`.
pub fn material_thickness() -> NodeRef {
    uniform(
        UniformSource::MaterialThickness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialAttenuationDistance`.
pub fn material_attenuation_distance() -> NodeRef {
    uniform(
        UniformSource::MaterialAttenuationDistance,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialAttenuationColor`.
pub fn material_attenuation_color() -> NodeRef {
    uniform(
        UniformSource::MaterialAttenuationColor,
        Type::Vec3,
        UniformGroup::Object,
        None,
    )
}

/// `materialClearcoatNormalScale`.
pub(crate) fn material_clearcoat_normal_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialClearcoatNormalScale,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

pub(crate) fn material_normal_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialNormalScale,
        Type::Vec2,
        UniformGroup::Object,
        None,
    )
}

/// `materialRoughness`.
pub fn material_roughness() -> NodeRef {
    uniform(
        UniformSource::MaterialRoughness,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `materialMetalness` as `MaterialNode.setup()` builds it for the material
/// being set up: `material.metalness`, times `metalnessMap.b` when the
/// material has a map (glTF packs metalness in blue).
///
/// [`material_metalness`] is the uniform alone. This is the node three's
/// `materialMetalness` stands for in a graph, and the one a deferred MRT
/// output reads, as `webgpu_postprocessing_ssr_denoise`'s `vec4(
/// diffuseColor.rgb, materialMetalness )` does. Within one material setup
/// every call returns the same node, which the material's own `Metalness`
/// also reads, so the map is sampled once. Outside a material setup it is
/// the uniform.
pub fn material_metalness_value() -> NodeRef {
    current_context(|cx| cx.material_metalness.clone()).unwrap_or_else(material_metalness)
}

/// `materialRoughness` as `MaterialNode.setup()` builds it for the material
/// being set up: `material.roughness`, times `roughnessMap.g` when the
/// material has a map. The unclamped value, before `getRoughness()` adds the
/// geometry term; see [`material_metalness_value`] for when to use it.
pub fn material_roughness_value() -> NodeRef {
    current_context(|cx| cx.material_roughness.clone()).unwrap_or_else(material_roughness)
}

/// Install the material's `materialMetalness` / `materialRoughness` nodes for
/// the duration of `f`.
pub(crate) fn with_material_values<R>(
    metalness: NodeRef,
    roughness: NodeRef,
    f: impl FnOnce() -> R,
) -> R {
    let _values = push_context(|cx| {
        cx.material_metalness = Some(metalness);
        cx.material_roughness = Some(roughness);
    });
    f()
}

/// `materialBumpScale`.
pub(crate) fn material_bump_scale() -> NodeRef {
    uniform(
        UniformSource::MaterialBumpScale,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `toneMappingExposure` — `RenderOutputNode`'s render-group `f32`.
pub fn tone_mapping_exposure() -> NodeRef {
    uniform(
        UniformSource::ToneMappingExposure,
        Type::F32,
        UniformGroup::Render,
        None,
    )
}

/// `inverseSqrt( x )`.
pub fn inverse_sqrt(x: impl Into<NodeRef>) -> NodeRef {
    math("inverseSqrt", vec![x.into()], Type::F32)
}

/// `AccessorsUtils.js`' `TBNViewMatrix` — `mat3( tangentView, bitangentView,
/// normalView ).toVar( 'TBNViewMatrix' )`. Three tags it with whichever
/// sub-build layers its descendants declare, which is why the centre teapot's
/// dump calls it `NORMAL_TBNViewMatrix`; here the layer is simply still open.
pub fn tbn_view_matrix() -> NodeRef {
    // Keyed like `tangentView` and `normalWorld`, and for the same reason: the
    // frame it joins depends on the material's side, so a singleton would bake
    // in whichever material was built first.
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    let key = normal_key();
    if let Some(node) = CELL.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("TBNViewMatrix"),
        join(
            Type::Mat3,
            vec![tangent_view(), bitangent_view(), normal_view()],
        ),
    );
    CELL.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// Port of `NormalMapNode` for `TangentSpaceNormalMap` with no scale:
/// `normalize( TBNViewMatrix * ( texel * 2 - 1 ).xyz )`.
///
/// The whole expression is built inside the `NORMAL` sub-build layer, the way
/// `NodeMaterial.setup()` wraps `setupNormal()` in `subBuild( …, 'NORMAL' )`:
/// that is what stops `normalView` inside the TBN frame from recursing into
/// this node, and what prefixes the four vars the layer names.
pub fn normal_map(node: impl Into<NodeRef>) -> NodeRef {
    let texel = node.into();
    in_sub_build("NORMAL", || {
        tbn_view_matrix()
            .mul(texel.mul(2.0).sub(1.0).xyz())
            .normalize()
    })
}

/// `normalMap( node, scale )` — the `scaleNode` branch of `NormalMapNode`:
/// `vec3( ( texel * 2 - 1 ).xy * scale, ( texel * 2 - 1 ).z )` through the TBN.
///
/// The unpacked texel is read twice, so it lands in a var of its own; the
/// no-scale [`normal_map`] reads it once and does not.
pub fn normal_map_scaled(node: impl Into<NodeRef>, scale: NodeRef) -> NodeRef {
    let texel = node.into();
    in_sub_build("NORMAL", || normal_map_scaled_unlayered(texel, scale))
}

/// [`normal_map_scaled`] outside the `NORMAL` layer — `NormalMapNode` as it
/// builds in a graph `setupNormal()` does not wrap, such as a
/// `fragmentNode`'s [`material_normal`].
fn normal_map_scaled_unlayered(texel: NodeRef, scale: NodeRef) -> NodeRef {
    let unpacked = to_var(None, texel.mul(2.0).sub(1.0));
    tbn_view_matrix()
        .mul(vec3_join(vec![unpacked.xy().mul(scale), unpacked.z()]))
        .normalize()
}

/// `sqrt( x )`.
pub fn sqrt(x: impl Into<NodeRef>) -> NodeRef {
    let x = x.into();
    let ty = x.ty();
    math("sqrt", vec![x], ty)
}

/// `max( a, b )`.
pub fn max(a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
    let a = a.into();
    let ty = a.ty();
    math("max", vec![a, b.into()], ty)
}

// ---------------------------------------------------------------------------
// the fluent surface
// ---------------------------------------------------------------------------

/// The canonical swizzle for a whole value of this type — `SplitNode` collapses
/// `.rgb` on a `vec3` to nothing, which is why the dumped shaders read
/// `dot( nodeVar0.xyz, … )` and not `nodeVar0.xyz.xyz`.
fn whole(ty: Type) -> &'static str {
    match ty.components() {
        1 => "x",
        2 => "xy",
        3 => "xyz",
        _ => "xyzw",
    }
}

fn swizzle(node: NodeRef, components: &'static str) -> NodeRef {
    if components == whole(node.ty()) {
        return node;
    }
    // `SplitNode.generate()` on a `float` / `int` / `uint`: "ignore
    // .components if .node returns float/integer" — the scalar is built at
    // the swizzle's own type, which `builder.format()` widens by splatting
    // (`vec3<f32>( s )`). `.y` on a scalar is the scalar itself.
    if node.ty().components() == 1 {
        let ty = Type::vector_of(node.ty().component_type(), components.len());
        return node.to(ty);
    }
    let ty = Type::vector_of(node.ty().component_type(), components.len());
    NodeRef::new(Node::Swizzle {
        node,
        components,
        ty,
    })
}

/// `node.rgb` as three's swizzle getter builds it: a `SplitNode` cached on
/// its node, kept even when it names the whole vector. [`swizzle`] collapses
/// that case into the node itself, which is the same WGSL at one read but not
/// at two: the shared `SplitNode` is what is counted twice, and as it is no
/// `TempNode` neither it nor its node becomes a var. The builder drops the
/// unnecessary suffix when it generates it (`SplitNode.generate()`).
fn cached_rgb(node: NodeRef) -> NodeRef {
    if node.ty().components() != 3 {
        return swizzle(node, "xyz");
    }
    let ty = Type::vector_of(node.ty().component_type(), 3);
    NodeRef::new(Node::Swizzle {
        node,
        components: "xyz",
        ty,
    })
}

impl NodeRef {
    // --- arithmetic ---
    /// `a.add( b )` — `a + b`.
    pub fn add(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("+", self.clone(), other.into())
    }
    /// `a.sub( b )` — `a - b`.
    pub fn sub(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("-", self.clone(), other.into())
    }
    /// `a.mul( b )` — `a * b`.
    pub fn mul(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("*", self.clone(), other.into())
    }
    /// `a.div( b )` — `a / b`.
    pub fn div(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("/", self.clone(), other.into())
    }
    /// `OperatorNode( '%' )` — integer remainder. (`MathNode`'s float `mod`
    /// is [`mod_float`], which lowers to a helper instead.)
    pub fn modulo(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("%", self.clone(), other.into())
    }
    /// `a.equal( b )` — `a == b`.
    pub fn equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("==", self.clone(), other.into())
    }
    /// `a.notEqual( b )` — `a != b`.
    pub fn not_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("!=", self.clone(), other.into())
    }
    /// `a.lessThanEqual( b )` — `a <= b`.
    pub fn less_than_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<=", self.clone(), other.into())
    }
    /// `a.greaterThan( b )` — `a > b`.
    pub fn greater_than(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">", self.clone(), other.into())
    }
    /// `a.greaterThanEqual( b )` — `a >= b`.
    pub fn greater_than_equal(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">=", self.clone(), other.into())
    }
    /// `a.lessThan( b )` — `a < b`.
    pub fn less_than(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<", self.clone(), other.into())
    }
    /// `a.and( b )` — `a && b`.
    pub fn and(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("&&", self.clone(), other.into())
    }
    /// `a.or( b )` — `a || b`.
    pub fn or(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("||", self.clone(), other.into())
    }
    /// `x.not()` — `( ! x )`.
    pub fn not(&self) -> NodeRef {
        NodeRef::new(Node::Not { node: self.clone() })
    }
    // --- bitwise (the MaterialX integer hashes) ---
    /// `a.shiftLeft( b )` — `a << b`.
    pub fn shift_left(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("<<", self.clone(), other.into())
    }
    /// `a.shiftRight( b )` — `a >> b`.
    pub fn shift_right(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary(">>", self.clone(), other.into())
    }
    /// `a.bitAnd( b )` — `a & b`.
    pub fn bit_and(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("&", self.clone(), other.into())
    }
    /// `a.bitOr( b )` — `a | b`.
    pub fn bit_or(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("|", self.clone(), other.into())
    }
    /// `a.bitXor( b )` — `a ^ b`.
    pub fn bit_xor(&self, other: impl Into<NodeRef>) -> NodeRef {
        binary("^", self.clone(), other.into())
    }

    /// `oneMinus()` — `1.0 - x`, emitted in that order.
    pub fn one_minus(&self) -> NodeRef {
        binary("-", float(1.0), self.clone())
    }

    /// `x.negate()` — `-x`.
    pub fn negate(&self) -> NodeRef {
        NodeRef::new(Node::Neg {
            node: self.clone(),
            ty: self.ty(),
        })
    }

    // --- builtins ---
    /// `x.normalize()` — `MathNode.NORMALIZE`.
    pub fn normalize(&self) -> NodeRef {
        math("normalize", vec![self.clone()], self.ty())
    }
    /// `x.cos()` — `MathNode.COS`.
    pub fn cos(&self) -> NodeRef {
        math("cos", vec![self.clone()], self.ty())
    }
    /// `x.sin()` — `MathNode.SIN`.
    pub fn sin(&self) -> NodeRef {
        math("sin", vec![self.clone()], self.ty())
    }
    /// `x.asin()` — `MathNode.ASIN`.
    pub fn asin(&self) -> NodeRef {
        math("asin", vec![self.clone()], self.ty())
    }
    /// `y.atan( x )` — `MathNode.ATAN` with two arguments, which WGSL spells
    /// `atan2( y, x )`. The receiver is the numerator, as in TSL.
    pub fn atan2(&self, x: impl Into<NodeRef>) -> NodeRef {
        math("atan2", vec![self.clone(), x.into()], self.ty())
    }
    /// `x.floor()` — `MathNode.FLOOR`.
    pub fn floor(&self) -> NodeRef {
        math("floor", vec![self.clone()], self.ty())
    }
    /// `x.fract()` — `MathNode.FRACT`.
    pub fn fract(&self) -> NodeRef {
        math("fract", vec![self.clone()], self.ty())
    }
    /// `x.sqrt()` — `MathNode.SQRT`.
    pub fn sqrt(&self) -> NodeRef {
        math("sqrt", vec![self.clone()], self.ty())
    }
    /// `x.abs()` — `MathNode.ABS`.
    pub fn abs(&self) -> NodeRef {
        math("abs", vec![self.clone()], self.ty())
    }
    /// `saturate()` — `clamp( x, 0, 1 )`, which three.js emits with vector
    /// bounds when `x` is a vector.
    pub fn saturate(&self) -> NodeRef {
        let ty = self.ty();
        let lo = if ty.components() > 1 {
            constant(ty, vec![0.0; ty.components()])
        } else {
            float(0.0)
        };
        let hi = if ty.components() > 1 {
            constant(ty, vec![1.0; ty.components()])
        } else {
            float(1.0)
        };
        math("clamp", vec![self.clone(), lo, hi], ty)
    }
    /// `x.pow( y )` — `MathNode.POW`.
    pub fn pow(&self, other: impl Into<NodeRef>) -> NodeRef {
        math("pow", vec![self.clone(), other.into()], self.ty())
    }
    /// `pow3( x )` — `MathNode`'s `POW3` is the multiplication chain
    /// `x * x * x`, not a `pow()` call.
    pub fn pow3(&self) -> NodeRef {
        self.mul(self.clone()).mul(self.clone())
    }

    /// `node.reciprocal()` — `1.0 / node`, which is how `OperatorNode` prints it.
    pub fn reciprocal(&self) -> NodeRef {
        float(1.0).div(self.clone())
    }

    /// `x.exp2()` — see [`exp2`].
    pub fn exp2(&self) -> NodeRef {
        exp2(self.clone())
    }
    /// `x.max( y )` — `MathNode.MAX`.
    pub fn max(&self, other: impl Into<NodeRef>) -> NodeRef {
        math("max", vec![self.clone(), other.into()], self.ty())
    }
    /// `x.min( y )` — `MathNode.MIN`.
    pub fn min(&self, other: impl Into<NodeRef>) -> NodeRef {
        math("min", vec![self.clone(), other.into()], self.ty())
    }
    /// `x.clamp( lo, hi )` — `MathNode.CLAMP`.
    pub fn clamp(&self, lo: impl Into<NodeRef>, hi: impl Into<NodeRef>) -> NodeRef {
        math("clamp", vec![self.clone(), lo.into(), hi.into()], self.ty())
    }
    /// `a.dot( b )` — see [`dot`].
    pub fn dot(&self, other: impl Into<NodeRef>) -> NodeRef {
        dot(self.clone(), other)
    }
    /// `a.cross( b )` — see [`cross`].
    pub fn cross(&self, other: impl Into<NodeRef>) -> NodeRef {
        cross(self.clone(), other)
    }
    /// `adjustment.mix( a, b )` — see [`mix`].
    pub fn mix(&self, a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
        // `adjustment.mix( a, b )` in TSL means `mix( a, b, adjustment )`.
        mix(a, b, self.clone())
    }

    // --- swizzles ---
    /// `node[ components ]` — the general form of `.x` / `.xy` / `.rgb`, for
    /// when the component is chosen at build time.
    pub fn swizzle(&self, components: &'static str) -> NodeRef {
        swizzle(self.clone(), components)
    }

    /// `node.x` — the first component.
    pub fn x(&self) -> NodeRef {
        swizzle(self.clone(), "x")
    }
    /// `node.y` — the second component.
    pub fn y(&self) -> NodeRef {
        swizzle(self.clone(), "y")
    }
    /// `node.z` — the third component.
    pub fn z(&self) -> NodeRef {
        swizzle(self.clone(), "z")
    }
    /// `node.w` — the fourth component.
    pub fn w(&self) -> NodeRef {
        swizzle(self.clone(), "w")
    }
    /// `node.xy` — the first two components.
    pub fn xy(&self) -> NodeRef {
        swizzle(self.clone(), "xy")
    }
    /// `node.yz` — the second and third components.
    pub fn yz(&self) -> NodeRef {
        swizzle(self.clone(), "yz")
    }
    /// `node.zw` — the third and fourth components.
    pub fn zw(&self) -> NodeRef {
        swizzle(self.clone(), "zw")
    }
    /// `node.zx` — the third and first components.
    pub fn zx(&self) -> NodeRef {
        swizzle(self.clone(), "zx")
    }
    /// `node.xyz` — the first three components.
    pub fn xyz(&self) -> NodeRef {
        swizzle(self.clone(), "xyz")
    }
    /// `node.xz` — the first and third components.
    pub fn xz(&self) -> NodeRef {
        swizzle(self.clone(), "xz")
    }
    /// `node.zzz` — the third component broadcast to a `vec3`.
    pub fn zzz(&self) -> NodeRef {
        swizzle(self.clone(), "zzz")
    }
    /// `node.rgb` — the first three components, spelled for a color.
    pub fn rgb(&self) -> NodeRef {
        swizzle(self.clone(), "xyz")
    }
    /// `node.a` — the fourth component, spelled for a color's alpha.
    pub fn a(&self) -> NodeRef {
        swizzle(self.clone(), "w")
    }

    /// `vec4( node.x, node.y, z, node.w )` — `SetNode` for `.setZ()`.
    pub fn set_z(&self, z: impl Into<NodeRef>) -> NodeRef {
        join(Type::Vec4, vec![self.x(), self.y(), z.into(), self.w()])
    }

    // --- conversion ---
    /// `type( node )` — cast to another type, a no-op if `node` is already `ty`.
    pub fn to(&self, ty: Type) -> NodeRef {
        if self.ty() == ty {
            return self.clone();
        }
        NodeRef::new(Node::Cast {
            node: self.clone(),
            ty,
        })
    }

    /// `m.element( i )` — a matrix column, or a vector component.
    pub fn element(&self, index: usize) -> NodeRef {
        let ty = match self.ty() {
            Type::Mat4 => Type::Vec4,
            Type::Mat3 => Type::Vec3,
            Type::Mat2 => Type::Vec2,
            other => other.component_type(),
        };
        NodeRef::new(Node::Element {
            node: self.clone(),
            index: constant(Type::U32, vec![index as f64]),
            ty,
        })
    }

    /// `array( … ).element( node )`.
    pub fn element_node(&self, index: NodeRef) -> NodeRef {
        let ty = match self.ty() {
            Type::Mat4 => Type::Vec4,
            Type::Mat3 => Type::Vec3,
            Type::Mat2 => Type::Vec2,
            // An `array< T, N >`'s element is a whole `T`; indexing anything
            // else is a *vector component*, so it is one scalar
            // (`ArrayElementNode.getNodeType()` over `getElementType()`).
            // Without the distinction a `vec2`'s `[ 0 ]` claims to be a
            // `vec2`, which `NodeBuilder.format()` then swizzles down —
            // `nodeVar1[ 0 ].x`, which three does not emit.
            other if matches!(self.node(), Node::ConstArray { .. } | Node::ArrayVar { .. }) => {
                other
            }
            other => other.component_type(),
        };
        NodeRef::new(Node::Element {
            node: self.clone(),
            index,
            ty,
        })
    }

    /// `cond.select( a, b )`.
    pub fn select(&self, a: impl Into<NodeRef>, b: impl Into<NodeRef>) -> NodeRef {
        let a = a.into();
        let ty = a.ty();
        NodeRef::new(Node::Select {
            cond: self.clone(),
            a,
            b: b.into(),
            ty,
        })
    }

    /// `.flipY()` — `FlipNode` over the y component: `vec2( v.x, 1.0 - v.y )`.
    ///
    /// `FlipNode.generate()` does not ask the usage counter for a temp, it
    /// takes one unconditionally (`builder.getVarFromNode( this )`) and assigns
    /// the *source* snippet into it, because it has to read two components of
    /// the source and will not evaluate it twice. So the var here is explicit
    /// rather than a `needs_var` promotion, and it is the flip's var, not the
    /// source's.
    ///
    /// **Divergence, cosmetic** (`docs/nodes.md` §8): three writes the flipped
    /// component as the bare string `1.0 - v.y`; the port builds it out of
    /// `sub`, so it comes out parenthesised as `( 1.0 - v.y )`. Same value,
    /// two characters more.
    pub fn flip_y(&self) -> NodeRef {
        let source = to_var(None, self.clone());
        match self.ty() {
            Type::Vec2 => vec2_join(vec![source.x(), float(1.0).sub(source.y())]),
            Type::Vec3 => vec3_join(vec![source.x(), float(1.0).sub(source.y()), source.z()]),
            Type::Vec4 => vec4_join(vec![
                source.x(),
                float(1.0).sub(source.y()),
                source.z(),
                source.w(),
            ]),
            ty => panic!("flipY() on a {ty:?}"),
        }
    }

    /// `.flipX()` — `FlipNode` over the x component: `vec2( 1.0 - v.x, v.y )`.
    /// Same var and same cosmetic parenthesisation as [`flip_y`](Self::flip_y);
    /// `ReflectorNode`'s default uv, `screenUV.flipX()`, is the caller.
    pub fn flip_x(&self) -> NodeRef {
        let source = to_var(None, self.clone());
        match self.ty() {
            Type::Vec2 => vec2_join(vec![float(1.0).sub(source.x()), source.y()]),
            Type::Vec3 => vec3_join(vec![float(1.0).sub(source.x()), source.y(), source.z()]),
            Type::Vec4 => vec4_join(vec![
                float(1.0).sub(source.x()),
                source.y(),
                source.z(),
                source.w(),
            ]),
            ty => panic!("flipX() on a {ty:?}"),
        }
    }

    /// `node.toVar( name )` — see [`to_var`].
    pub fn to_var(&self, name: &'static str) -> NodeRef {
        to_var(Some(name), self.clone())
    }

    /// `node.context( { … } )` — see [`context`].
    pub fn context(&self, value: ContextValue) -> NodeRef {
        context(self.clone(), value)
    }

    /// `node.isolate()` — see [`isolate`].
    pub fn isolate(&self) -> NodeRef {
        isolate(self.clone())
    }

    /// `node.toVarying( name )` — see [`to_varying`].
    pub fn to_varying(&self, name: &'static str) -> NodeRef {
        to_varying(Some(name), self.clone())
    }

    /// `target.addAssign( value )` — `target = ( target + value )`.
    pub fn add_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.add(value))
    }

    /// `target.subAssign( value )` — `target = ( target - value )`.
    pub fn sub_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.sub(value))
    }

    /// `target.mulAssign( value )` — `target = ( target * value )`.
    pub fn mul_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.mul(value))
    }

    /// `target.divAssign( value )` — `target = ( target / value )`.
    pub fn div_assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        self.assign(self.div(value))
    }

    /// `target.assign( value )` — a statement.
    pub fn assign(&self, value: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Assign {
            target: self.clone(),
            value: value.into(),
        })
    }
}

// ---------------------------------------------------------------------------
// accessors (`three.js/src/nodes/accessors/`)
// ---------------------------------------------------------------------------

/// A module-level TSL constant: one node per thread, built on first use.
///
/// The body is built with no sub-build layer open, whoever asks first. Three's
/// constants are created at import, outside any layer, so `modelViewMatrix`
/// stays `modelViewMatrix` even when the `VERTEX` layer of [`tangent_world`]
/// is the first to reach it.
macro_rules! accessor {
    ($(#[$m:meta])* pub(crate) $name:ident, $body:expr) => {
        $(#[$m])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! {
                static CELL: Lazy<NodeRef> = const { Lazy::new() };
            }
            CELL.with(|c| c.get(|| outside_sub_build(|| $body)))
        }
    };
    ($(#[$m:meta])* $name:ident, $body:expr) => {
        $(#[$m])*
        pub fn $name() -> NodeRef {
            thread_local! {
                static CELL: Lazy<NodeRef> = const { Lazy::new() };
            }
            CELL.with(|c| c.get(|| outside_sub_build(|| $body)))
        }
    };
}

/// Run `f` with no sub-build layer open — see [`accessor!`].
fn outside_sub_build<R>(f: impl FnOnce() -> R) -> R {
    let _top = push_context(|cx| cx.sub_build = None);
    f()
}

accessor!(
    /// `positionGeometry` — the `position` attribute.
    position_geometry,
    attribute("position", Type::Vec3)
);
accessor!(
    /// `normalGeometry` — the `normal` attribute.
    normal_geometry,
    attribute("normal", Type::Vec3)
);
accessor!(
    /// `uv()` — the `uv` attribute, interpolated.
    uv,
    to_varying(None, attribute("uv", Type::Vec2))
);
accessor!(
    /// `uv( 1 )` — the `uv1` attribute (glTF's `TEXCOORD_1`), interpolated.
    /// `TextureNode.getDefaultUV()` picks between this and [`uv`] by the
    /// texture's [`channel`](crate::textures::Texture::channel).
    uv1,
    to_varying(None, attribute("uv1", Type::Vec2))
);
accessor!(
    /// `vertexColor()` over a three-component `color` attribute, widened to a
    /// `vec4` with an alpha of 1. See [`vertex_color`].
    pub(crate) vertex_color_rgb,
    to_varying(
        None,
        vec4_join(vec![attribute("color", Type::Vec3), float(1.0)])
    )
);
accessor!(
    /// `vertexColor()` over a four-component `color` attribute — three's
    /// `vertexAlphas`. See [`vertex_color`].
    pub(crate) vertex_color_rgba,
    to_varying(None, attribute("color", Type::Vec4))
);

/// `vertexColor()` — `VertexColorNode`, the `color` attribute interpolated.
///
/// `VertexColorNode.generate()` declares the node as `vec4` and takes the
/// attribute's own type from the geometry
/// (`builder.getTypeFromAttribute( geometryAttribute )`), so a three-component
/// attribute is widened with an alpha of 1 and a four-component one is read
/// whole. glTF `COLOR_0` is either; `PrimaryIonDrive.glb`'s is `VEC4`, which is
/// the `float32x4` at location 0 in three's dump of
/// `webgpu_postprocessing_bloom`. The widening happens *before* the varying, so
/// the interpolated value is a `vec4` both ways and the fragment stage reads it
/// whole.
///
/// The material graph skips this multiply when there is no `color`
/// attribute. Callers using this accessor directly need that attribute.
pub fn vertex_color(item_size: usize) -> NodeRef {
    match item_size {
        4 => vertex_color_rgba(),
        _ => vertex_color_rgb(),
    }
}
accessor!(
    /// `vertexIndex`.
    vertex_index,
    NodeRef::new(Node::Builtin(Builtin::VertexIndex))
);
accessor!(
    /// `instanceIndex`.
    instance_index,
    NodeRef::new(Node::Builtin(Builtin::InstanceIndex))
);
accessor!(
    /// `invocationLocalIndex` — `@builtin( local_invocation_index )`, compute
    /// only; the entry point declares it only when a kernel reads it.
    invocation_local_index,
    NodeRef::new(Node::Builtin(Builtin::InvocationLocalIndex))
);
accessor!(
    /// `workgroupId` — `@builtin( workgroup_id )`, compute only.
    workgroup_id,
    NodeRef::new(Node::Builtin(Builtin::WorkgroupId))
);
accessor!(
    /// `localId` — `@builtin( local_invocation_id )`, compute only.
    local_id,
    NodeRef::new(Node::Builtin(Builtin::LocalId))
);
accessor!(
    /// `globalId` — `@builtin( global_invocation_id )`, compute only.
    global_id,
    NodeRef::new(Node::Builtin(Builtin::GlobalId))
);
accessor!(
    /// `numWorkgroups` — `@builtin( num_workgroups )`, compute only.
    num_workgroups,
    NodeRef::new(Node::Builtin(Builtin::NumWorkgroups))
);
accessor!(
    /// `subgroupSize` — `@builtin( subgroup_size )`, the number of invocations
    /// in a subgroup (`src/nodes/gpgpu/ComputeBuiltinNode.js:232`). Compute
    /// only, as in three; read in another stage it is three's warning and
    /// `0u`. A kernel that reads it gets `enable subgroups;` and needs a device
    /// with `wgpu::Features::SUBGROUP` — see [`subgroup_add`].
    subgroup_size,
    NodeRef::new(Node::Builtin(Builtin::SubgroupSize))
);
accessor!(
    /// `subgroupIndex` — `@builtin( subgroup_id )`, the index of the
    /// invocation's subgroup within its workgroup
    /// (`src/nodes/core/IndexNode.js:184`). Compute only: three reads it as an
    /// attribute builtin in the vertex stage and through a varying in the
    /// fragment stage, neither of which WGSL allows, so the port refuses both.
    subgroup_index,
    NodeRef::new(Node::Builtin(Builtin::SubgroupIndex))
);
accessor!(
    /// `invocationSubgroupIndex` — `@builtin( subgroup_invocation_id )`, the
    /// invocation's lane within its subgroup
    /// (`src/nodes/core/IndexNode.js:206`). Compute only, like
    /// [`subgroup_index`].
    invocation_subgroup_index,
    NodeRef::new(Node::Builtin(Builtin::InvocationSubgroupIndex))
);
accessor!(
    /// `frontFacing` — `@builtin( front_facing )`, fragment stage only.
    front_facing,
    NodeRef::new(Node::Builtin(Builtin::FrontFacing))
);
accessor!(
    /// `faceDirection` — `float( frontFacing ).mul( 2 ).sub( 1 )`: `1` on a
    /// front face, `-1` on a back face.
    face_direction,
    front_facing().to(Type::F32).mul(2.0).sub(1.0)
);
accessor!(
    /// `screenCoordinate`'s raw source: `@builtin( position )`.
    frag_coord,
    NodeRef::new(Node::Builtin(Builtin::FragCoord))
);

accessor!(
    /// `cameraProjectionMatrix`.
    camera_projection_matrix,
    uniform(
        UniformSource::CameraProjectionMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraProjectionMatrix")
    )
);
accessor!(
    /// `cameraViewMatrix`.
    camera_view_matrix,
    uniform(
        UniformSource::CameraViewMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraViewMatrix")
    )
);
accessor!(
    /// `cameraWorldMatrix`.
    camera_world_matrix,
    uniform(
        UniformSource::CameraWorldMatrix,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraWorldMatrix")
    )
);
accessor!(
    /// `cameraPosition` — the camera's world position, a `vec3` of its own
    /// rather than a column of `cameraWorldMatrix`, because that is the
    /// uniform three declares and names.
    camera_position,
    uniform(
        UniformSource::CameraPosition,
        Type::Vec3,
        UniformGroup::Render,
        Some("cameraPosition")
    )
);
accessor!(
    /// `modelWorldMatrix`.
    model_world_matrix,
    uniform(
        UniformSource::ModelWorldMatrix,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `modelNormalMatrix`.
    model_normal_matrix,
    uniform(
        UniformSource::ModelNormalMatrix,
        Type::Mat3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialColor`.
    material_color,
    uniform(
        UniformSource::MaterialColor,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialOpacity`.
    material_opacity,
    uniform(
        UniformSource::MaterialOpacity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialAlphaTest`.
    material_alpha_test,
    uniform(
        UniformSource::MaterialAlphaTest,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialRotation` — `SpriteMaterial.rotation`, the angle
    /// `SpriteNodeMaterial.setupPositionView()` rotates the quad by when the
    /// material sets no `rotationNode`.
    material_rotation,
    uniform(
        UniformSource::MaterialRotation,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialShininess`.
    material_shininess,
    uniform(
        UniformSource::MaterialShininess,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialSpecular`.
    material_specular,
    uniform(
        UniformSource::MaterialSpecular,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEmissive`.
    material_emissive,
    uniform(
        UniformSource::MaterialEmissive,
        Type::Vec3,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEmissiveIntensity`.
    pub(crate) material_emissive_intensity,
    uniform(
        UniformSource::MaterialEmissiveIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialAOMapIntensity` — the `getFloat( 'aoMapIntensity' )` inside
    /// `MaterialNode.AO`.
    pub(crate) material_ao_map_intensity,
    uniform(
        UniformSource::MaterialAoMapIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLightMapIntensity` — the `getFloat( 'lightMapIntensity' )`
    /// inside `MaterialNode.LIGHT_MAP`.
    pub(crate) material_light_map_intensity,
    uniform(
        UniformSource::MaterialLightMapIntensity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialPointSize` — `PointsMaterial.size`, read from
    /// [`MeshBasicNodeMaterial::size`].
    material_point_size,
    uniform(
        UniformSource::MaterialPointSize,
        Type::F32,
        UniformGroup::Object,
        None
    )
);

// `MaterialNode`'s map-dependent scopes. Three resolves them against
// `builder.material` while the graph builds; the port builds a graph before
// it knows its material, so these take the material and read its maps then.
// Build the node from the material it is set on.

/// `builder.material.side` and `.flatShading` for the window in which a
/// [`material_normal`] / [`material_clearcoat_normal`] is built, which is
/// what three's build reads them from: the side for `negateOnBackSide()` in
/// the TBN frame and `normalView`, flat shading for `normalViewGeometry`.
/// `builder.geometry.hasAttribute( 'tangent' )` is not known until a mesh
/// draws the material, so it stays whatever the enclosing scope says —
/// outside a material setup, no tangent attribute (the derivative frame).
/// See `docs/nodes.md` §68.4.
fn with_material_normal_scope<R>(material: &MeshBasicNodeMaterial, f: impl FnOnce() -> R) -> R {
    let _material = push_context(|cx| {
        cx.material_side = material.side;
        cx.flat_shading = material.flat_shading;
    });
    f()
}

/// `materialNormal` — `MaterialNode.NORMAL`: the material's `normalMap`
/// (scaled by `normalScale`), else its `bumpMap`, else `normalView`.
///
/// Built as three builds it in a `fragmentNode`: outside the `NORMAL`
/// sub-build `setupNormal()` opens, so the TBN frame's vars are unprefixed.
/// The material's `side` and `flat_shading` are read here, as three reads
/// them while it builds; a tangent attribute is not (`docs/nodes.md` §68.4).
pub fn material_normal(material: &MeshBasicNodeMaterial) -> NodeRef {
    with_material_normal_scope(material, || {
        match (&material.normal_map, &material.bump_map) {
            (Some(map), _) => normal_map_scaled_unlayered(texture(map), material_normal_scale()),
            (None, Some(bump)) => {
                bump_map_unlayered(|texture| texture(bump).x(), material_bump_scale())
            }
            (None, None) => normal_view(),
        }
    })
}

/// `materialClearcoatNormal` — `MaterialNode.CLEARCOAT_NORMAL`: the
/// material's `clearcoatNormalMap` (scaled by `clearcoatNormalScale`), else
/// `normalView`. Side and flat shading as for [`material_normal`].
pub fn material_clearcoat_normal(material: &MeshBasicNodeMaterial) -> NodeRef {
    with_material_normal_scope(material, || match &material.clearcoat_normal_map {
        Some(map) => normal_map_scaled_unlayered(texture(map), material_clearcoat_normal_scale()),
        None => normal_view(),
    })
}

/// `materialSpecularStrength` — `MaterialNode.SPECULAR_STRENGTH`: the
/// `specularMap`'s red channel, else `1`.
pub fn material_specular_strength(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.specular_map {
        Some(map) => texture(map).x(),
        None => float(1.0),
    }
}

/// `materialLightMap` — `MaterialNode.LIGHT_MAP`: the `lightMap`'s colour
/// times `lightMapIntensity`, else black.
pub fn material_light_map(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.light_map {
        Some(map) => texture(map).rgb().mul(material_light_map_intensity()),
        None => vec3(0.0, 0.0, 0.0),
    }
}

/// `materialAO` — `MaterialNode.AO`: `( aoMap.r - 1 ) * aoMapIntensity + 1`,
/// else `1`.
pub fn material_ao(material: &MeshBasicNodeMaterial) -> NodeRef {
    match &material.ao_map {
        Some(map) => texture(map)
            .x()
            .sub(float(1.0))
            .mul(material_ao_map_intensity())
            .add(float(1.0)),
        None => float(1.0),
    }
}

accessor!(
    /// `materialEnvIntensity` — `MeshStandardMaterial.envMapIntensity`.
    material_env_intensity,
    uniform(
        UniformSource::MaterialEnvIntensity,
        Type::F32,
        UniformGroup::Object,
        None,
    )
);
accessor!(
    /// `materialReflectivity`.
    material_reflectivity,
    uniform(
        UniformSource::MaterialReflectivity,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialRefractionRatio` — `uniform( 0 ).onObjectUpdate( ( { material
    /// } ) => material.refractionRatio )`: the material's
    /// [`refraction_ratio`](crate::materials::MeshBasicNodeMaterial::refraction_ratio),
    /// per object.
    material_refraction_ratio,
    uniform(
        UniformSource::MaterialRefractionRatio,
        Type::F32,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialEnvRotation` — the env map's rotation matrix.
    material_env_rotation,
    uniform(
        UniformSource::EnvRotationMatrix,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `backgroundRotation`.
    background_rotation,
    uniform(
        UniformSource::BackgroundRotation,
        Type::Mat4,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `backgroundBlurriness`, reused by `Background` as the texture LOD.
    background_blurriness,
    uniform(
        UniformSource::BackgroundBlurriness,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `backgroundIntensity`.
    background_intensity,
    uniform(
        UniformSource::BackgroundIntensity,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `time` — `TimerNode`, seconds since the renderer started.
    time,
    uniform(UniformSource::Time, Type::F32, UniformGroup::Render, None)
);
accessor!(
    /// `viewportSize` — `ScreenNode.SIZE`, the bound target's dimensions.
    viewport_size,
    uniform(
        UniformSource::ViewportSize,
        Type::Vec2,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `viewport` — `ScreenNode.VIEWPORT`, `( x, y, width, height )` in
    /// physical pixels. `.zw` is the pair a screen-space line width divides by.
    viewport,
    uniform(
        UniformSource::Viewport,
        Type::Vec4,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `screenDPR` — `renderer.getPixelRatio()`.
    screen_dpr,
    uniform(
        UniformSource::ScreenDpr,
        Type::F32,
        UniformGroup::Render,
        None
    )
);
accessor!(
    /// `screenSize` — `ScreenNode.SIZE`, the bound target's dimensions in
    /// physical pixels. The same node as [`viewport_size`]: three's
    /// `viewportSize` is the viewport rectangle's `.zw`, and the two only
    /// differ under a viewport smaller than the target, which no page that
    /// reads either sets.
    screen_size,
    viewport_size()
);
accessor!(
    /// `screenCoordinate` — `ScreenNode.COORDINATE`, the fragment's position
    /// in physical pixels: `fragCoord.xy`, y down, as WebGPU has it.
    screen_coordinate,
    frag_coord().xy()
);
accessor!(
    /// `viewportCoordinate` — `ScreenNode.js`: `screenCoordinate.sub(
    /// viewport.xy )`, the fragment's position in physical pixels relative
    /// to the viewport rectangle's corner.
    viewport_coordinate,
    screen_coordinate().sub(viewport().xy())
);
accessor!(
    /// `viewportUV` — `ScreenNode.js`: `viewportCoordinate.div( viewportSize
    /// )`, normalised into `[0,1]` over the viewport rectangle. Three's
    /// `viewportSize` is `viewport.zw`, which is what this divides by
    /// (the port's [`viewport_size`] is the target's size).
    viewport_uv,
    viewport_coordinate().div(viewport().zw())
);
accessor!(
    /// `cameraNear` — `uniform( 'float' ).setName( 'cameraNear' )`, in the
    /// render group: the rendering camera's `near`.
    camera_near,
    uniform(
        UniformSource::CameraNear,
        Type::F32,
        UniformGroup::Render,
        Some("cameraNear")
    )
);
accessor!(
    /// `cameraFar` — as [`camera_near`], from `camera.far`.
    camera_far,
    uniform(
        UniformSource::CameraFar,
        Type::F32,
        UniformGroup::Render,
        Some("cameraFar")
    )
);
accessor!(
    /// `cameraNormalMatrix` — `uniform( camera.normalMatrix ).setName(
    /// 'cameraNormalMatrix' )`, in the render group.
    ///
    /// `WebGPURenderer` never updates a camera's `normalMatrix`, so the value
    /// three uploads is the identity the camera was constructed with; the port
    /// uploads the same (see [`UniformSource::CameraNormalMatrix`]). Under an
    /// `ArrayCamera` three switches to a per-sub-camera array; the port keeps
    /// the one uniform, as it does for [`camera_world_matrix`].
    camera_normal_matrix,
    uniform(
        UniformSource::CameraNormalMatrix,
        Type::Mat3,
        UniformGroup::Render,
        Some("cameraNormalMatrix")
    )
);
accessor!(
    /// `cameraProjectionMatrixInverse`. Named, like the other camera matrices:
    /// `uniform( camera.projectionMatrixInverse ).setName(
    /// 'cameraProjectionMatrixInverse' )`.
    camera_projection_matrix_inverse,
    uniform(
        UniformSource::CameraProjectionMatrixInverse,
        Type::Mat4,
        UniformGroup::Render,
        Some("cameraProjectionMatrixInverse")
    )
);
accessor!(
    /// `modelWorldMatrixInverse` — `object.matrixWorld` inverted, per object.
    /// Unnamed, so it takes a `nodeUniformN` slot.
    model_world_matrix_inverse,
    uniform(
        UniformSource::ModelWorldMatrixInverse,
        Type::Mat4,
        UniformGroup::Object,
        None
    )
);
accessor!(
    /// `materialLineWidth` — `material.linewidth`.
    material_line_width,
    uniform(
        UniformSource::MaterialLineWidth,
        Type::F32,
        UniformGroup::Object,
        None
    )
);

accessor!(
    /// `screenUV` — `ScreenNode`'s `UV` scope: `screenCoordinate.div(
    /// screenSize )`, the fragment's position normalised into `[0,1]`.
    ///
    /// No Y flip, so y points *down*: `ScreenNode` flips only under WebGL
    /// (`builder.renderer.backend.isWebGLBackend`), and `webgpu_skinning`'s
    /// dumped background shader reads `( fragCoord.xy / render.nodeUniform0 ).y`
    /// straight.
    screen_uv,
    frag_coord().xy().div(viewport_size())
);

accessor!(
    /// `positionLocal` — `positionGeometry.toVarying( 'positionLocal' )`, so
    /// that instancing, morphing and skinning can reassign it and so that a
    /// fragment-stage read (the torus knot's `maskNode`) carries it across as a
    /// varying. A varying nothing in the fragment stage asks for stays a plain
    /// `var<private>` in the vertex shader, which is every other material.
    position_local,
    to_varying(Some("positionLocal"), position_geometry())
);
accessor!(
    /// `positionPrevious` — `positionGeometry.toVarying( 'positionPrevious' )`:
    /// the vertex's local position *last frame*, for
    /// [`velocity`](crate::nodes::velocity::velocity). Skinning reassigns it
    /// to the position under last frame's bones when the pass's MRT has a
    /// `velocity` output (`builder.needsPreviousData()`); everything else
    /// leaves it the geometry's position, which is right for a rigid mesh —
    /// its motion is all in the previous model matrix.
    position_previous,
    to_varying(Some("positionPrevious"), position_geometry())
);
accessor!(
    /// `normalLocal`.
    normal_local,
    to_var(Some("normalLocal"), normal_geometry())
);
accessor!(
    /// `modelViewMatrix` — [`mediump_model_view_matrix`] in a var.
    model_view_matrix,
    to_var(Some("modelViewMatrix"), mediump_model_view_matrix())
);
/// `mediumpModelViewMatrix` — `cameraViewMatrix.mul( modelWorldMatrix )`,
/// multiplied on the GPU. No var of its own: [`model_view_matrix`] is this
/// product `toVar`'d.
///
/// Three's is one shared node; this builds a fresh product per call. The
/// vertex stage always reaches the product through `modelViewMatrix`, and the
/// port counts a node's uses across both stages where three counts them per
/// stage, so a shared node read once in a fragment would be promoted to a var
/// there that three writes inline.
pub fn mediump_model_view_matrix() -> NodeRef {
    camera_view_matrix().mul(model_world_matrix())
}
accessor!(
    /// `highpModelViewMatrix` — `uniform( 'mat4' ).onObjectUpdate( … )
    /// .toVar( 'highpModelViewMatrix' )`: `camera.matrixWorldInverse *
    /// object.matrixWorld`, multiplied on the CPU in double precision and
    /// uploaded per object.
    ///
    /// Three's `ArrayCamera` branch (a `uniformArray` indexed by
    /// `cameraIndex`) is not ported; under an `ArrayCamera` the product is the
    /// array camera's own view matrix, as for [`camera_world_matrix`].
    highp_model_view_matrix,
    to_var(
        Some("highpModelViewMatrix"),
        uniform(
            UniformSource::HighpModelViewMatrix,
            Type::Mat4,
            UniformGroup::Object,
            None
        )
    )
);
accessor!(
    /// `highpModelNormalViewMatrix` — `uniform( 'mat3' ).onObjectUpdate( … )
    /// .toVar( 'highpModelNormalViewMatrix' )`: the normal matrix of
    /// [`highp_model_view_matrix`]'s product, per object. Same `ArrayCamera`
    /// caveat.
    highp_model_normal_view_matrix,
    to_var(
        Some("highpModelNormalViewMatrix"),
        uniform(
            UniformSource::HighpModelNormalViewMatrix,
            Type::Mat3,
            UniformGroup::Object,
            None
        )
    )
);

/// `Object3DNode( scope )`'s uniform: unnamed, in the object group, so it
/// takes a `nodeUniformN` slot, as three's does.
fn object_3d_uniform(scope: Object3DScope, object: Option<LiveValue>) -> NodeRef {
    let ty = match scope {
        Object3DScope::Radius => Type::F32,
        _ => Type::Vec3,
    };
    uniform(
        UniformSource::Object3D { scope, object },
        ty,
        UniformGroup::Object,
        None,
    )
}
accessor!(
    /// `modelDirection` — `ModelNode( DIRECTION )`: the drawn object's world
    /// direction (`object.getWorldDirection()`), per object.
    model_direction,
    object_3d_uniform(Object3DScope::Direction, None)
);
accessor!(
    /// `modelPosition` — `ModelNode( POSITION )`: the drawn object's world
    /// position, per object.
    model_position,
    object_3d_uniform(Object3DScope::Position, None)
);
accessor!(
    /// `modelScale` — `ModelNode( SCALE )`: the drawn object's world scale,
    /// per object.
    model_scale,
    object_3d_uniform(Object3DScope::Scale, None)
);
accessor!(
    /// `modelViewPosition` — `ModelNode( VIEW_POSITION )`: the drawn object's
    /// world position in the rendering camera's view space, per object.
    model_view_position,
    object_3d_uniform(Object3DScope::ViewPosition, None)
);
accessor!(
    /// `modelRadius` — `ModelNode( RADIUS )`: the radius of the drawn object's
    /// geometry's bounding sphere in world space, per object.
    model_radius,
    object_3d_uniform(Object3DScope::Radius, None)
);
/// `clipSpace` — `Position.js`' `Fn( builder => builder.context.clipSpace
/// .toVarying( 'v_clipSpace' ) ).once()()`: the material's clip-space vertex
/// output (its `vertexNode`, else `modelViewProjection`), carried into the
/// fragment stage. Fragment stage only, as in three: set up from a
/// vertex-stage node it warns once and yields `vec4()`, where reading the
/// varying would feed the vertex output back into itself.
///
/// The vertex output is not known when the node is made — a material's
/// `vertex_node` is set independently of its `fragment_node` — so the varying
/// wraps a [`CustomNode`] that reads `builder.context.clipSpace` at build
/// time, which [`NodeBuilder::build`](crate::nodes::NodeBuilder::build)
/// installs from the flow's position, as `NodeMaterial.setup()` does.
///
/// Cached in a plain cell, and not filled outside the sub-build layers as an
/// `accessor!` is: nothing in it can take a layer prefix (it holds no var,
/// and the port never prefixes a varying's name), and the stage test runs
/// at build time, not here.
pub fn clip_space() -> NodeRef {
    /// `builder.context.clipSpace`, the varying's value.
    struct ClipSpace;
    impl CustomNode for ClipSpace {
        fn type_name(&self) -> &'static str {
            "ClipSpace"
        }
        fn node_type(&self) -> Type {
            Type::Vec4
        }
        fn setup(&self, builder: &crate::nodes::NodeBuilder) -> NodeRef {
            builder
                .context("clipSpace")
                .unwrap_or_else(|| vec4(0.0, 0.0, 0.0, 0.0))
        }
    }
    /// The `Fn`'s stage test, around the varying.
    struct ClipSpaceFn(NodeRef);
    impl CustomNode for ClipSpaceFn {
        fn type_name(&self) -> &'static str {
            "ClipSpaceFn"
        }
        fn node_type(&self) -> Type {
            Type::Vec4
        }
        // An inlined `Fn()` call: `ShaderCallNodeInternal` is never cached in
        // a var of its own, so `clipSpace` read twice is the varying twice.
        fn is_cacheable(&self) -> bool {
            false
        }
        fn setup(&self, builder: &crate::nodes::NodeBuilder) -> NodeRef {
            if builder.is_fragment_stage() {
                return self.0.clone();
            }
            thread_local! { static WARNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
            if !WARNED.with(|w| w.replace(true)) {
                eprintln!("three-rs: TSL: `clipSpace` is only available in fragment stage.");
            }
            vec4(0.0, 0.0, 0.0, 0.0)
        }
    }
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| {
        c.get(|| {
            custom(ClipSpaceFn(to_varying(
                Some("v_clipSpace"),
                custom(ClipSpace),
            )))
        })
    })
}
/// `positionView` — `Position.js`' `Fn( builder =>
/// builder.context.setupPositionView() ).once( [ 'POSITION', 'VERTEX' ] )`.
pub fn position_view() -> NodeRef {
    if let Some(node) = override_node(|o| &o.position_view) {
        return node;
    }
    position_view_pair().0
}
accessor!(
    /// `positionWorld` — `modelWorldMatrix * vec4( positionLocal, 1 )`, carried
    /// to the fragment stage as `v_positionWorld`.
    position_world,
    to_varying(
        Some("v_positionWorld"),
        model_world_matrix()
            .mul(vec4_join(vec![position_local(), float(1.0)]))
            .xyz()
    )
);
accessor!(
    /// `positionWorldDirection` — `positionLocal.transformDirection(
    /// modelWorldMatrix ).toVarying( 'v_positionWorldDirection' )
    /// .normalize().toVar( 'positionWorldDirection' )`.
    ///
    /// `transformDirection( m )` is `normalize( ( m * vec4( v, 0 ) ).xyz )`, so
    /// the direction is normalised twice: once in the vertex stage before it
    /// becomes a varying and once after the interpolation, which is what
    /// `CubeRenderTarget.fromEquirectangularTexture`'s box shader shows.
    position_world_direction,
    to_var(
        Some("positionWorldDirection"),
        to_varying(
            Some("v_positionWorldDirection"),
            model_world_matrix()
                .mul(vec4_join(vec![position_local(), float(0.0)]))
                .xyz()
                .normalize()
        )
        .normalize()
    )
);
/// `positionViewDirection`.
///
/// `vec3( 0, 0, 1 )` when `builder.camera.isOrthographicCamera` — every view
/// ray of an orthographic camera is parallel to its axis — and
/// `positionView.negate().toVarying( 'v_positionViewDirection' ).normalize()`
/// otherwise (`Position.js`). The camera's kind comes from the build context
/// (`SetupContext::orthographic`), so the two forms get separate cells.
///
/// Not an `accessor!`: `overrideNodes` can replace it wholesale (§27), and a
/// singleton cell would hand the replacement to the next material too. The
/// cell is still filled outside any sub-build layer, as an `accessor!` is,
/// so the first caller's layer (`reflect_view` in the `NORMAL` layer, say)
/// does not prefix the var for every later one.
pub fn position_view_direction() -> NodeRef {
    if let Some(node) = override_node(|o| &o.position_view_direction) {
        return node;
    }
    thread_local! {
        static PERSPECTIVE: Lazy<NodeRef> = const { Lazy::new() };
        static ORTHOGRAPHIC: Lazy<NodeRef> = const { Lazy::new() };
    }
    if current_context(|cx| cx.orthographic_camera) {
        ORTHOGRAPHIC.with(|c| {
            c.get(|| {
                outside_sub_build(|| to_var(Some("positionViewDirection"), vec3(0.0, 0.0, 1.0)))
            })
        })
    } else {
        PERSPECTIVE.with(|c| {
            c.get(|| {
                outside_sub_build(|| {
                    to_var(
                        Some("positionViewDirection"),
                        to_varying(Some("v_positionViewDirection"), position_view().negate())
                            .normalize(),
                    )
                })
            })
        })
    }
}
accessor!(
    /// `normalFlat` — `positionView.dFdx().cross( positionView.dFdy() )
    /// .normalize().toVar( 'normalFlat' )`. `dpdy()` carries WGSL's sign
    /// flip, so this prints as `normalize( cross( dpdx( v_positionView ), -
    /// dpdy( v_positionView ) ) )`.
    normal_flat,
    to_var(
        Some("normalFlat"),
        cross(dpdx(position_view()), dpdy(position_view())).normalize()
    )
);

/// `normalViewGeometry` — `Fn( builder => builder.isFlatShading() ? normalFlat :
/// transformNormalToView( normalLocal ).toVarying( 'v_normalViewGeometry'
/// ).normalize() ).once()().toVar( 'normalViewGeometry' )`.
pub fn normal_view_geometry() -> NodeRef {
    let flat = current_context(|cx| cx.flat_shading);
    if let Some(node) = NORMAL_VIEW_GEOMETRY.with(|m| m.borrow().get(&flat).cloned()) {
        return node;
    }
    let value = if flat {
        normal_flat()
    } else {
        to_varying(
            Some("v_normalViewGeometry"),
            camera_view_matrix()
                .mul(vec4_join(vec![
                    model_normal_matrix().mul(normal_local()),
                    float(0.0),
                ]))
                .xyz()
                .normalize(),
        )
        .normalize()
    };
    let node = to_var(Some("normalViewGeometry"), value);
    NORMAL_VIEW_GEOMETRY.with(|m| m.borrow_mut().insert(flat, node.clone()));
    node
}
/// `normalView` — `Normal.js`' `Fn( … ).once( [ 'NORMAL', 'VERTEX' ] )`.
///
/// Inside the `NORMAL` sub-build layer it is the geometric normal, under the
/// layer-prefixed name `NORMAL_normalView`; outside it, it is the material's
/// `normalNode` (reached through the build context) or, with no normal node,
/// the geometric normal again. Keyed by (layer, normal value) so that two
/// materials in the same process get their own node, which is what three.js'
/// per-build `nodeData` gives it for free.
/// The cache key every node that reads `normalView` shares: the open sub-build
/// layer plus the material's own normal node.
fn normal_key() -> NormalViewKey {
    let layer = current_context(|cx| cx.sub_build);
    let value = if layer.is_some() {
        None
    } else {
        current_context(|cx| cx.setup_normal.clone())
    };
    (
        layer,
        value.as_ref().map(|v| v.key()),
        current_context(|cx| cx.flat_shading),
        current_context(|cx| cx.material_side),
        current_context(|cx| cx.has_tangent),
        // An `overrideNodes( [ [ normalView, … ] ] )` material reads a wholly
        // different `normalView`, so everything cached off it — `normalWorld`,
        // the tangent frame, the TBN matrix — has to be cached separately too.
        override_node(|o| &o.normal_view).map(|n| n.key()),
    )
}

/// The material's normal node for the current build, or `None` inside a
/// sub-build layer, which runs on the geometric normal.
fn normal_value() -> Option<NodeRef> {
    let layer = current_context(|cx| cx.sub_build);
    if layer.is_some() {
        None
    } else {
        current_context(|cx| cx.setup_normal.clone())
    }
}

/// `normalView` — the surface normal in view space, honouring any override
/// installed by [`OverrideNodes::normal_view`].
pub fn normal_view() -> NodeRef {
    // `Node.getShared()`'s override branch: the replacement is returned *as it
    // is*, with no `toVar` of its own, which is why three's deferred resolve
    // shader inlines `nodeVar4.xyz` at every use instead of declaring a
    // `normalView` var.
    if let Some(node) = override_node(|o| &o.normal_view) {
        return node;
    }
    let key = normal_key();
    let flat = current_context(|cx| cx.flat_shading);
    if let Some(node) = NORMAL_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    // Inside the `NORMAL` layer the value is the geometric normal, and
    // `negateOnBackSide()` applies unless the material is flat shaded.
    let node = to_var(
        Some("normalView"),
        match normal_value() {
            Some(value) => value,
            None if flat => normal_view_geometry(),
            None => negate_on_back_side(normal_view_geometry()),
        },
    );
    NORMAL_VIEW.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `tangentView` / `bitangentView` for a geometry with no `tangent` attribute:
/// the derivative frame of `TangentUtils.js`, both `.once( [ 'NORMAL',
/// 'VERTEX' ] )` so they take the layer prefix. They are returned as a pair
/// because `tangentViewFrame` and `bitangentViewFrame` share the `scale` temp.
fn tangent_frame() -> (NodeRef, NodeRef) {
    let key = normal_key();
    if let Some(pair) = TANGENT_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return pair;
    }
    // `builder.subBuildFn === 'VERTEX' || builder.geometry.hasAttribute(
    // 'tangent' )`: the vertex layer always takes the attribute, which reads
    // as zero on a geometry that has none.
    if current_context(|cx| cx.has_tangent || cx.sub_build == Some("VERTEX")) {
        let pair = tangent_attribute_frame();
        TANGENT_VIEW.with(|m| m.borrow_mut().insert(key, pair.clone()));
        return pair;
    }
    // `q1perp = dFdy( positionView ).cross( N )`, `q0perp = N.cross( dFdx(
    // positionView ) )`, with `dFdy` carrying the `- dpdy` sign flip.
    let n = normal_view();
    let q1perp = cross(dpdy(position_view()), n.clone());
    let q0perp = cross(n, dpdx(position_view()));
    let st0 = dpdx(uv());
    let st1 = dpdy(uv());

    let t = q1perp
        .clone()
        .mul(st0.clone().x())
        .add(q0perp.clone().mul(st1.clone().x()));
    let b = q1perp.mul(st0.y()).add(q0perp.mul(st1.y()));
    let det = max(t.clone().dot(t.clone()), b.clone().dot(b.clone()));
    // `det.equal( 0 ).select( 0, det.inverseSqrt() )`, which three.js lowers to
    // an if/else over a shared temp — `Node::Select`'s exact shape.
    let scale = det
        .clone()
        .equal(float(0.0))
        .select(float(0.0), inverse_sqrt(det));

    // `tangentView` / `bitangentView` go through `negateOnBackSide()` too,
    // unless the material is flat shaded.
    let flat = current_context(|cx| cx.flat_shading);
    let frame = |name, value| {
        if flat {
            value
        } else {
            let _ = name;
            negate_on_back_side(value)
        }
    };
    let pair = (
        to_var(
            Some("tangentView"),
            frame(
                "tangentView",
                to_var_untagged("tangentViewFrame", t.mul(scale.clone())),
            ),
        ),
        to_var(
            Some("bitangentView"),
            frame(
                "bitangentView",
                to_var_untagged("bitangentViewFrame", b.mul(scale)),
            ),
        ),
    );
    TANGENT_VIEW.with(|m| m.borrow_mut().insert(key, pair.clone()));
    pair
}

/// `tangentView` / `bitangentView` for a geometry that *has* a `tangent`
/// attribute — `Tangent.js` and `Bitangent.js`' first branch:
///
/// ```text
/// tangentView   = normalize( varying( modelViewMatrix * vec4( tangentLocal, 0 ) ).xyz )
/// bitangentView = normalize( cross( normalView, tangentView ) * tangentGeometry.w )
/// ```
///
/// The bitangent's cross product is hoisted into a varying — and so computed
/// per vertex — only inside the `NORMAL` sub-build, which is
/// `getBitangent()`'s `builder.subBuildFn === 'NORMAL'` test. That is why the
/// dump has one `v_tangentView` shared by both layers but a separate
/// `NORMAL_v_bitangentView`: in the main layer the cross is a fragment
/// expression over the *mapped* normal, in the `NORMAL` layer it is a vertex
/// expression over the geometric one.
fn tangent_attribute_frame() -> (NodeRef, NodeRef) {
    let tangent_geometry = tangent_geometry();
    let tangent_local = tangent_local();

    let flat = current_context(|cx| cx.flat_shading);
    let front_side = |value: NodeRef| {
        if flat {
            value
        } else {
            negate_on_back_side(value)
        }
    };

    // One varying for both layers: three creates it in the shared `VERTEX`
    // sub-build, so the `NORMAL` layer reads the same `v_tangentView` rather
    // than declaring a prefixed one of its own. Filled outside any layer, as
    // an `accessor!` is. Nothing in it takes a prefix today (a varying's name
    // never does, and `modelViewMatrix` is an `accessor!`), so this only keeps
    // a future var inside from inheriting the first caller's layer.
    thread_local! { static TANGENT_VARYING: Lazy<NodeRef> = const { Lazy::new() }; }
    let tangent = TANGENT_VARYING
        .with(|c| {
            c.get(|| {
                outside_sub_build(|| {
                    to_varying(
                        Some("v_tangentView"),
                        model_view_matrix()
                            .mul(vec4_join(vec![tangent_local, float(0.0)]))
                            .xyz(),
                    )
                })
            })
        })
        .normalize();
    let tangent_view = to_var(Some("tangentView"), front_side(tangent));

    // `getBitangent( normalView.cross( tangentView ), 'v_bitangentView' )`.
    let cross_normal_tangent = cross(normal_view(), tangent_view.clone()).mul(tangent_geometry.w());
    let in_normal_layer = current_context(|cx| cx.sub_build) == Some("NORMAL");
    let bitangent = if in_normal_layer && !flat {
        // The varying's name goes through `getSubBuildProperty()` here because
        // the node carries the layer; `v_tangentView` above does not, because
        // it is created in the shared `VERTEX` layer first.
        to_varying(Some("NORMAL_v_bitangentView"), cross_normal_tangent)
    } else {
        cross_normal_tangent
    }
    .normalize();
    let bitangent_view = to_var(Some("bitangentView"), front_side(bitangent));

    (tangent_view, bitangent_view)
}

/// `tangentView`.
pub fn tangent_view() -> NodeRef {
    tangent_frame().0
}

/// `bitangentView`.
pub fn bitangent_view() -> NodeRef {
    tangent_frame().1
}

accessor!(
    /// `tangentGeometry` — `attribute( 'tangent', 'vec4' )`: the geometry's
    /// tangent, its handedness in `w`.
    tangent_geometry,
    attribute("tangent", Type::Vec4)
);
accessor!(
    /// `tangentLocal` — `tangentGeometry.xyz.toVar( 'tangentLocal' )`.
    tangent_local,
    to_var(Some("tangentLocal"), tangent_geometry().xyz())
);

/// One node per [`normal_key`]: the stand-in for three's per-build
/// `nodeData` that every accessor reading `normalView`, the sub-build layer or
/// the material's shading flags needs, so a second material in the process
/// does not inherit the first one's node.
fn keyed_by_normal(
    cell: &'static std::thread::LocalKey<RefCell<HashMap<NormalViewKey, NodeRef>>>,
    build: impl FnOnce() -> NodeRef,
) -> NodeRef {
    let key = normal_key();
    if let Some(node) = cell.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = build();
    cell.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `tangentWorld` — `tangentView.transformDirection( cameraWorldMatrix )
/// .toVarying( 'v_tangentWorld' ).normalize().toVar( 'tangentWorld' )`.
///
/// The varying's value is built in the `VERTEX` sub-build, as three builds a
/// varying's node, so its `tangentView` is the tangent attribute's
/// (`VERTEX_tangentView`) whether or not the geometry has one — which is what
/// three's dump shows, a zero tangent included.
pub fn tangent_world() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        let world = in_sub_build("VERTEX", || {
            transform_direction(camera_world_matrix(), tangent_view())
        });
        to_var(
            Some("tangentWorld"),
            to_varying(Some("v_tangentWorld"), world).normalize(),
        )
    })
}

/// `Bitangent.js`' `getBitangent( crossNormalTangent, varyingName )`:
/// `crossNormalTangent.mul( tangentGeometry.w ).xyz`, hoisted into a varying
/// only inside the `NORMAL` sub-build of a smooth-shaded material — three
/// names it through `getSubBuildProperty()`, hence the prefixed name.
///
/// **Divergence:** three's `getBitangent` is `.once( [ 'NORMAL' ] )`, a cache
/// that ignores its arguments, so whichever of `bitangentGeometry`,
/// `bitangentLocal` and `bitangentWorld` a material builds first lends its
/// cross product to the other two. Each one here keeps its own.
fn get_bitangent(cross_normal_tangent: NodeRef, varying_in_normal_layer: &'static str) -> NodeRef {
    let bitangent = cross_normal_tangent.mul(tangent_geometry().w());
    let in_normal_layer = current_context(|cx| cx.sub_build) == Some("NORMAL");
    if in_normal_layer && !current_context(|cx| cx.flat_shading) {
        to_varying(Some(varying_in_normal_layer), bitangent)
    } else {
        bitangent
    }
}

/// `bitangentGeometry` — `getBitangent( normalGeometry.cross( tangentGeometry
/// ), 'v_bitangentGeometry' ).normalize().toVar( 'bitangentGeometry' )`.
pub fn bitangent_geometry() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentGeometry"),
            get_bitangent(
                cross(normal_geometry(), tangent_geometry().xyz()),
                "NORMAL_v_bitangentGeometry",
            )
            .normalize(),
        )
    })
}

/// `bitangentLocal` — `getBitangent( normalLocal.cross( tangentLocal ),
/// 'v_bitangentLocal' ).normalize().toVar( 'bitangentLocal' )`.
pub fn bitangent_local() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentLocal"),
            get_bitangent(
                cross(normal_local(), tangent_local()),
                "NORMAL_v_bitangentLocal",
            )
            .normalize(),
        )
    })
}

/// `bitangentWorld` — `getBitangent( normalWorld.cross( tangentWorld ),
/// 'v_bitangentWorld' ).normalize().toVar( 'bitangentWorld' )`.
pub fn bitangent_world() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("bitangentWorld"),
            get_bitangent(
                cross(normal_world(), tangent_world()),
                "NORMAL_v_bitangentWorld",
            )
            .normalize(),
        )
    })
}

/// `parallaxDirection` — `AccessorsUtils.js`' `positionViewDirection.mul(
/// TBNViewMatrix )`: the view direction in tangent space, unnormalised (three
/// leaves its `.normalize()` commented out).
pub fn parallax_direction() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || position_view_direction().mul(tbn_view_matrix()))
}

/// `parallaxUV( uv, scale )` — `uv.sub( parallaxDirection.mul( scale ) )`.
/// The difference is a `vec3`, as three's is: the `vec2` uv is widened to
/// meet the direction, so take `.xy()` for a texture coordinate.
pub fn parallax_uv(uv: impl Into<NodeRef>, scale: impl Into<NodeRef>) -> NodeRef {
    uv.into().sub(parallax_direction().mul(scale.into()))
}

/// Build [parallax_uv] with the same mapped view normal as the material.
/// Three resolves normalView at shader build time. A graph assembled before
/// material setup can supply that normal here for the derivative TBN frame.
pub fn parallax_uv_with_normal(
    uv: impl Into<NodeRef>,
    scale: impl Into<NodeRef>,
    normal: NodeRef,
) -> NodeRef {
    let _normal = push_context(|cx| cx.setup_normal = Some(normal));
    parallax_uv(uv, scale)
}

/// `normalWorld` — `normalView` rotated out of view space.
pub fn normal_world() -> NodeRef {
    let key = normal_key();
    if let Some(node) = NORMAL_WORLD.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("normalWorld"),
        vec4_join(vec![normal_view(), float(0.0)])
            .mul(camera_view_matrix())
            .xyz()
            .normalize(),
    );
    NORMAL_WORLD.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}
accessor!(
    /// `normalWorldGeometry`.
    normal_world_geometry,
    to_var(
        Some("normalWorldGeometry"),
        to_varying(
            Some("v_normalWorldGeometry"),
            vec4_join(vec![normal_view_geometry(), float(0.0)])
                .mul(camera_view_matrix())
                .xyz()
                .normalize()
        )
        .normalize()
    )
);
/// `modelViewProjection` — `builder.context.setupModelViewProjection()`.
pub fn model_view_projection() -> NodeRef {
    position_view_pair().1
}
/// `reflectView` — `ReflectVector.js`' `positionViewDirection.negate()
/// .reflect( normalView )`: the view ray mirrored about the normal, in view
/// space.
pub fn reflect_view() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        reflect(position_view_direction().negate(), normal_view())
    })
}
/// `refractView` — `positionViewDirection.negate().refract( normalView,
/// materialRefractionRatio )`: the view ray bent by the material's
/// `refraction_ratio`, in view space.
pub fn refract_view() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        refract(
            position_view_direction().negate(),
            normal_view(),
            material_refraction_ratio(),
        )
    })
}
/// `reflectVector` — `reflectView.transformDirection( cameraWorldMatrix )
/// .toVar( 'reflectVector' )`, in world space. Keyed on the normal like
/// [`reflect_view`], which it reads.
pub fn reflect_vector() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("reflectVector"),
            transform_direction(camera_world_matrix(), reflect_view()),
        )
    })
}
/// `refractVector` — `refractView.transformDirection( cameraWorldMatrix )
/// .toVar( 'refractVector' )`, in world space.
pub fn refract_vector() -> NodeRef {
    thread_local! {
        static CELL: RefCell<HashMap<NormalViewKey, NodeRef>> = RefCell::new(HashMap::new());
    }
    keyed_by_normal(&CELL, || {
        to_var(
            Some("refractVector"),
            transform_direction(camera_world_matrix(), refract_view()),
        )
    })
}

// Properties the material setup assigns to explicitly.
/// `diffuseColor` — the `DiffuseColor` property, `NodeMaterial::setup_diffuse_color()`'s output.
pub fn diffuse_color() -> NodeRef {
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| c.get(|| property("DiffuseColor", Type::Vec4)))
}

macro_rules! prop {
    ($(#[$meta:meta])* pub(crate) $name:ident, $wgsl:literal, $ty:expr) => {
        $(#[$meta])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| property($wgsl, $ty)))
        }
    };
    ($(#[$meta:meta])* $name:ident, $wgsl:literal, $ty:expr) => {
        $(#[$meta])*
        pub fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| property($wgsl, $ty)))
        }
    };
}

prop!(
    /// `output` — the fragment output color property, `Output`.
    output_property,
    "Output",
    Type::Vec4
);
prop!(pub(crate) total_diffuse, "totalDiffuse", Type::Vec3);
prop!(pub(crate) total_specular, "totalSpecular", Type::Vec3);
prop!(pub(crate) outgoing_light, "outgoingLight", Type::Vec3);
prop!(
    /// `shininess` — `MeshPhongNodeMaterial`'s specular exponent property.
    shininess,
    "Shininess",
    Type::F32
);
prop!(
    /// `specularColor`.
    specular_color,
    "SpecularColor",
    Type::Vec3
);
prop!(
    /// `emissive` — the `EmissiveColor` property.
    emissive_color,
    "EmissiveColor",
    Type::Vec3
);
prop!(
    /// `pointWidth` — `PropertyNode.js`' `float` property `pointWidth`, a
    /// `var<private>` a graph assigns and reads; nothing in three writes it.
    point_width,
    "pointWidth",
    Type::F32
);
/// `PropertyNode`'s `ambientOcclusion` — the **property** three names
/// `AmbientOcclusion`, which `NodeMaterial.setupAmbientOcclusion()` writes from
/// `materialAO` and the lighting model's own `ambientOcclusion` *var* then
/// multiplies itself by. The two are different names in the WGSL and different
/// things here; see [`ambient_occlusion`] for the var.
pub(crate) fn ambient_occlusion_property() -> NodeRef {
    thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
    CELL.with(|c| c.get(|| property("AmbientOcclusion", Type::F32)))
}

/// `LightingContextNode.getContext()`'s accumulators. These are **vars**, not
/// properties: three.js builds them as `vec3().toVar( 'directDiffuse' )` /
/// `float( 1 ).toVar( 'ambientOcclusion' )`, so each one's initialiser is
/// emitted where the flow first reads it rather than up front — which is why the
/// dumps interleave `directSpecular = vec3<f32>( 0.0, 0.0, 0.0 )` with the
/// light's own statements.
macro_rules! lighting_var {
    ($(#[$meta:meta])* pub(crate) $name:ident, $wgsl:literal, $init:expr) => {
        $(#[$meta])*
        pub(crate) fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| to_var_untagged($wgsl, $init)))
        }
    };
    ($(#[$meta:meta])* $name:ident, $wgsl:literal, $init:expr) => {
        $(#[$meta])*
        pub fn $name() -> NodeRef {
            thread_local! { static CELL: Lazy<NodeRef> = const { Lazy::new() }; }
            CELL.with(|c| c.get(|| to_var_untagged($wgsl, $init)))
        }
    };
}

lighting_var!(pub(crate) direct_diffuse, "directDiffuse", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) direct_specular, "directSpecular", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) indirect_diffuse, "indirectDiffuse", vec3(0.0, 0.0, 0.0));
lighting_var!(pub(crate) indirect_specular, "indirectSpecular", vec3(0.0, 0.0, 0.0));
lighting_var!(
    /// `LightingContextNode.getContext()`'s `irradiance` accumulator.
    irradiance,
    "irradiance",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    /// `LightingContextNode.getContext()`'s `ambientOcclusion` accumulator.
    ambient_occlusion,
    "ambientOcclusion",
    float(1.0)
);
// `radiance` / `iblIrradiance` are `vec3().toVar()` on the lighting context
// too; nothing adds to them without an environment node.
lighting_var!(
    /// `LightingContextNode.getContext()`'s `radiance` accumulator.
    radiance,
    "radiance",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    /// `LightingContextNode.getContext()`'s `iblIrradiance` accumulator.
    ibl_irradiance,
    "iblIrradiance",
    vec3(0.0, 0.0, 0.0)
);

// `PhysicalLightingModel`'s properties.
prop!(
    /// `metalness` — the `Metalness` property.
    metalness,
    "Metalness",
    Type::F32
);
prop!(pub(crate) single_scattering, "singleScattering", Type::Vec3);
prop!(pub(crate) multi_scattering, "multiScattering", Type::Vec3);
prop!(
    /// `roughness` — the `Roughness` property.
    roughness,
    "Roughness",
    Type::F32
);
prop!(
    /// `specularColorBlended`.
    specular_color_blended,
    "SpecularColorBlended",
    Type::Vec3
);
prop!(
    /// `specularF90`.
    specular_f90,
    "SpecularF90",
    Type::F32
);
// `MeshPhysicalNodeMaterial.setupSpecular()`'s `ior` property.
prop!(
    /// `ior` — the `IOR` property.
    ior,
    "IOR",
    Type::F32
);
prop!(
    /// `diffuseContribution`.
    diffuse_contribution,
    "DiffuseContribution",
    Type::Vec3
);
// `MeshPhysicalNodeMaterial.setupVariants()`' sheen properties, and the two
// accumulators `PhysicalLightingModel.start()` declares for them. The
// accumulators are `vec3().toVar( 'sheenSpecularDirect' )` in three; they are
// written before anything reads them either way, so a property is the same
// WGSL.
prop!(
    /// `sheen` — the `Sheen` property.
    sheen,
    "Sheen",
    Type::Vec3
);
prop!(
    /// `sheenRoughness`.
    sheen_roughness,
    "SheenRoughness",
    Type::F32
);
prop!(pub(crate) sheen_specular_direct, "sheenSpecularDirect", Type::Vec3);
prop!(pub(crate) sheen_specular_indirect, "sheenSpecularIndirect", Type::Vec3);
// `MeshPhysicalNodeMaterial.setupVariants()`' diffuse-roughness property.
prop!(
    /// `diffuseRoughness`.
    diffuse_roughness,
    "DiffuseRoughness",
    Type::F32
);
// `MeshPhysicalNodeMaterial.setupVariants()`' iridescence properties.
prop!(
    /// `iridescence` — the `Iridescence` property.
    iridescence,
    "Iridescence",
    Type::F32
);
prop!(
    /// `iridescenceIOR` — the `IridescenceIOR` property.
    iridescence_ior,
    "IridescenceIOR",
    Type::F32
);
prop!(
    /// `iridescenceThickness` — the `IridescenceThickness` property, in
    /// nanometres.
    iridescence_thickness,
    "IridescenceThickness",
    Type::F32
);
prop!(
    pub(crate) single_scattering_dielectric,
    "singleScatteringDielectric",
    Type::Vec3
);
prop!(
    pub(crate) multi_scattering_dielectric,
    "multiScatteringDielectric",
    Type::Vec3
);
prop!(
    pub(crate) single_scattering_metallic,
    "singleScatteringMetallic",
    Type::Vec3
);
prop!(
    pub(crate) multi_scattering_metallic,
    "multiScatteringMetallic",
    Type::Vec3
);

// `MeshPhysicalNodeMaterial.setupVariants()`' anisotropy and clearcoat
// properties.
prop!(
    /// `anisotropy` — the `Anisotropy` property.
    anisotropy,
    "Anisotropy",
    Type::F32
);
prop!(
    /// `alphaT`.
    alpha_t,
    "AlphaT",
    Type::F32
);
prop!(
    /// `anisotropyT`.
    anisotropy_t,
    "AnisotropyT",
    Type::Vec3
);
prop!(
    /// `anisotropyB`.
    anisotropy_b,
    "AnisotropyB",
    Type::Vec3
);
prop!(
    /// `clearcoat` — the `Clearcoat` property.
    clearcoat,
    "Clearcoat",
    Type::F32
);
prop!(
    /// `clearcoatRoughness`.
    clearcoat_roughness,
    "ClearcoatRoughness",
    Type::F32
);

// ... and its transmission ones.
prop!(
    /// `transmission` — the `Transmission` property.
    transmission,
    "Transmission",
    Type::F32
);
prop!(
    /// `dispersion` — the `Dispersion` property.
    dispersion,
    "Dispersion",
    Type::F32
);
prop!(
    /// `thickness` — the `Thickness` property.
    thickness,
    "Thickness",
    Type::F32
);
prop!(
    /// `attenuationDistance`.
    attenuation_distance,
    "AttenuationDistance",
    Type::F32
);
prop!(
    /// `attenuationColor`.
    attenuation_color,
    "AttenuationColor",
    Type::Vec3
);

// `PhysicalLightingModel.start()`'s clearcoat accumulators — vars, like the
// lighting context's, so their zeros land at the first read.
lighting_var!(pub(crate) clearcoat_radiance, "clearcoatRadiance", vec3(0.0, 0.0, 0.0));
lighting_var!(
    pub(crate) clearcoat_specular_direct,
    "clearcoatSpecularDirect",
    vec3(0.0, 0.0, 0.0)
);
lighting_var!(
    pub(crate) clearcoat_specular_indirect,
    "clearcoatSpecularIndirect",
    vec3(0.0, 0.0, 0.0)
);

thread_local! {
    /// `clearcoatNormalView`'s node per `setupClearcoatNormal` value, the
    /// clearcoat twin of `NORMAL_VIEW`.
    static CLEARCOAT_NORMAL_VIEW: RefCell<HashMap<Option<usize>, NodeRef>> =
        RefCell::new(HashMap::new());
}

/// Install the material's clearcoat normal node for the duration of `f` —
/// `MeshPhysicalNodeMaterial.setup()`'s `builder.context.setupClearcoatNormal`.
pub(crate) fn with_clearcoat_normal<R>(normal: Option<NodeRef>, f: impl FnOnce() -> R) -> R {
    let _clearcoat = push_context(|cx| cx.setup_clearcoat_normal = normal);
    f()
}

/// `clearcoatNormalView` — `Normal.js`' var, whose value is the material's
/// clearcoat normal map through the `NORMAL` sub-build, or — when the material
/// has none — `MaterialNode.CLEARCOAT_NORMAL`'s `normalView` *as read inside
/// that sub-build*: the geometric normal, `NORMAL_normalView`, not the
/// material's normal-mapped one. A coat with no map of its own is smooth over
/// a bumpy base, which is the whole look of `webgpu_clearcoat`'s carbon fibre
/// and car paint.
pub fn clearcoat_normal_view() -> NodeRef {
    let value = current_context(|cx| cx.setup_clearcoat_normal.clone());
    let key = value.as_ref().map(|v| v.key());
    if let Some(node) = CLEARCOAT_NORMAL_VIEW.with(|m| m.borrow().get(&key).cloned()) {
        return node;
    }
    let node = to_var(
        Some("clearcoatNormalView"),
        value.unwrap_or_else(|| in_sub_build("NORMAL", normal_view)),
    );
    CLEARCOAT_NORMAL_VIEW.with(|m| m.borrow_mut().insert(key, node.clone()));
    node
}

/// `AccessorsUtils.js`' `bentNormalView` — Filament's anisotropic bent normal,
/// the reflection normal an anisotropic surface uses for IBL radiance:
///
/// ```text
/// bentNormal = normalize( cross( cross( anisotropyB, V ), anisotropyB ) )
/// bentNormal = normalize( mix( bentNormal, normalView,
///                              pow4( 1 - anisotropy * ( 1 - roughness ) ) ) )
/// ```
pub fn bent_normal_view() -> NodeRef {
    let bent = cross(
        cross(anisotropy_b(), position_view_direction()),
        anisotropy_b(),
    )
    .normalize();
    // `anisotropy.mul( roughness.oneMinus() ).oneMinus().pow2().pow2()` — two
    // squarings, so the base is a var read twice and the square again.
    let base = to_var(None, anisotropy().mul(roughness().one_minus()).one_minus());
    let squared = to_var(None, base.clone().mul(base));
    mix(bent, normal_view(), squared.clone().mul(squared)).normalize()
}

// ---------------------------------------------------------------------------
// textures
// ---------------------------------------------------------------------------

pub(crate) fn texture_node(
    source: TextureSource,
    uv: NodeRef,
    mode: SampleMode,
    ty: Type,
) -> NodeRef {
    if let TextureSource::Texture2D(map) = &source {
        assert!(
            !map.is_array()
                || matches!(mode, SampleMode::SampleLayer(_) | SampleMode::LoadLayer(_)),
            "three-rs: use texture_array(map, uv, layer) to select an array layer"
        );
    }
    NodeRef::new(Node::Texture {
        texture: Rc::new(source),
        uv,
        mode,
        ty,
    })
}

/// The `texture.matrix * vec3( uv, 1.0 )` transform `TextureNode.setupUV()`
/// applies before sampling. `key` identifies the texture the matrix belongs to
/// (`(kind tag, texture id)`), so that two samples of the same map share one
/// uniform member the way three.js' per-texture `uniform( texture.matrix )`
/// does — `BumpMapNode` samples its map three times.
fn transformed_uv(uv: NodeRef, key: (u8, usize), matrix: Matrix3) -> NodeRef {
    thread_local! {
        static CACHE: RefCell<HashMap<(u8, usize), NodeRef>> = RefCell::new(HashMap::new());
    }
    let matrix_uniform = CACHE.with(|c| {
        c.borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                uniform(
                    UniformSource::Value(
                        matrix
                            .to_padded_f32_array()
                            .iter()
                            .map(|&v| v as f64)
                            .collect(),
                    ),
                    Type::Mat3,
                    UniformGroup::Object,
                    None,
                )
            })
            .clone()
    });
    matrix_uniform.mul(vec3_join(vec![uv, float(1.0)])).xy()
}

/// `TextureNode.getDefaultUV()` — `uv( texture.channel )`.
fn default_uv(map: &Texture) -> NodeRef {
    match map.channel() {
        0 => uv(),
        _ => uv1(),
    }
}

/// `texture( map )`.
///
/// `TextureNode.setup()` asks the builder context before it falls back to
/// the default uv: `builder.context.getUV( this )` replaces `uv()` (and the
/// map's uv matrix is still applied after it), and
/// `builder.context.getTextureLevel( this )` gives the tap a level, which
/// makes a filtered `textureSample` a `textureSampleLevel`. Both keys are
/// read from the context in force when the tap is made — a material's
/// [`context_node`](crate::materials::MeshBasicNodeMaterial::context_node)
/// during its setup, or a [`context`] around an inline body. An unfilterable
/// map keeps its `textureLoad`, which already reads level 0.
pub fn texture(map: &Texture) -> NodeRef {
    let (get_uv, level) = current_context(|cx| {
        (
            cx.extra.get("getUV").cloned(),
            cx.extra.get("getTextureLevel").cloned(),
        )
    });
    let uv = get_uv.unwrap_or_else(|| default_uv(map));
    let mode = match (sample_mode_for(map), level) {
        (SampleMode::Sample, Some(level)) => SampleMode::Level(level),
        (mode, _) => mode,
    };
    texture_node(
        TextureSource::Texture2D(map.clone()),
        transformed_uv(uv, (0, map.id()), map.matrix()),
        mode,
        texture_type_for(map),
    )
}

/// `texture( map ).context( { getUV: () => coord } )` — the map read at a
/// coordinate the *context* supplies. `TextureNode.setup()` takes `getUV()`'s
/// node in place of the default `uv()` and then still applies
/// `getTransformedUV()`, so unlike [`texture_uv`] the tap goes through the
/// map's `mat3x3` uv matrix — one shared per map, as [`texture`]'s is.
/// `ToonLightingModel`'s gradient lookup is the caller.
pub fn texture_with_uv(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        transformed_uv(coord, (0, map.id()), map.matrix()),
        sample_mode_for(map),
        texture_type_for(map),
    )
}

/// `texture3D( texture, null, level )` — `Texture3DNode` with a level, which
/// is how both volume pages read their volume: `textureSampleLevel` at a
/// fixed level, never the implicit-derivative `textureSample` a raymarch loop
/// could not use. The node is a handle for `.sample()` and `.normal()`, the
/// two things a raymarcher calls on it.
///
/// [`texture_3d_sampled`] is `texture3D( texture )`, with no level: the
/// colour lookup of `Lut3DNode`, a plain `textureSample`.
#[derive(Clone, Debug)]
pub struct Texture3DNode {
    source: Rc<TextureSource>,
    level: Option<NodeRef>,
}

/// `texture3D( texture, null, level )`.
pub fn texture_3d(texture: &crate::textures::Data3DTexture, level: NodeRef) -> Texture3DNode {
    Texture3DNode {
        source: Rc::new(TextureSource::Texture3D(texture.clone())),
        level: Some(level),
    }
}

/// `texture3D( texture )` — no level, so `.sample( uvw )` is
/// `textureSample`, with the implicit derivatives only a fragment stage has.
/// `webgpu_postprocessing_3dlut` reads its lookup table through one.
pub fn texture_3d_sampled(texture: &crate::textures::Data3DTexture) -> Texture3DNode {
    Texture3DNode {
        source: Rc::new(TextureSource::Texture3D(texture.clone())),
        level: None,
    }
}

impl Texture3DNode {
    /// `textureSampleLevel` at the node's level, or `textureSample` without
    /// one.
    fn mode(&self) -> SampleMode {
        match &self.level {
            Some(level) => SampleMode::Level(level.clone()),
            None => SampleMode::Sample,
        }
    }

    /// `node.sample( uv )` — the `vec4` texel at `uv` in `[ 0, 1 ]³`.
    pub fn sample(&self, uv: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            uv: uv.into(),
            mode: self.mode(),
            ty: Type::Vec4,
        })
    }

    /// `node.sample( uv ).r`. Three builds the texture node itself as a
    /// `float` when only `.r` is read, so its var is an `f32` holding
    /// `textureSampleLevel( … ).x` rather than a `vec4` swizzled afterwards;
    /// this is the node that reproduces that.
    pub fn sample_r(&self, uv: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            uv: uv.into(),
            mode: self.mode(),
            ty: Type::F32,
        })
    }

    /// `Texture3DNode.normal( uv )` — the volume's gradient at `uv` by central
    /// differences of `.r`, 0.01 apart, and the inward axis on the six faces
    /// of the unit cube. The `If().ElseIf()…Else()` chain nests exactly as
    /// three's does.
    pub fn normal(&self, uv: NodeRef) -> NodeRef {
        let epsilon = 0.0001;
        let ret = to_var(None, vec3(0.0, 0.0, 0.0));
        let step = 0.01;
        let x = self
            .sample_r(uv.add(vec3(-step, 0.0, 0.0)))
            .sub(self.sample_r(uv.add(vec3(step, 0.0, 0.0))));
        let y = self
            .sample_r(uv.add(vec3(0.0, -step, 0.0)))
            .sub(self.sample_r(uv.add(vec3(0.0, step, 0.0))));
        let z = self
            .sample_r(uv.add(vec3(0.0, 0.0, -step)))
            .sub(self.sample_r(uv.add(vec3(0.0, 0.0, step))));
        let arms = [
            (uv.x().less_than(epsilon), vec3(1.0, 0.0, 0.0)),
            (uv.y().less_than(epsilon), vec3(0.0, 1.0, 0.0)),
            (uv.z().less_than(epsilon), vec3(0.0, 0.0, 1.0)),
            (uv.x().greater_than(1.0 - epsilon), vec3(-1.0, 0.0, 0.0)),
            (uv.y().greater_than(1.0 - epsilon), vec3(0.0, -1.0, 0.0)),
            (uv.z().greater_than(1.0 - epsilon), vec3(0.0, 0.0, -1.0)),
        ];
        let mut chain = vec![ret.assign(vec3_join(vec![x, y, z]))];
        for (cond, axis) in arms.into_iter().rev() {
            chain = vec![if_else(cond, vec![ret.assign(axis)], chain)];
        }
        let mut statements = vec![ret.clone()];
        statements.extend(chain);
        block(statements, ret.normalize())
    }
}

/// `storageTexture( texture )` — a `StorageTextureNode`, write-only until
/// [`set_access`](Self::set_access) says otherwise. It is the handle
/// [`texture_store`] writes through and [`load`](Self::load) reads through;
/// sampling the same texture in a material is `texture( texture )`, a
/// different binding.
#[derive(Clone, Debug)]
pub struct StorageTextureNode {
    source: Rc<TextureSource>,
}

/// `storageTexture( StorageTexture )`.
pub fn storage_texture(texture: &Texture) -> StorageTextureNode {
    assert!(
        texture.is_storage(),
        "three-rs: storageTexture() needs a Texture::storage()"
    );
    StorageTextureNode {
        source: Rc::new(TextureSource::Storage(
            texture.clone(),
            crate::nodes::node::StorageAccess::WriteOnly,
        )),
    }
}

/// `storageTexture3D( Storage3DTexture )`
/// (`src/nodes/accessors/StorageTexture3DNode.js:100`), the one-argument form;
/// the coordinate and value are [`texture_store`]'s, as for
/// [`storage_texture`].
pub fn storage_texture_3d(texture: &crate::textures::Data3DTexture) -> StorageTextureNode {
    assert!(
        texture.is_storage(),
        "three-rs: storageTexture() needs a Data3DTexture::storage()"
    );
    StorageTextureNode {
        source: Rc::new(TextureSource::Storage3D(
            texture.clone(),
            crate::nodes::node::StorageAccess::WriteOnly,
        )),
    }
}

impl StorageTextureNode {
    /// `.setAccess( NodeAccess.* )`.
    pub fn set_access(self, access: crate::nodes::node::StorageAccess) -> Self {
        let source = match &*self.source {
            TextureSource::Storage(t, _) => TextureSource::Storage(t.clone(), access),
            TextureSource::Storage3D(t, _) => TextureSource::Storage3D(t.clone(), access),
            _ => unreachable!("three-rs: a StorageTextureNode holds a storage source"),
        };
        Self {
            source: Rc::new(source),
        }
    }

    /// `.load( coord )` — `textureLoad( t, coord )`, the texel at an integer
    /// coordinate, with no level (`generateStorageTextureLoad()`).
    pub fn load(&self, coord: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Texture {
            texture: self.source.clone(),
            uv: coord.into(),
            mode: SampleMode::StorageLoad,
            ty: Type::Vec4,
        })
    }
}

/// `textureStore( storageTexture, coord, value )` — a statement. `coord` is a
/// `uvec2` (a `uvec3` for a 3D texture) or anything that converts to one;
/// `value` is widened to a `vec4`.
pub fn texture_store(
    texture: &StorageTextureNode,
    coord: impl Into<NodeRef>,
    value: impl Into<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::TextureStore {
        texture: texture.source.clone(),
        coord: coord.into(),
        value: value.into(),
    })
}

/// `NodeUtils.getTextureType( texture )`'s component count: an `RGFormat`
/// map (the DFG LUT, VSM's moment targets) is a `vec2` node, so the builder
/// caches `textureSample( … ).xy` in a `vec2<f32>` var rather than keeping
/// the whole `vec4`; a `RedFormat` map (`DepthOfFieldNode`'s CoC targets, a
/// toon gradient ramp) is a `float` node read as `textureSample( … ).x`.
///
/// A [`Texture`] carries only its wgpu format, not three's `format` / `type`
/// pair, so the decision is made from the wgpu format with three's mapping
/// spelled out: a depth format is `float` (`isDepthTexture`,
/// `DepthFormat`, `DepthStencilFormat`); every block-compressed format is
/// `vec4`, because three names them by their own compressed formats
/// (`RED_RGTC1_Format`, `R11_EAC_Format`, …) and never `RedFormat` /
/// `RGFormat`, even though BC4 / BC5 / EAC are one- or two-channel in wgpu;
/// and an integer format takes three's `uint` / `int` component type
/// (`UnsignedIntType` / `IntType`).
fn texture_type_for(map: &Texture) -> Type {
    texture_type_for_format(map.format())
}

fn texture_type_for_format(format: wgpu::TextureFormat) -> Type {
    use wgpu::TextureSampleType as S;
    if format.has_depth_aspect() {
        return Type::F32;
    }
    if format.is_compressed() {
        return Type::Vec4;
    }
    let component = match format.sample_type(None, None) {
        Some(S::Uint) => Type::U32,
        Some(S::Sint) => Type::I32,
        _ => Type::F32,
    };
    let length = match format.components() {
        1 => 1,
        2 => 2,
        _ => 4,
    };
    Type::vector_of(component, length)
}

/// `WGSLNodeBuilder.generateTextureSample`'s choice for a colour texture:
/// an unfilterable map ([`Texture::is_unfilterable`]) is bound with no
/// sampler and read with `textureLoad`; everything else is `textureSample`.
/// Every 2D-map entry point goes through this, because the sampler binding
/// the builder declares is decided by the same predicate and a
/// `textureSample` against a sampler that was never declared is a shader
/// compile error, not wrong pixels.
fn sample_mode_for(map: &Texture) -> SampleMode {
    if map.is_unfilterable() {
        SampleMode::Load
    } else {
        SampleMode::Sample
    }
}

/// `triplanarTexture( textureX, textureY, textureZ, scale )` —
/// `TriplanarTextures.js`. Three axis-aligned taps of the map, blended by the
/// normal: `bf = normalize( abs( normalLocal ) )`, renormalised so its
/// components sum to one, then `texture( x, position.yz * scale ) * bf.x + …`.
///
/// The `Fn()` has no layout, so three inlines it; this is a plain Rust
/// function for the same reason. The taps go through [`texture_uv`], not
/// [`texture`]: three calls `texture( value, tx )` with an explicit uv, and
/// `TextureNode.setupUV()` only applies the map's uv matrix to the *default*
/// uv, so no texture-matrix uniform appears.
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three takes texture *nodes*
/// and reads `.value` back off them to rebuild a tap per axis. A `NodeRef` is
/// an opaque `Rc<Node>` here with no way back to the `Texture`, so the port
/// takes the maps themselves. `None` for y or z means "sample x", exactly as
/// three's `null` does.
pub fn triplanar_texture(
    map_x: &Texture,
    map_y: Option<&Texture>,
    map_z: Option<&Texture>,
    scale: NodeRef,
) -> NodeRef {
    triplanar_textures(map_x, map_y, map_z, scale, position_local(), normal_local())
}

/// Port of `BumpMapNode` — `bumpMap( texture( bumpMap ).r, materialBumpScale )`.
///
/// `dHdxy_fwd` takes three taps of the height map (at `uv`, `uv + dFdx( uv )`
/// and `uv + dFdy( uv )`, each through the map's own uv matrix) and
/// `perturbNormalArb` rebuilds the normal from them in the screen-space frame
/// of `positionView`, flipping with `faceDirection` on a back face.
///
/// Built inside the `NORMAL` sub-build layer, the way `NodeMaterial.setup()`
/// wraps `setupNormal()`: that is what makes the normal it reads the geometric
/// one (`NORMAL_normalView`) instead of recursing into this node.
pub fn bump_map(map: &Texture, scale: NodeRef) -> NodeRef {
    bump_map_with(|texture| texture(map).x(), scale)
}

/// `bumpMap( textureNode, scaleNode )` for a height that is any expression of
/// texture taps, not just one map's `.r`: `webgpu_tsl_earth`'s
/// `bumpMap( max( texture( map ).r, cloudsStrength ) )`.
///
/// `dHdxy_fwd` samples its `textureNode` three times under a
/// `context( { getUV: … , forceUVContext: true } )` that moves every texture
/// tap inside it to `uv`, `uv + dFdx( uv )` and `uv + dFdy( uv )`. The port's
/// graph has no such context, so `height` is called once per tap with a
/// stand-in for `texture( map )` that samples at that tap's uv, through the
/// map's uv matrix as three's `setupUV()` does after `getUV`. Anything the
/// closure captures instead, such as a tap at an explicit `uv()`, is shared
/// by all three, which is what three's dump shows for `cloudsStrength`: the
/// same `nodeConst` in all three `max()`es.
pub fn bump_map_with(
    height: impl Fn(&dyn Fn(&Texture) -> NodeRef) -> NodeRef,
    scale: NodeRef,
) -> NodeRef {
    in_sub_build("NORMAL", || bump_map_unlayered(height, scale))
}

/// [`bump_map_with`] outside the `NORMAL` layer — see
/// [`normal_map_scaled_unlayered`].
fn bump_map_unlayered(
    height: impl Fn(&dyn Fn(&Texture) -> NodeRef) -> NodeRef,
    scale: NodeRef,
) -> NodeRef {
    let tap = |coord: NodeRef| {
        height(&|map: &Texture| {
            texture_uv(
                map,
                transformed_uv(coord.clone(), (0, map.id()), map.matrix()),
            )
        })
    };
    let hll = tap(uv());
    let dhdxy = join(
        Type::Vec2,
        vec![
            tap(uv().add(dpdx(uv()))).sub(hll.clone()),
            tap(uv().add(dpdy(uv()))).sub(hll),
        ],
    )
    .mul(scale);

    let surf_norm = normal_view();
    let v_sigma_x = dpdx(position_view()).normalize();
    let v_sigma_y = dpdy(position_view()).normalize();
    let r1 = cross(v_sigma_y, surf_norm.clone());
    let r2 = cross(surf_norm.clone(), v_sigma_x.clone());
    let f_det = v_sigma_x.dot(r1.clone()).mul(face_direction());
    let v_grad = sign(f_det.clone()).mul(dhdxy.clone().x().mul(r1).add(dhdxy.y().mul(r2)));
    abs(f_det).mul(surf_norm).sub(v_grad).normalize()
}

/// `texture( map, uv ).grad( gradX, gradY )` — a 2-D tap with explicit
/// screen-space gradients, `textureSampleGrad` (`webgpu_texturegrad`). The uv
/// is taken as given, with no uv matrix, as for [`texture_uv`].
pub fn texture_grad(map: &Texture, coord: NodeRef, grad_x: NodeRef, grad_y: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Grad(grad_x, grad_y),
        Type::Vec4,
    )
}

/// `texture( map ).sample( uv ).offset( offset ).gather( component )` —
/// `textureGather`: channel `component` of the four texels around `uv`, from
/// mip level 0 (`webgpu_texturegather`). The uv is taken as given, as for
/// [`texture_uv`]; `offset` is a texel offset, `None` for no `.offset()`.
pub fn texture_gather(
    map: &Texture,
    coord: NodeRef,
    component: NodeRef,
    offset: Option<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Gather { component, offset },
        Type::Vec4,
    )
}

/// `texture( depthTexture ).sample( uv ).offset( offset ).gather().compare( z )`
/// — `textureGatherCompare` on a depth texture with a comparison sampler:
/// the four texels' results, as a `vec4`.
///
/// The sampler is [`shadow_map_compare`]'s, `LessEqualCompare`: the one
/// `compareFunction` a page on the ladder sets on its own `DepthTexture`, so
/// the port's `DepthTexture` carries none (`docs/nodes.md` §44).
pub fn depth_texture_gather_compare(
    map: &DepthTexture,
    coord: NodeRef,
    compare: NodeRef,
    offset: Option<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::GatherCompare { compare, offset },
        Type::Vec4,
    )
}

/// `texture( depthTexture ).gather().sample( uv )` — `textureGather` on a
/// depth texture with its ordinary (non-comparison) sampler: the four depths
/// around `uv`, as a `vec4`. `GTAONode` reads the centre depth this way to
/// sidestep the nearest-texel rounding of a half-resolution pass.
///
/// A depth texture has one channel, so WGSL's `textureGather` takes no
/// component; the `vec4<f32>( … )` cast around it is the same
/// `UnsignedIntType` quirk as [`depth_texture_gather_compare`]'s.
pub fn depth_texture_gather(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord,
        SampleMode::Gather {
            component: int(0),
            offset: None,
        },
        Type::Vec4,
    )
}

/// `texture( map, uv, level )` — a 2-D tap at an explicit mip level.
///
/// `PMREMGenerator._getEquirectMaterial` samples the equirect source at level
/// `0` rather than letting the implicit derivative pick one: the six quads of
/// the lod plane are a wildly non-uniform parameterisation of the sphere, so
/// the derivative would pick a different level per face. With
/// `generateMipmaps = false` on the decoded HDR the two agree here, but the
/// WGSL has to say `textureSampleLevel( …, 0.0 )` to match three's.
pub fn texture_level(map: &Texture, coord: NodeRef, level: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Level(level),
        Type::Vec4,
    )
}

/// `texture( map, uv ).bias( value )` — a 2-D tap with a mip bias, the
/// uv taken as given (no uv matrix), as for [`texture_uv`].
pub fn texture_bias(map: &Texture, coord: NodeRef, bias: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::Bias(bias),
        Type::Vec4,
    )
}

/// `texture( map, uv ).depth( layer )` — one layer of a
/// sampled array or a nearest-filtered data array. Nearest layers use
/// wrapped and clamped integer coordinates with no sampler.
/// The uv is taken as given, with no uv matrix, as for [`texture_uv`].
pub fn texture_array(map: &Texture, coord: NodeRef, layer: NodeRef) -> NodeRef {
    assert!(
        map.is_array(),
        "three-rs: texture_array needs a texture with array layers"
    );
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        SampleMode::SampleLayer(layer),
        Type::Vec4,
    )
}

/// `equirectUV( direction )` — `nodes/utils/EquirectUV.js`.
///
/// The longitude/latitude of a direction, in `[ 0, 1 ]²`. Three writes it as a
/// two-line `Fn`; a single-expression `Fn` inlines at its use site, which is
/// why three's own dump carries the whole thing on the `textureSampleLevel`
/// line rather than as a WGSL function.
pub fn equirect_uv(direction: NodeRef) -> NodeRef {
    let u = direction
        .z()
        .atan2(direction.x())
        .mul(float(1.0 / (std::f64::consts::PI * 2.0)))
        .add(float(0.5));
    let v = direction
        .y()
        .clamp(float(-1.0), float(1.0))
        .asin()
        .mul(float(1.0 / std::f64::consts::PI))
        .add(float(0.5));
    vec2_join(vec![u, v])
}

/// `equirectDirection( uv )` — `nodes/utils/EquirectUV.js`, the inverse of
/// [`equirect_uv`]: the unit direction an equirect coordinate in `[ 0, 1 ]²`
/// looks along. Three's default argument is `uv()`; pass [`uv`] for it.
pub fn equirect_direction(uv: impl Into<NodeRef>) -> NodeRef {
    let uv = uv.into();
    let theta = uv.x().sub(0.5).mul(std::f64::consts::PI * 2.0);
    let phi = uv.y().sub(0.5).mul(std::f64::consts::PI);
    let cos_phi = phi.cos();
    let x = cos_phi.mul(theta.cos());
    let y = phi.sin();
    let z = cos_phi.mul(theta.sin());
    vec3_join(vec![x, y, z])
}

/// `matcapUV` — `nodes/utils/MatcapUV.js`: the view-space normal projected
/// onto a frame facing the eye, scaled by `0.495` (not `0.5`, to stay off the
/// rim of an undersized matcap disk) into `[ 0, 1 ]²`, held in a
/// `matcapUV` var.
///
/// Three's is a module-level node built once (`Fn().once()().toVar()`);
/// this builds a fresh one per call, so bind it once per material when it is
/// read in several places.
pub fn matcap_uv() -> NodeRef {
    matcap_uv_with_normal(normal_view())
}

/// Project a material's perturbed view-space normal onto the matcap.
pub fn matcap_uv_with_normal(normal: NodeRef) -> NodeRef {
    let view = position_view_direction();
    let x = vec3_join(vec![view.z(), float(0.0), view.x().negate()]).normalize();
    let y = view.cross(x.clone());
    to_var(
        Some("matcapUV"),
        vec2_join(vec![x.dot(normal.clone()), y.dot(normal)])
            .mul(0.495)
            .add(0.5),
    )
}

/// `maxMipLevel( texture( map ) )` — `MaxMipLevelNode`: an object-group
/// `float` uniform holding `log2( max( width, height ) )` of the map, read
/// each time the uniform buffer is written (three updates it per frame).
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three takes the texture
/// *node* and reads `.value` off it; a `NodeRef` has no way back to its
/// `Texture`, so the port takes the map, as [`triplanar_texture`] does.
pub fn max_mip_level(map: &Texture) -> NodeRef {
    let map = map.clone();
    uniform(
        UniformSource::Live(crate::nodes::node::LiveValue::new(move || {
            let (width, height) = map.size();
            vec![f64::from(width.max(height)).log2()]
        })),
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `spritesheetUV( count, uv, frame )` — `nodes/utils/SpriteSheetUV.js`: the
/// uv of frame `frame` (wrapped to the sheet) in a sheet of `count.x` by
/// `count.y` cells, numbered left to right from the top row. Three's
/// defaults are `uv()` and `float( 0 )`.
pub fn spritesheet_uv(
    count: impl Into<NodeRef>,
    uv: impl Into<NodeRef>,
    frame: impl Into<NodeRef>,
) -> NodeRef {
    let count = count.into();
    let width = count.x();
    let height = count.y();
    let frame_num = mod_float(frame, width.clone().mul(height.clone())).floor();
    let column = mod_float(frame_num.clone(), width.clone());
    let row = height.sub(ceil(frame_num.add(1.0).div(width)));
    let scale = count.reciprocal();
    uv.into().add(vec2_join(vec![column, row])).mul(scale)
}

/// `triplanarTextures( textureX, textureY, textureZ, scale, position, normal )`
/// — `TriplanarTextures.js` with every argument explicit. Three's defaults
/// are `float( 1 )`, `positionLocal` and `normalLocal`, which is
/// [`triplanar_texture`].
///
/// **Divergence, API shape** (`docs/nodes.md` §8): the maps themselves rather
/// than texture nodes, as for [`triplanar_texture`].
pub fn triplanar_textures(
    map_x: &Texture,
    map_y: Option<&Texture>,
    map_z: Option<&Texture>,
    scale: NodeRef,
    position: NodeRef,
    normal: NodeRef,
) -> NodeRef {
    let map_y = map_y.unwrap_or(map_x);
    let map_z = map_z.unwrap_or(map_x);

    let bf = normal.abs().normalize();
    let bf = bf.clone().div(bf.dot(vec3(1.0, 1.0, 1.0)));

    let tx = position.yz().mul(scale.clone());
    let ty = position.zx().mul(scale.clone());
    let tz = position.xy().mul(scale);

    let cx = texture_uv(map_x, tx).mul(bf.x());
    let cy = texture_uv(map_y, ty).mul(bf.y());
    let cz = texture_uv(map_z, tz).mul(bf.z());

    cx.add(cy).add(cz)
}

/// `textureBicubic( texture( map, uv ), strength )` —
/// `TextureBicubic.js`: [`texture_bicubic_level`] at
/// `strength * maxMipLevel( map )`.
///
/// **Divergence, API shape** (`docs/nodes.md` §8): three reads the map and
/// the uv back off the texture node; the port takes them separately.
pub fn texture_bicubic(map: &Texture, uv: NodeRef, strength: impl Into<NodeRef>) -> NodeRef {
    let lod = strength.into().mul(max_mip_level(map));
    texture_bicubic_level(map, uv, lod)
}

/// `textureBicubicLevel( texture( map, uv ), lod )` — N8's mipped bicubic
/// filter (`TextureBicubic.js`): four bilinear taps at the floor level and
/// four at the ceiling level, weighted by the B-spline, then mixed by the
/// fractional part of `lod`.
pub fn texture_bicubic_level(map: &Texture, uv: NodeRef, lod: impl Into<NodeRef>) -> NodeRef {
    let lod = lod.into();
    let size = |level: NodeRef| {
        texture_size(TextureSource::Texture2D(map.clone()), level.to_int()).to_vec2()
    };
    let lod_size = vec4_join(vec![size(lod.clone()), size(lod.add(1.0))]);
    let lod_size_inv = float(1.0).div(lod_size.clone());
    let uv_scaled = uv.swizzle("xyxy").mul(lod_size).add(0.5);
    let iuv = uv_scaled.floor();
    let fuv = uv_scaled.fract();

    let (g0, g1, h0, h1) = bicubic_weights(&fuv);

    let p0 = iuv.clone().add(h0).sub(0.5).mul(lod_size_inv.clone());
    let p3 = iuv.add(h1).sub(0.5).mul(lod_size_inv);

    let f_sample = bicubic(map, &p0.xy(), &p3.xy(), &g0.xy(), &g1.xy(), lod.floor());
    let c_sample = bicubic(
        map,
        &p0.zw(),
        &p3.zw(),
        &g0.zw(),
        &g1.zw(),
        ceil(lod.clone()),
    );

    lod.fract().mix(f_sample, c_sample)
}

/// `bicubicWeights( a )` in `TextureBicubic.js`: the cubic B-spline's four
/// weights folded into two bilinear taps — `g0`/`g1` the tap weights,
/// `h0`/`h1` their offsets.
fn bicubic_weights(a: &NodeRef) -> (NodeRef, NodeRef, NodeRef, NodeRef) {
    let bc = 1.0 / 6.0;
    let w0 = float(bc).mul(a.mul(a.mul(a.negate().add(3.0)).sub(3.0)).add(1.0));
    let w1 = float(bc).mul(a.mul(a.mul(float(3.0).mul(a.clone()).sub(6.0))).add(4.0));
    let w2 = float(bc).mul(
        a.mul(a.mul(float(-3.0).mul(a.clone()).add(3.0)).add(3.0))
            .add(1.0),
    );
    let w3 = float(bc).mul(a.pow(float(3.0)));

    let g0 = w0.add(w1.clone());
    let g1 = w2.add(w3.clone());
    let h0 = float(-1.0).add(w1.div(g0.clone()));
    let h1 = float(1.0).add(w3.div(g1.clone()));
    (g0, g1, h0, h1)
}

/// `bicubic( textureNode, p0, p3, g0, g1, lod )` in `TextureBicubic.js`: the
/// four taps at one level.
fn bicubic(
    map: &Texture,
    p0: &NodeRef,
    p3: &NodeRef,
    g0: &NodeRef,
    g1: &NodeRef,
    lod: NodeRef,
) -> NodeRef {
    let p1 = vec2_join(vec![p3.x(), p0.y()]);
    let p2 = vec2_join(vec![p0.x(), p3.y()]);
    let tap = |p: NodeRef| texture_level(map, p, lod.clone());

    let a = g0
        .y()
        .mul(g0.x().mul(tap(p0.clone())).add(g1.x().mul(tap(p1))));
    let b = g1
        .y()
        .mul(g0.x().mul(tap(p2)).add(g1.x().mul(tap(p3.clone()))));
    a.add(b)
}

/// The node type `getTextureType()` gives a volume: `float` for a one-channel
/// format, `vec2` for two, `vec4` otherwise.
fn texture_3d_type(volume: &crate::textures::Data3DTexture) -> Type {
    match volume.format().components() {
        1 => Type::F32,
        2 => Type::Vec2,
        _ => Type::Vec4,
    }
}

/// `texture3DLoad( volume, coord )` — `Texture3DNode` with `setSampler(
/// false )`: the texel at integer `coord` of mip 0, a `textureLoad`. The
/// node is typed by the volume's format as three's is (a `RedFormat` volume
/// is a `float` node, so its var holds `textureLoad( … ).x`).
///
/// The volume must still be filterable (`LinearFilter`): the binding of a
/// `NearestFilter` volume, sampler-less in three, is not ported (see
/// [`texture_3d`]).
pub fn texture_3d_load(volume: &crate::textures::Data3DTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        coord.to_ivec3(),
        SampleMode::LoadTexel,
        texture_3d_type(volume),
    )
}

/// `texture3DLevel( volume, uv, level )` — a `textureSampleLevel` of the
/// volume at `uv` in `[ 0, 1 ]³` and an explicit mip level, typed by the
/// volume's format as [`texture_3d_load`] is.
pub fn texture_3d_level(
    volume: &crate::textures::Data3DTexture,
    uv: NodeRef,
    level: impl Into<NodeRef>,
) -> NodeRef {
    texture_node(
        TextureSource::Texture3D(volume.clone()),
        uv,
        SampleMode::Level(level.into()),
        texture_3d_type(volume),
    )
}

/// `texture( map ).sample( uv )` — the same tap as [`texture_uv`], but through
/// the map's `mat3x3` uv matrix.
///
/// `TextureNode.sample()` *clones* the texture node and leaves `updateMatrix`
/// on, so every sample of one map carries its **own** `uniform( texture.matrix
/// )` — `BloomNode`'s separable blur samples one texture three times and
/// three's dump has three `mat3x3` members for it (`dump/m05`). [`texture`]
/// shares one matrix per map instead, which is what three does when the same
/// *node* is read twice.
pub fn texture_sample(map: &Texture, coord: NodeRef) -> NodeRef {
    let matrix = uniform(
        UniformSource::Value(
            map.matrix()
                .to_padded_f32_array()
                .iter()
                .map(|&v| v as f64)
                .collect(),
        ),
        Type::Mat3,
        UniformGroup::Object,
        None,
    );
    texture_uv(map, matrix.mul(vec3_join(vec![coord, float(1.0)])).xy())
}

/// `texture( map, uv )` without the default UV.
///
/// A map that is `NearestFilter` on both sides is *unfilterable*
/// (`Texture::is_unfilterable`): three binds it with no sampler and every
/// tap becomes a `textureLoad`, which is why `webgpu_mrt`'s composite shader
/// has four bare `texture_2d<f32>` bindings and no `_sampler` beside any of
/// them.
pub fn texture_uv(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord,
        sample_mode_for(map),
        texture_type_for(map),
    )
}

/// `texture( depthTexture )` — a depth texture is not filterable, so three.js
/// emits a `textureLoad` with no sampler binding at all.
pub fn depth_texture(map: &DepthTexture) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        transformed_uv(uv(), (1, map.id()), Matrix3::identity()),
        SampleMode::Load,
        Type::F32,
    )
}

/// `texture( depthTexture ).sample( uv )` — the [`depth_texture`] load at an
/// explicit coordinate, through a `mat3x3` uv matrix of its own.
///
/// As with [`texture_sample`], `TextureNode.sample()` clones the node and
/// keeps `updateMatrix` on, so the tap carries a fresh `uniform(
/// texture.matrix )` rather than sharing the map's. `ShadowNode`'s
/// `VSMPassVertical` reads the shadow map's depth this way.
pub fn depth_texture_sample(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    let matrix = uniform(
        UniformSource::Value(
            Matrix3::identity()
                .to_padded_f32_array()
                .iter()
                .map(|&v| v as f64)
                .collect(),
        ),
        Type::Mat3,
        UniformGroup::Object,
        None,
    );
    texture_node(
        TextureSource::Depth(map.clone()),
        matrix.mul(vec3_join(vec![coord, float(1.0)])).xy(),
        SampleMode::Load,
        Type::F32,
    )
}

/// `passNode.getTextureNode( 'depth' )` — the same `textureLoad` as
/// [`depth_texture`], but with the raw `uv()` varying and no texture matrix:
/// a `PassTextureNode` calls `setUpdateMatrix( false )`, so the pass's depth
/// attachment carries no `mat3x3` in the object uniform block.
pub fn pass_depth_texture(map: &DepthTexture) -> NodeRef {
    pass_depth_texture_uv(map, uv())
}

/// `passNode.getTextureNode( 'depth' ).sample( coord )` — the pass's depth
/// attachment read at another uv, as `PixelationPassNode`'s neighbour taps
/// read it.
pub fn pass_depth_texture_uv(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord,
        SampleMode::Load,
        Type::F32,
    )
}

/// `cubeTexture( map ).sample( dir )`. Cube UVs get their x negated, which is
/// `WGSLNodeBuilder.generateTextureSample`'s `vec3( - uv.x, uv.yz )`.
pub fn cube_texture(map: &CubeTexture, dir: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::Cube(map.clone()),
        dir,
        SampleMode::Sample,
        Type::Vec4,
    )
}

/// `cubeTexture( shadowMap, dir ).compare( dp )` for a `CubeDepthTexture`.
///
/// `CubeTextureNode.setupUV()` takes the depth-texture branch: no environment
/// rotation, and the WebGPU Y flip — `vec3( uv.x, uv.y.negate(), uv.z )`.
pub fn cube_depth_texture_compare(map: &CubeDepthTexture, dir: NodeRef, dp: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x(), dir.y().negate(), dir.z()]);
    texture_node(
        TextureSource::CubeDepth(map.clone()),
        dir,
        SampleMode::Compare(dp),
        Type::F32,
    )
}

/// `cubeTexture( map ).sample( dir ).level( lod )`.
pub fn cube_texture_level(map: &CubeTexture, dir: NodeRef, level: NodeRef) -> NodeRef {
    let dir = vec3_join(vec![dir.x().negate(), dir.yz()]);
    texture_node(
        TextureSource::Cube(map.clone()),
        dir,
        SampleMode::Level(level),
        Type::Vec4,
    )
}

// ---------------------------------------------------------------------------
// buffers
// ---------------------------------------------------------------------------

/// `instancedArray( count, type )` — `StorageBufferNode` over a
/// `StorageInstancedBufferAttribute` with **no CPU array behind it**
/// (`src/nodes/accessors/StorageBufferNode.js:270-290`): the storage is created
/// on the GPU, zero-filled once, and only ever written by a compute pass.
///
/// Held by the caller, because its identity is the buffer: two
/// `instancedArray( n, ty )` calls are two buffers, exactly as two
/// `StorageBufferNode`s are in three.js, and the renderer keys the GPU buffer
/// on it.
///
/// `per_vertex` is `true` only for [`attribute_array`]: the attribute three
/// puts behind the storage node is a plain `StorageBufferAttribute`, so
/// [`to_attribute`](StorageArray::to_attribute) steps once per vertex.
#[derive(Clone)]
pub struct StorageArray {
    buffer: Rc<BufferNode>,
    per_vertex: bool,
}

/// `instancedArray( count, type )`.
pub fn instanced_array(count: usize, element_ty: Type) -> StorageArray {
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::Storage,
            element_ty,
            count,
        }),
        per_vertex: false,
    }
}

/// `attributeArray( count, type )` (`src/nodes/accessors/Arrays.js:15`) —
/// [`instanced_array`] over a `StorageBufferAttribute` instead of a
/// `StorageInstancedBufferAttribute`. A kernel sees the same storage buffer;
/// the one difference is [`to_attribute`](StorageArray::to_attribute), which
/// reads it once per vertex rather than once per instance. Struct element
/// types (`type.isStructTypeNode`) are not ported, as for `instanced_array`.
pub fn attribute_array(count: usize, element_ty: Type) -> StorageArray {
    StorageArray {
        per_vertex: true,
        ..instanced_array(count, element_ty)
    }
}

/// `storageElement( storageBufferNode, indexNode )` — a
/// `StorageArrayElementNode` (`src/nodes/utils/StorageArrayElementNode.js:143`),
/// which is what `.element( index )` builds in three; see
/// [`StorageArray::element`].
pub fn storage_element(storage: &StorageArray, index: impl Into<NodeRef>) -> NodeRef {
    storage.element(index)
}

impl StorageArray {
    /// `.element( index )` — `NodeBuffer_N.value[ index ]`.
    pub fn element(&self, index: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.buffer.clone(),
            index: index.into(),
        })
    }

    /// The buffer's identity, which is how the renderer finds its GPU buffer.
    pub fn id(&self) -> crate::nodes::node::BufferId {
        self.buffer.id
    }

    /// The element count `instancedArray` was given.
    pub fn count(&self) -> usize {
        self.buffer.count
    }

    /// The element type `instancedArray` was given.
    pub fn element_ty(&self) -> Type {
        self.buffer.element_ty
    }
}

impl StorageArray {
    /// `.toAtomic()` — the same buffer, its elements declared `atomic< T >`
    /// (`StorageBufferNode.setAtomic( true )`), so they are read and written
    /// only through the [atomic functions](atomic_add).
    ///
    /// Three flips a flag on the node it was called on; here the call hands
    /// back the atomic view, which keeps the buffer's identity (and so its GPU
    /// buffer) and replaces the plain one. Use one or the other in a program:
    /// the declaration is per buffer.
    pub fn to_atomic(&self) -> StorageArray {
        assert!(
            matches!(self.buffer.element_ty, Type::U32 | Type::I32),
            "three-rs: an atomic storage array holds u32 or i32 (WGSL atomic<T>)"
        );
        StorageArray {
            buffer: Rc::new(BufferNode {
                id: self.buffer.id,
                source: BufferSource::AtomicStorage,
                element_ty: self.buffer.element_ty,
                count: self.buffer.count,
            }),
            per_vertex: self.per_vertex,
        }
    }
}

/// `WebGPUAttributeUtils.createAttribute()`'s storage stride, in floats: a
/// `vec3` is padded to four ("WGSL does not support packed vec3 data in
/// storage buffers"), everything else is packed.
fn storage_item_size(element_ty: Type) -> usize {
    match element_ty.components() {
        3 => 4,
        n => n,
    }
}

/// `storage( attribute, type, attribute.count )` over an attribute that has a
/// CPU array: `new StorageInstancedBufferAttribute( array, itemSize )`, or
/// `computeSkinning()`'s `new InstancedBufferAttribute( array, itemSize )`.
///
/// `words` are the array's elements as bits (`f32::to_bits` for a float
/// array, the integers themselves for a `Uint32Array`), `itemSize` of them per
/// element and unpadded, as the typed array holds them. They are laid out at
/// the storage stride here, which is what the GPU buffer gets.
pub fn storage_data(words: &[u32], element_ty: Type) -> StorageArray {
    let item_size = element_ty.components();
    let stride = storage_item_size(element_ty);
    let count = words.len() / item_size;
    let mut init = vec![0u32; count * stride];
    for (i, element) in words.chunks_exact(item_size).enumerate() {
        init[i * stride..i * stride + item_size].copy_from_slice(element);
    }
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::StorageData {
                init: Rc::new(init),
                read_only: false,
            },
            element_ty,
            count,
        }),
        per_vertex: false,
    }
}

/// [`storage_data`] over a float array.
pub fn storage_f32(array: &[f32], element_ty: Type) -> StorageArray {
    let words: Vec<u32> = array.iter().map(|v| v.to_bits()).collect();
    storage_data(&words, element_ty)
}

/// `storage( attribute, type, count )` over a
/// [`StorageBufferAttribute`](crate::core::StorageBufferAttribute) — a
/// `StorageBufferNode` whose buffer **is** the attribute's: the node takes the
/// attribute's [`BufferId`](crate::nodes::node::BufferId) and its contents
/// (8- and 16-bit integers widened to 32 bits, at the padded storage stride,
/// as `createAttribute()` uploads them) as the buffer's initial data, so a
/// kernel writing this node and a draw reading the attribute from the
/// geometry meet on one GPU buffer.
///
/// [`to_attribute`](StorageArray::to_attribute) steps per vertex for a
/// `StorageBufferAttribute` and per instance for a
/// `StorageInstancedBufferAttribute`, as three's `attributeArray` /
/// `instancedArray` do.
///
/// # Panics
///
/// If `element_ty` has a different component count from the attribute's
/// `item_size`: the node would index the buffer at a stride the attribute
/// does not lay it out at.
pub fn storage(
    attribute: &crate::core::StorageBufferAttribute,
    element_ty: Type,
    count: usize,
) -> StorageArray {
    assert_eq!(
        element_ty.components(),
        attribute.item_size,
        "three-rs: storage() over a StorageBufferAttribute of itemSize {} wants a type of that many components, got {element_ty:?}",
        attribute.item_size
    );
    StorageArray {
        buffer: Rc::new(BufferNode {
            id: attribute.id(),
            source: BufferSource::StorageData {
                init: Rc::new(attribute.init_words(false)),
                read_only: false,
            },
            element_ty,
            count,
        }),
        per_vertex: !attribute.is_instanced(),
    }
}

impl StorageArray {
    /// `.toReadOnly()` — `var<storage, read>` in a kernel as well. The same
    /// buffer, so the same GPU buffer; only the declaration changes.
    pub fn to_read_only(&self) -> StorageArray {
        let source = match &self.buffer.source {
            BufferSource::StorageData { init, .. } => BufferSource::StorageData {
                init: init.clone(),
                read_only: true,
            },
            _ => panic!("three-rs: to_read_only() is ported for storage over a CPU array"),
        };
        StorageArray {
            buffer: Rc::new(BufferNode {
                id: self.buffer.id,
                source,
                element_ty: self.buffer.element_ty,
                count: self.buffer.count,
            }),
            per_vertex: self.per_vertex,
        }
    }

    /// `.toAttribute()` — `bufferAttribute( storageAttribute, type )`: the
    /// storage buffer read as a vertex attribute. For [`instanced_array`] it
    /// is an `InstancedBufferAttribute` (`StorageInstancedBufferAttribute`),
    /// so it steps once per instance; for [`attribute_array`] it steps once
    /// per vertex. Either way it is the *same* GPU buffer the kernels write —
    /// the vertex buffer shares the storage node's id. The stride is the
    /// padded storage stride: a `vec3` array is read 16 bytes apart.
    pub fn to_attribute(&self) -> NodeRef {
        let buffer = Rc::new(InstanceBuffer {
            id: self.buffer.id,
            source: self.buffer.source.clone(),
            count: self.buffer.count,
            item_size: storage_item_size(self.buffer.element_ty),
            per_vertex: self.per_vertex,
        });
        instanced_attribute(&buffer, 0, self.buffer.element_ty)
    }
}

/// A `ComputeNode` read as a value — `Fn( () => { …; return output } )()
/// .compute( count )` set as, say, a material's `positionNode`.
///
/// Outside the compute stage three's `ComputeNode.generate()` returns its
/// `outputComputeNode` (the `Fn`'s return value) and its `updateBefore`
/// (`NodeUpdateType.FRAME`) runs `renderer.compute( this )`: the kernel is
/// dispatched once per frame before the pass that draws with its result. The
/// statements of `flow` are the kernel; `output` is what the vertex stage
/// reads. `flow.on_init` runs once, before the first dispatch, as usual.
pub fn compute_node(flow: crate::nodes::ComputeFlow, output: NodeRef) -> NodeRef {
    NodeRef::new(Node::Compute {
        flow: Rc::new(flow),
        output,
    })
}

/// The explicit object's `matrixWorld`, read when the buffer is written.
fn object_matrix_world(object: &crate::core::ObjectRef, name: &'static str) -> LiveValue {
    let object = object.downgrade();
    LiveValue::new(move || {
        let object = object
            .upgrade()
            .unwrap_or_else(|| panic!("three-rs: {name}( object ) outlived its object"));
        let world = object.borrow().matrix_world;
        world.elements.to_vec()
    })
}

/// `objectDirection( object3d )` — `Object3DNode( DIRECTION, object3d )`:
/// `object3d.getWorldDirection()`, an object-group `vec3`. As in three, the
/// read refreshes `object3d`'s world matrix (`updateWorldMatrix( true, false
/// )`) first, and a camera's direction is negated (`Camera.getWorldDirection()`),
/// so a camera yields the way it looks. Each call is a uniform of its own, as
/// each `Object3DNode` is in three.
pub fn object_direction(object: &crate::core::ObjectRef) -> NodeRef {
    let object = object.downgrade();
    let direction = LiveValue::new(move || {
        let object = object
            .upgrade()
            .unwrap_or_else(|| panic!("three-rs: objectDirection( object ) outlived its object"));
        let mut direction = object.get_world_direction();
        if object.borrow().is_camera {
            direction.negate();
        }
        vec![direction.x, direction.y, direction.z]
    });
    object_3d_uniform(Object3DScope::Direction, Some(direction))
}

/// `objectPosition( object3d )` — `Object3DNode( POSITION, object3d )`:
/// `object3d`'s world position.
pub fn object_position(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Position,
        Some(object_matrix_world(object, "objectPosition")),
    )
}

/// `objectScale( object3d )` — `Object3DNode( SCALE, object3d )`:
/// `object3d`'s world scale.
pub fn object_scale(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Scale,
        Some(object_matrix_world(object, "objectScale")),
    )
}

/// `objectViewPosition( object3d )` — `Object3DNode( VIEW_POSITION, object3d
/// )`: `object3d`'s world position in the rendering camera's view space.
pub fn object_view_position(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::ViewPosition,
        Some(object_matrix_world(object, "objectViewPosition")),
    )
}

/// `objectRadius( object3d )` — `Object3DNode( RADIUS, object3d )`. As in
/// three, the sphere is the bounding sphere of the *drawn* object's geometry
/// (`frame.object.geometry`), scaled by `object3d`'s `matrixWorld`; a draw
/// with no geometry uploads 0.
pub fn object_radius(object: &crate::core::ObjectRef) -> NodeRef {
    object_3d_uniform(
        Object3DScope::Radius,
        Some(object_matrix_world(object, "objectRadius")),
    )
}

/// `objectWorldMatrix( object3d )` — `Object3DNode( WORLD_MATRIX, object3d )`
/// with an explicit object: an object-group `mat4` that reads
/// `object3d.matrixWorld` whenever the buffer is written, in a draw or in a
/// kernel.
pub fn object_world_matrix(object: &crate::core::ObjectRef) -> NodeRef {
    uniform(
        UniformSource::Live(object_matrix_world(object, "objectWorldMatrix")),
        Type::Mat4,
        UniformGroup::Object,
        None,
    )
}

/// `shapeCircle( coord = uv() )` (`src/nodes/shapes/Shapes.js`): 1 inside the
/// unit circle over the quad, 0 outside — softened over one `fwidth` when the
/// material has `alphaToCoverage` and the target is multisampled.
///
/// Three reads `material.alphaToCoverage` and `renderer.currentSamples` inside
/// the `Fn` body, i.e. at build time; the body here does the same from the
/// [`BuildContext`](crate::nodes::builder) the renderer installs around the
/// build, so one node serves both branches.
pub fn shape_circle() -> NodeRef {
    thread_local! {
        static DEF: Rc<FnDef> = inline_fn(1, Type::F32, |args| {
            let coord = args[0].clone();
            let len2 = length_sq(coord.mul(2.0).sub(1.0));
            let smooth = crate::nodes::builder::current_context(|cx| cx.alpha_to_coverage_samples);
            if smooth {
                let dlen = to_var(None, fwidth(len2.clone()));
                smoothstep(dlen.one_minus(), dlen.add(1.0), len2).one_minus()
            } else {
                len2.greater_than(1.0).select(float(0.0), float(1.0))
            }
        });
    }
    DEF.with(|def| call(def, vec![uv()]))
}

pub use super::node::StructLayout;
/// One member of [`struct_type`]'s object — `'uint'`, or `{ type: 'uint',
/// atomic: true }` with [`atomic`](StructMember::atomic) set.
pub use super::node::StructMember;

/// `struct( { name: type, … }, 'Name' )` — `StructTypeNode`, a named WGSL
/// struct laid out in the members' order.
pub fn struct_type(name: &'static str, members: Vec<StructMember>) -> Rc<StructLayout> {
    Rc::new(StructLayout { name, members })
}

/// `structType( values )` — `StructNode`: a value of `layout`, one value per
/// member in member order. See [`Node::StructNew`].
pub fn struct_new(layout: &Rc<StructLayout>, values: Vec<NodeRef>) -> NodeRef {
    assert_eq!(
        values.len(),
        layout.members.len(),
        "three-rs: a struct value takes one value per member"
    );
    NodeRef::new(Node::StructNew {
        layout: layout.clone(),
        values,
    })
}

/// `structNode.get( name )` — one member of a value of `layout`: a
/// [`struct_new`], or a [`block`] whose result is one.
pub fn struct_get(value: &NodeRef, layout: &Rc<StructLayout>, name: &str) -> NodeRef {
    let member = layout
        .members
        .iter()
        .position(|m| m.name == name)
        .unwrap_or_else(|| panic!("three-rs: struct {} has no member {name}", layout.name));
    NodeRef::new(Node::StructGet {
        value: value.clone(),
        layout: layout.clone(),
        member,
    })
}

impl StructMember {
    /// `name: 'type'`.
    pub fn new(name: &'static str, ty: Type) -> Self {
        Self {
            name,
            ty,
            atomic: false,
        }
    }

    /// `name: { type, atomic: true }`.
    pub fn atomic(name: &'static str, ty: Type) -> Self {
        Self {
            name,
            ty,
            atomic: true,
        }
    }
}

/// `storage( indirectAttribute, structType, count )` over an
/// `IndirectStorageBufferAttribute`: a `StorageBufferNode` whose WGSL type is
/// the struct itself. Held like a [`StorageArray`]; its identity is the
/// attribute's, so the GPU buffer a kernel writes through it is the one
/// `geometry.setIndirect()` draws from.
#[derive(Clone)]
pub struct StorageStruct(Rc<BufferNode>);

/// `storage( attribute, struct( … ), attribute.count )`.
///
/// Three accepts any struct over any storage attribute; the port takes the
/// one case the ladder has — a single struct, one `u32` per member, over an
/// `IndirectStorageBufferAttribute` — and asserts the sizes agree.
pub fn storage_struct(
    attribute: &crate::core::IndirectStorageBufferAttribute,
    layout: Rc<StructLayout>,
) -> StorageStruct {
    assert!(
        layout
            .members
            .iter()
            .all(|m| matches!(m.ty, Type::U32 | Type::I32 | Type::F32)),
        "three-rs: storage_struct() lays out 4-byte scalar members only"
    );
    assert_eq!(
        layout.members.len(),
        attribute.array().len(),
        "three-rs: struct {} does not cover the indirect attribute's words",
        layout.name
    );
    StorageStruct(Rc::new(BufferNode {
        id: attribute.id(),
        source: BufferSource::Struct {
            layout,
            init: attribute.array(),
        },
        element_ty: Type::U32,
        count: attribute.count(),
    }))
}

impl StorageStruct {
    /// `.get( 'member' )` — `MemberNode`: `NodeBuffer_N.member`.
    pub fn get(&self, member: &str) -> NodeRef {
        let BufferSource::Struct { layout, .. } = &self.0.source else {
            unreachable!("three-rs: a StorageStruct is always a struct buffer")
        };
        NodeRef::new(Node::StructMember {
            buffer: self.0.clone(),
            member: layout.member(member),
        })
    }
}

// ---------------------------------------------------------------------------
// atomics, workgroup memory and barriers (`src/nodes/gpgpu/`)
// ---------------------------------------------------------------------------

/// `atomicFunc( method, pointerNode, valueNode )` — an `AtomicFunctionNode`
/// for any WGSL atomic builtin (`src/nodes/gpgpu/AtomicFunctionNode.js:228`):
/// `method` is its name (`"atomicAdd"`, three's
/// `AtomicFunctionNode.ATOMIC_ADD`), `value` its operand, `None` for
/// `atomicLoad`. Three's `.toStack()` is the caller putting the node in the
/// kernel's statements, as for every function below.
pub fn atomic_func(
    method: &'static str,
    pointer: impl Into<NodeRef>,
    value: Option<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::Atomic {
        method,
        pointer: pointer.into(),
        value,
    })
}

macro_rules! atomic_fns {
    ($($(#[$m:meta])* $name:ident => $method:literal;)*) => {
        $(
            $(#[$m])*
            pub fn $name(pointer: impl Into<NodeRef>, value: impl Into<NodeRef>) -> NodeRef {
                atomic_func($method, pointer, Some(value.into()))
            }
        )*
    };
}

atomic_fns! {
    /// `atomicStore( pointer, value )`.
    atomic_store => "atomicStore";
    /// `atomicAdd( pointer, value )` — returns the old value.
    atomic_add => "atomicAdd";
    /// `atomicSub( pointer, value )`.
    atomic_sub => "atomicSub";
    /// `atomicMax( pointer, value )`.
    atomic_max => "atomicMax";
    /// `atomicMin( pointer, value )`.
    atomic_min => "atomicMin";
    /// `atomicAnd( pointer, value )`.
    atomic_and => "atomicAnd";
    /// `atomicOr( pointer, value )`.
    atomic_or => "atomicOr";
    /// `atomicXor( pointer, value )`.
    atomic_xor => "atomicXor";
}

/// `atomicLoad( pointer )`.
pub fn atomic_load(pointer: impl Into<NodeRef>) -> NodeRef {
    atomic_func("atomicLoad", pointer, None)
}

/// `workgroupArray( type, count )` — see [`WorkgroupArrayDef`](super::node::WorkgroupArrayDef).
#[derive(Clone)]
pub struct WorkgroupArray(Rc<super::node::WorkgroupArrayDef>);

/// `workgroupArray( type, count )`.
pub fn workgroup_array(element_ty: Type, count: usize) -> WorkgroupArray {
    WorkgroupArray(Rc::new(super::node::WorkgroupArrayDef {
        element_ty,
        count,
        atomic: false,
    }))
}

impl WorkgroupArray {
    /// `.element( index )` — `WorkgroupArray_N[ index ]`.
    pub fn element(&self, index: impl Into<NodeRef>) -> NodeRef {
        NodeRef::new(Node::Element {
            node: NodeRef::new(Node::Workgroup(self.0.clone())),
            index: index.into(),
            ty: self.0.element_ty,
        })
    }

    /// `.toAtomic()` — `array< atomic<T>, N >`. Like
    /// [`StorageArray::to_atomic`], a new handle rather than a flag: a
    /// different array.
    pub fn to_atomic(&self) -> WorkgroupArray {
        WorkgroupArray(Rc::new(super::node::WorkgroupArrayDef {
            atomic: true,
            ..*self.0
        }))
    }
}

/// `workgroupBarrier()`.
pub fn workgroup_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "workgroup" })
}

/// `storageBarrier()`.
pub fn storage_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "storage" })
}

/// `textureBarrier()` — `barrier( 'texture' ).toStack()`
/// (`src/nodes/gpgpu/BarrierNode.js:112`): `textureBarrier();`, compute only.
pub fn texture_barrier() -> NodeRef {
    NodeRef::new(Node::Barrier { scope: "texture" })
}

/// `uniformArray( values )` — a constant array in a uniform block, one
/// `vec4<f32>` per element (`UniformArrayNode.getPaddedType()`).
///
/// Held by the caller like a [`StorageArray`], because its identity is the
/// buffer: all five `element()` calls of `BloomNode`'s composite have to reach
/// the *same* `NodeBuffer_N` binding.
#[derive(Clone)]
pub struct UniformArray(Rc<BufferNode>);

/// `uniformArray( [ Vector3, … ] )`.
///
/// Three takes the element type from `value[ 0 ]`; the port takes the three
/// components explicitly, since a `Vec<Vector3>` is the only shape the ladder
/// asks for. Each element is padded to a `vec4` and read back as its `.xyz`,
/// exactly as `UniformArrayElementNode.generate()` formats it.
pub fn uniform_array_vec3(values: &[[f64; 3]]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for v in values {
        padded.extend([v[0] as f32, v[1] as f32, v[2] as f32, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
    }))
}

/// `uniformArray( [ Vector2, … ] )` — each element padded to a `vec4` and
/// read back as its `.xy` (`UniformArrayElementNode.generate()`):
/// `DepthOfFieldNode`'s two bokeh kernels.
pub fn uniform_array_vec2(values: &[[f64; 2]]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for v in values {
        padded.extend([v[0] as f32, v[1] as f32, 0.0, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
    }))
}

/// `uniformArray( [ 1.0, 1.5, … ] )` — an array of floats, each padded to a
/// `vec4` and read back as its `.x` (`UniformArrayElementNode.generate()`).
pub fn uniform_array_f32(values: &[f64]) -> UniformArray {
    let mut padded = Vec::with_capacity(values.len() * 4);
    for &v in values {
        padded.extend([v as f32, 0.0, 0.0, 0.0]);
    }
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::UniformArray(Rc::new(padded)),
        element_ty: Type::Vec4,
        count: values.len(),
    }))
}

impl UniformArray {
    /// `.element( i )` retaining all four packed components of a live array.
    pub(crate) fn element_vec4(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
    }

    /// `.element( i )` — `NodeBuffer_N.value[ i ].xyz`.
    pub fn element(&self, index: usize) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index: constant(Type::U32, vec![index as f64]),
        })
        .xyz()
    }

    /// `.element( i )` on a `Vector2` array — `NodeBuffer_N.value[ i ].xy`,
    /// the index a node (a loop's `i`).
    pub fn element_xy(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .xy()
    }

    /// `.element( i )` on a `Vector3` array with a node index (a loop's `i`)
    /// — `NodeBuffer_N.value[ i ].xyz`.
    pub fn element_xyz(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .xyz()
    }

    /// `.element( i )` on a float array — `NodeBuffer_N.value[ i ].x`, the
    /// index a node (a loop's `i`, or a `u32` constant).
    pub fn element_x(&self, index: NodeRef) -> NodeRef {
        NodeRef::new(Node::BufferElement {
            buffer: self.0.clone(),
            index,
        })
        .x()
    }
}

/// `uniformArray( array )` over a changing array, e.g. the coefficients in
/// `LightProbeHelper` or the force sources in the attractor simulation.
/// Each draw or compute dispatch calls `read` for the current values.
/// Return `count` elements padded to four floats each, in XYZ(W) order.
pub fn uniform_array_live(count: usize, read: impl Fn() -> Vec<f64> + 'static) -> UniformArray {
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::Live(crate::nodes::node::LiveValue::new(read)),
        element_ty: Type::Vec4,
        count,
    }))
}

/// `LightProbeNode.lightProbe` — the nine coefficients, times the light's
/// intensity, of the probe at `index` of the renderer's light list.
pub(crate) fn light_probe_sh(index: usize) -> UniformArray {
    UniformArray(Rc::new(BufferNode {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::LightProbe(index),
        element_ty: Type::Vec4,
        count: 9,
    }))
}

/// `getShIrradianceAt( normal, shCoefficients )` — the irradiance an order-2
/// spherical-harmonic environment delivers to a surface facing `normal`,
/// which is assumed unit length.
///
/// Ramamoorthi and Hanrahan's quadratic form, "An Efficient Representation
/// for Irradiance Environment Maps", equation 13: the Lambert cosine lobe is
/// already folded into the constants (`0.886227 = π · 0.282095`,
/// `1.023328 = 2π/3 · 0.488603`, …), so the sum is irradiance, not radiance
/// — the same as [`SphericalHarmonics3::get_irradiance_at`](crate::math::SphericalHarmonics3::get_irradiance_at)
/// on the CPU. The products are built in three's order, `c · k · x · y`, and
/// the `2.0 * …` constants are folded the way JavaScript folds them, so the
/// WGSL is three's character for character.
pub fn get_sh_irradiance_at(normal: NodeRef, sh: &UniformArray) -> NodeRef {
    sh_irradiance(normal, |i| sh.element(i))
}

pub(crate) fn sh_irradiance(normal: NodeRef, coefficient: impl Fn(usize) -> NodeRef) -> NodeRef {
    let (x, y, z) = (normal.x(), normal.y(), normal.z());

    // band 0
    let mut result = coefficient(0).mul(0.886227);

    // band 1
    result = result.add(coefficient(1).mul(2.0 * 0.511664).mul(y.clone()));
    result = result.add(coefficient(2).mul(2.0 * 0.511664).mul(z.clone()));
    result = result.add(coefficient(3).mul(2.0 * 0.511664).mul(x.clone()));

    // band 2
    result = result.add(
        coefficient(4)
            .mul(2.0 * 0.429043)
            .mul(x.clone())
            .mul(y.clone()),
    );
    result = result.add(
        coefficient(5)
            .mul(2.0 * 0.429043)
            .mul(y.clone())
            .mul(z.clone()),
    );
    result = result.add(coefficient(6).mul(z.mul(z.clone()).mul(0.743125).sub(0.247708)));
    result = result.add(coefficient(7).mul(2.0 * 0.429043).mul(x.clone()).mul(z));
    result.add(
        coefficient(8)
            .mul(0.429043)
            .mul(x.mul(x.clone()).sub(y.mul(y.clone()))),
    )
}

fn buffer_element(source: BufferSource, element_ty: Type, count: usize, index: NodeRef) -> NodeRef {
    NodeRef::new(Node::BufferElement {
        buffer: Rc::new(BufferNode {
            id: crate::nodes::node::BufferId::next(),
            source,
            element_ty,
            count,
        }),
        index,
    })
}

/// `instancedBufferAttribute( buffer, type, stride, offset )`.
fn instanced_attribute(buffer: &Rc<InstanceBuffer>, offset: usize, ty: Type) -> NodeRef {
    NodeRef::new(Node::InstancedAttribute {
        buffer: buffer.clone(),
        offset,
        ty,
    })
}

/// `createInstanceMatrixNode( builder, instanceMatrix )`
/// (`src/nodes/accessors/Instance.js:27`).
///
/// Under the uniform buffer limit the matrices are a `buffer( array, 'mat4',
/// count ).element( instanceIndex )`; over it they are an
/// `InstancedInterleavedBuffer( array, 16, 1 )` read as four
/// `instancedBufferAttribute( interleaved, 'vec4', 16, offset )` views joined
/// back into a `mat4`. The second branch is what lets an `InstancedMesh` go
/// past `maxUniformBufferBindingSize / 64` ≈ 1024 instances.
pub(crate) fn instance_matrix(count: usize) -> NodeRef {
    let matrix_count = count.max(1);
    let uniform_buffer_size = matrix_count * 16 * 4;

    if uniform_buffer_size <= crate::nodes::builder::uniform_buffer_limit() {
        return buffer_element(
            BufferSource::InstanceMatrix,
            Type::Mat4,
            count,
            instance_index(),
        );
    }

    let interleaved = Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::InstanceMatrix,
        count: matrix_count,
        item_size: 16,
        per_vertex: false,
    });
    join(
        Type::Mat4,
        (0..4)
            .map(|i| instanced_attribute(&interleaved, i * 4, Type::Vec4))
            .collect(),
    )
}

/// `instanceColor` — `varyingProperty( 'vec3', 'vInstanceColor' )` fed by
/// `instancedBufferAttribute( new InstancedBufferAttribute( colors.array, 3 ),
/// 'vec3', 3, 0 )` (`src/nodes/accessors/Instance.js`).
///
/// Unlike the matrices there is no uniform-buffer branch: three.js always
/// re-wraps the colours as an instanced vertex attribute.
pub fn instance_color(count: usize) -> NodeRef {
    let buffer = Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::InstanceColor,
        count: count.max(1),
        item_size: 3,
        per_vertex: false,
    });
    to_varying(
        Some("vInstanceColor"),
        instanced_attribute(&buffer, 0, Type::Vec3),
    )
}

/// One end of a `range( min, max )`, i.e. the value `RangeNode` reads the
/// `Vector4` and the node type out of.
///
/// `RangeNode.setup()` (`src/nodes/geometry/RangeNode.js:122`) widens both ends
/// to a `Vector4` by three different rules, and they do not agree on `w`:
///
/// * a scalar splats into all four components,
/// * a `Color` becomes `( r, g, b, 1 )`,
/// * any other vector becomes `( x, y, z || 0, w || 0 )`.
///
/// So `range( vec3( -1 ), vec3( 1 ) )` has `w = 0` at *both* ends — the fourth
/// random draw per instance is still consumed, but it lands on a constant 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangeValue {
    /// `range( 0, 1 )` — `min.setScalar( value )`.
    Scalar(f64),
    /// `range( new Color( … ), … )` — `min.set( r, g, b, 1 )`.
    Color(Color),
    /// `range( vec3( -1 ), vec3( 1 ) )` — `min.set( x, y, z, 0 )`.
    Vec3([f64; 3]),
}

impl From<f64> for RangeValue {
    fn from(v: f64) -> Self {
        RangeValue::Scalar(v)
    }
}

impl From<Color> for RangeValue {
    fn from(v: Color) -> Self {
        RangeValue::Color(v)
    }
}

impl From<crate::math::Vector3> for RangeValue {
    fn from(v: crate::math::Vector3) -> Self {
        RangeValue::Vec3([v.x, v.y, v.z])
    }
}

impl RangeValue {
    /// The `Vector4` `RangeNode.setup()` lerps between.
    fn vector4(self) -> [f64; 4] {
        match self {
            RangeValue::Scalar(v) => [v, v, v, v],
            RangeValue::Color(c) => [c.r, c.g, c.b, 1.0],
            RangeValue::Vec3([x, y, z]) => [x, y, z, 0.0],
        }
    }

    /// `RangeNode.getNodeType()` — the value's own type, which is what the
    /// `vec4` the buffer holds is `convert()`ed down to.
    fn ty(self) -> Type {
        match self {
            RangeValue::Scalar(_) => Type::F32,
            RangeValue::Color(_) | RangeValue::Vec3(_) => Type::Vec3,
        }
    }
}

/// `range( min, max )` — `RangeNode` on an `InstancedMesh` resolves to one
/// `vec4` per instance, `lerp( min[c], max[c], Math.random() )` per component.
/// The returned node is the raw `vec4`; `instanced_range` narrows it.
pub fn range(min: [f64; 4], max: [f64; 4], count: usize, index: NodeRef) -> NodeRef {
    buffer_element(BufferSource::Range { min, max }, Type::Vec4, count, index)
}

/// `RangeNode.setup()` on an object with `count > 1`
/// (`src/nodes/geometry/RangeNode.js:122`): the same uniform-or-attribute
/// branch as [`instance_matrix`], on `count * 4 * 4` bytes, then
/// `.convert( nodeType )` — which for a `vec4` source is a swizzle, so a
/// `range( 0, 1 )` reads `…​.x` and a `range( vec3( -1 ), vec3( 1 ) )` reads
/// `….xyz`.
///
/// Each call builds its own buffer node, so two `range( 0, 1 )` calls are two
/// buffers with two different random fills — Three's behaviour, and the thing a
/// value-keyed cache would silently collapse.
pub(crate) fn instanced_range(
    min: impl Into<RangeValue>,
    max: impl Into<RangeValue>,
    count: usize,
) -> NodeRef {
    let (min, max) = (min.into(), max.into());
    let ty = min.ty();
    let uniform_buffer_size = count * 4 * 4;

    let vec4 = if uniform_buffer_size <= crate::nodes::builder::uniform_buffer_limit() {
        // `buffer( array, 'vec4', count ).element( instanceIndex )`. The index
        // goes through a varying because the port reads the buffer in the
        // fragment stage; see `docs/nodes.md` §9.
        range(
            min.vector4(),
            max.vector4(),
            count,
            to_varying(None, instance_index()),
        )
    } else {
        let buffer = Rc::new(InstanceBuffer {
            id: crate::nodes::node::BufferId::next(),
            source: BufferSource::Range {
                min: min.vector4(),
                max: max.vector4(),
            },
            count,
            item_size: 4,
            per_vertex: false,
        });
        instanced_attribute(&buffer, 0, Type::Vec4)
    };

    // `ConvertNode` — `NodeBuilder.format( snippet, 'vec4', nodeType )`.
    match ty {
        Type::F32 => vec4.x(),
        Type::Vec2 => vec4.xy(),
        Type::Vec3 => vec4.xyz(),
        _ => vec4,
    }
}

/// `Loop( count, ( { i } ) => { … } )` — the statement and the index node the
/// body reads, which is a plain `i` already in scope.
pub fn loop_index() -> NodeRef {
    NodeRef::new(Node::Param {
        name: "i",
        ty: Type::I32,
    })
}

/// `Loop( count, ( { i } ) => { … } )` — a `for` loop from 0 to `count`,
/// exclusive, with `index` (see [`loop_index`]) bound to the counter.
pub fn loop_statement(count: usize, index: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    let count = int(count as i64);
    NodeRef::new(Node::Loop {
        start: None,
        index,
        count,
        condition: "<",
        update: None,
        body,
    })
}

/// `If( cond, () => { … } )` with no `Else` — a statement.
pub(crate) fn if_statement(cond: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body: Vec::new(),
    })
}

/// `ivec2( x, y )`.
pub fn ivec2(x: impl Into<NodeRef>, y: impl Into<NodeRef>) -> NodeRef {
    join(Type::IVec2, vec![x.into(), y.into()])
}

/// `textureSize( textureLoad( map ), level )` — `textureDimensions`, a
/// `vec2<u32>`.
pub fn texture_size(source: TextureSource, level: NodeRef) -> NodeRef {
    NodeRef::new(Node::TextureSize {
        texture: Rc::new(source),
        level,
    })
}

/// `textureLoad( dataTexture, ivec2( x, y ) )` — the unclamped, sampler-less
/// texel fetch `Batch.js` reads its three data textures with. `ty` is the
/// node's type: `vec4` for the `rgba32float` matrices and colours, and the
/// scalar `uint` for the `r32uint` indirect table, whose `.x` Three folds into
/// the same cached property.
pub fn texture_load_texel(map: &DataTexture, coord: NodeRef, ty: Type) -> NodeRef {
    texture_node(
        TextureSource::Data(map.clone()),
        coord,
        SampleMode::LoadTexel,
        ty,
    )
}

/// `textureNode.load( coord )` on a colour texture — `textureLoad( t,
/// vec2<i32>( coord ), u32( 0u ) )`, the unfiltered, unclamped texel fetch.
/// `TRAANode` reads the velocity attachment this way.
pub fn texture_load(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord.to(Type::IVec2),
        SampleMode::LoadTexel,
        texture_type_for(map),
    )
}

/// `textureNode.load( coord ).offset( offset )` — [`texture_load`] at
/// `ivec2( coord ) + offset`, as three spells it:
/// `textureLoad( t, vec2<i32>( coord ) + vec2<i32>( -1, 1 ), u32( 0u ) )`.
pub fn texture_load_offset(map: &Texture, coord: NodeRef, offset: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        coord.to(Type::IVec2).add(offset),
        SampleMode::LoadTexel,
        texture_type_for(map),
    )
}

/// `depthTextureNode.load( coord ).r` — the depth at an integer texel,
/// `textureLoad( depth, vec2<i32>( coord ), u32( 0u ) )`, an `f32`.
pub fn depth_texture_load(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        coord.to(Type::IVec2),
        SampleMode::LoadTexel,
        Type::F32,
    )
}

/// `textureLoad( texture( map ), coord )` — a texel fetch through a
/// `texture( map )` node that was made without a uv. Three's `texture()` then
/// sets `updateMatrix`, and `textureLoad()` clones the node with it, so the
/// integer coordinate still goes through `getTransformedUV()`:
/// `textureLoad( t, vec2<i32>( ( map.matrix * vec3<f32>( vec2<f32>( coord ),
/// 1.0 ) ).xy ), u32( 0u ) )`, one `mat3x3` uniform shared per map as
/// [`texture`]'s is. `TemporalReprojectNode` reads its history and previous
/// normal this way.
pub fn texture_load_transformed(map: &Texture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Texture2D(map.clone()),
        transformed_uv(coord.to(Type::Vec2), (0, map.id()), map.matrix()).to(Type::IVec2),
        SampleMode::LoadTexel,
        texture_type_for(map),
    )
}

/// [`texture_load_transformed`] on a depth texture — `textureLoad( texture(
/// depthTexture ), coord ).r`, an `f32` read through the (identity) uv
/// matrix `texture()` gives the node. `TemporalReprojectNode`'s previous
/// depth.
pub fn depth_texture_load_transformed(map: &DepthTexture, coord: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::Depth(map.clone()),
        transformed_uv(coord.to(Type::Vec2), (1, map.id()), Matrix3::identity()).to(Type::IVec2),
        SampleMode::LoadTexel,
        Type::F32,
    )
}

/// `varyingProperty( type, name )` — a named varying written by assignment.
pub fn varying_property(name: &'static str, ty: Type, flat: bool) -> NodeRef {
    NodeRef::new(Node::VaryingProperty { name, ty, flat })
}

/// `textureLoad( dataArrayTexture, ivec2( x, y ) ).depth( layer )` — the
/// sampler-less array read `Morph.js`' `getMorph()` performs.
pub fn texture_load_array(map: &DataArrayTexture, coord: NodeRef, layer: NodeRef) -> NodeRef {
    texture_node(
        TextureSource::DataArray(map.clone()),
        coord,
        SampleMode::LoadLayer(layer),
        Type::Vec4,
    )
}

/// `uniformArray( mesh.morphTargetInfluences, 'float' ).element( i )` — one
/// `vec4` per morph target, the influence in `.x`.
pub(crate) fn morph_influences(count: usize, index: NodeRef) -> NodeRef {
    buffer_element(BufferSource::MorphInfluences, Type::Vec4, count, index)
}

/// `Morph.js`' `base = uniform( 1 )`, in the object group.
pub(crate) fn morph_base() -> NodeRef {
    uniform(
        UniformSource::MorphBase,
        Type::F32,
        UniformGroup::Object,
        None,
    )
}

/// `geometry.setAttribute( name, new InstancedBufferAttribute( array, items ) )`
/// read back as `attribute( name, type )`.
///
/// three.js resolves the name through the geometry; here the data travels with
/// the node, because the node graph is built from the material and the renderer
/// has no attribute-name table. `item_size` is the stride in floats (the items
/// of one instance) and `offset` the component offset inside it, so several
/// views of one interleaved buffer share a single `stepMode: 'instance'` vertex
/// buffer — the same grouping `instance_matrix` uses above.
pub fn instanced_data_attribute(
    data: &Rc<Vec<f32>>,
    item_size: usize,
    offset: usize,
    ty: Type,
) -> NodeRef {
    instanced_buffer_attribute(&instanced_data_buffer(data, item_size), offset, ty)
}

/// `new InstancedInterleavedBuffer( array, stride, 1 )` — the buffer itself,
/// so that several `InterleavedBufferAttribute` views of it can be taken with
/// [`instanced_buffer_attribute`] and land in **one** `stepMode: 'instance'`
/// vertex buffer.
///
/// [`NodeProgram::vertex_buffers`](crate::nodes::NodeProgram::vertex_buffers)
/// groups on the buffer's `Rc` identity, so two `instanced_data_attribute`
/// calls over the same array are two buffers; a fat line's `instanceStart` and
/// `instanceEnd` have to be two views of one.
pub fn instanced_data_buffer(data: &Rc<Vec<f32>>, item_size: usize) -> Rc<InstanceBuffer> {
    let count = data.len().checked_div(item_size).unwrap_or(0);
    Rc::new(InstanceBuffer {
        id: crate::nodes::node::BufferId::next(),
        source: BufferSource::Attribute(data.clone()),
        count,
        item_size,
        per_vertex: false,
    })
}

/// `instancedBufferAttribute( buffer, type, stride, offset )` — one view of a
/// buffer from [`instanced_data_buffer`]. `offset` is in components, not bytes.
pub fn instanced_buffer_attribute(buffer: &Rc<InstanceBuffer>, offset: usize, ty: Type) -> NodeRef {
    assert!(
        offset + ty.components() <= buffer.item_size,
        "three-rs: instanced attribute reads past the instance stride"
    );
    instanced_attribute(buffer, offset, ty)
}

// ---------------------------------------------------------------------------
// Fn()
// ---------------------------------------------------------------------------

/// `Fn( body )` with no layout: the body is inlined at every call site.
pub fn inline_fn(
    params: usize,
    ret: Type,
    body: impl Fn(&[NodeRef]) -> NodeRef + 'static,
) -> Rc<FnDef> {
    Rc::new(FnDef {
        name: None,
        params: vec![("", Type::Void); params],
        ret,
        layout: false,
        body: Box::new(body),
    })
}

/// `wgslFn( source )` / `wgslFn( source, includes )` — see
/// [`crate::nodes::code`]. Re-exported here because every other TSL entry
/// point lives in this module.
pub use crate::nodes::code::wgsl_fn;

/// A `wgslFn` as a *node*, which is the form another one's `includes` list
/// wants it in: three's `includes` is an array of nodes, and a nested
/// `wgslFn` is a `CodeNode` like any other.
pub fn code(def: &Rc<crate::nodes::code::CodeDef>) -> NodeRef {
    NodeRef::new(Node::Code(def.clone()))
}

/// Calling a `wgslFn` — `FunctionCallNode` with three's named-parameter form:
/// `getWGSLTextureSample( { tex, tex_sampler, uv } )`. The names are the ones
/// the WGSL declaration used, and the order they are given in does not matter.
///
/// # Panics
///
/// If a declared parameter has no argument, or an argument names a parameter
/// the declaration does not have. Three leaves the first as `undefined` and
/// generates a shader that will not compile; the port refuses at setup.
pub fn call_wgsl(def: &Rc<crate::nodes::code::CodeDef>, args: Vec<(&str, NodeRef)>) -> NodeRef {
    let ordered = def
        .params
        .iter()
        .map(|(name, _)| {
            args.iter()
                .find(|(given, _)| given == name)
                .map(|(_, node)| node.clone())
                .unwrap_or_else(|| {
                    panic!(
                        "three-rs: wgslFn `{}` has no argument for `{name}`",
                        def.name
                    )
                })
        })
        .collect();
    for (given, _) in &args {
        assert!(
            def.params.iter().any(|(name, _)| name == given),
            "three-rs: wgslFn `{}` has no parameter `{given}`",
            def.name
        );
    }
    NodeRef::new(Node::CodeCall {
        def: def.clone(),
        args: ordered,
    })
}

/// `Fn( body, layout )`: a real WGSL `fn` is emitted and called.
pub fn shader_fn(
    name: Option<&'static str>,
    params: Vec<(&'static str, Type)>,
    ret: Type,
    body: impl Fn(&[NodeRef]) -> NodeRef + 'static,
) -> Rc<FnDef> {
    Rc::new(FnDef {
        name,
        params,
        ret,
        layout: true,
        body: Box::new(body),
    })
}

/// `If( cond, () => { … } )` over a result var that was initialised first.
///
/// `pre` are the statements three.js emits ahead of the result var, `body` the
/// statements inside the block (the last of which assigns the result). The
/// node's value is the result var, so a second reference reuses it rather than
/// re-emitting the block.
pub(crate) fn if_node(
    pre: Vec<NodeRef>,
    result: NodeRef,
    cond: NodeRef,
    body: Vec<NodeRef>,
) -> NodeRef {
    NodeRef::new(Node::IfVar {
        pre,
        result,
        cond,
        body,
    })
}

/// `Fn( … )( args )` — a call to a [`FnDef`] built by [`inline_fn`] or
/// [`shader_fn`], inlined into the current flow or emitted as a real `fn`,
/// depending on the def's layout.
pub fn call(def: &Rc<FnDef>, args: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::Call {
        def: def.clone(),
        args,
    })
}

// ---------------------------------------------------------------------------
// display / math node functions the ladder uses
// ---------------------------------------------------------------------------

/// `luminance( color )`, with the working (linear-sRGB) coefficients.
pub fn luminance(color: NodeRef) -> NodeRef {
    dot(color, vec3(0.2126, 0.7152, 0.0722))
}

/// `saturation( color, adjustment )` — ported verbatim from
/// `ColorAdjustment.js`: `adjustment.mix( luminance( color.rgb ), color.rgb ).max( 0.0 )`.
///
/// Both reads of `color.rgb` are one node: three's swizzle getter caches the
/// `SplitNode` on its node (`this._cache[ property ]`), and a `SplitNode` is
/// no `TempNode`, so the shared swizzle is counted twice but `color` only
/// once and stays inline, even when `color` is already a `vec3` — `webgpu_postprocessing_ssr_denoise`'s grading
/// spells its contrast expression out at both reads.
pub fn saturation(color: NodeRef, adjustment: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            inline_fn(2, Type::Vec3, |args| {
                let (color, adjustment) = (args[0].clone(), args[1].clone());
                let rgb = cached_rgb(color);
                adjustment.mix(luminance(rgb.clone()), rgb).max(float(0.0))
            })
        })
    });
    call(&def, vec![color, adjustment])
}

/// `hue( color, adjustment )` — ported verbatim from `ColorAdjustment.js`.
pub fn hue(color: NodeRef, adjustment: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            inline_fn(2, Type::Vec3, |args| {
                let (color, adjustment) = (args[0].clone(), args[1].clone());
                let k = vec3(0.57735, 0.57735, 0.57735);
                let cos_angle = adjustment.cos();
                color
                    .rgb()
                    .mul(cos_angle.clone())
                    .add(
                        k.cross(color.rgb())
                            .mul(adjustment.sin())
                            .add(k.mul(dot(k.clone(), color.rgb()).mul(cos_angle.one_minus()))),
                    )
                    .max(float(0.0))
            })
        })
    });
    call(&def, vec![color, adjustment])
}

/// `grayscale( color )` — `ColorAdjustment.js`: `luminance( color.rgb )`.
/// A `Fn()` with no layout, so inlined.
pub fn grayscale(color: NodeRef) -> NodeRef {
    luminance(color.rgb())
}

/// `posterize( source, steps )` — `ColorAdjustment.js`:
/// `source.mul( steps ).floor().div( steps )`. A `Fn()` with no layout, so
/// inlined, and of `source`'s type.
pub fn posterize(source: NodeRef, steps: impl Into<NodeRef>) -> NodeRef {
    let steps = steps.into();
    source.mul(steps.clone()).floor().div(steps)
}

/// `blendOverlay( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `mix( base * 2 * blend, 1 - ( 1 - base ) * 2 * ( 1 - blend ),
/// step( 0.5, base ) )`.
pub fn blend_overlay(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("blendOverlay"),
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    mix(
                        base.mul(float(2.0)).mul(blend.clone()),
                        base.one_minus()
                            .mul(float(2.0))
                            .mul(blend.one_minus())
                            .one_minus(),
                        step(float(0.5), base),
                    )
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendBurn( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `1 - min( 1, ( 1 - base ) / blend )`, darkening `base` by
/// `blend`.
pub fn blend_burn(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("blendBurn"),
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    math(
                        "min",
                        vec![float(1.0), base.one_minus().div(blend)],
                        Type::Vec3,
                    )
                    .one_minus()
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendDodge( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `min( base / ( 1 - blend ), 1 )`, lightening `base` by `blend`.
pub fn blend_dodge(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("blendDodge"),
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    base.div(blend.one_minus()).min(float(1.0))
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendScreen( base, blend )` — `BlendModes.js`, a `vec3` `Fn()` with a
/// layout: `1 - ( 1 - base ) * ( 1 - blend )`.
pub fn blend_screen(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("blendScreen"),
                vec![("base", Type::Vec3), ("blend", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    base.one_minus().mul(blend.one_minus()).one_minus()
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `blendColor( base, blend )` — `BlendModes.js`, a `vec4` `Fn()` with a
/// layout: `blend` over `base` as `THREE.NormalBlending` does, both with
/// non-premultiplied alpha.
pub fn blend_color(base: NodeRef, blend: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("blendColor"),
                vec![("base", Type::Vec4), ("blend", Type::Vec4)],
                Type::Vec4,
                |args| {
                    let (base, blend) = (args[0].clone(), args[1].clone());
                    let out_alpha = blend.a().add(base.a().mul(blend.a().one_minus()));
                    vec4_join(vec![
                        blend
                            .rgb()
                            .mul(blend.a())
                            .add(base.rgb().mul(base.a()).mul(blend.a().one_minus()))
                            .div(out_alpha.clone()),
                        out_alpha,
                    ])
                },
            )
        })
    });
    call(&def, vec![base, blend])
}

/// `vibrance( color, adjustment )` — `ColorAdjustment.js`, a `Fn()` with no
/// layout, so inlined: saturation that leaves already-saturated colours
/// alone. Three's `adjustment` defaults to `float( 0 )`; pass it.
pub fn vibrance(color: NodeRef, adjustment: impl Into<NodeRef>) -> NodeRef {
    let average = color.x().add(color.y()).add(color.z()).div(float(3.0));
    let mx = color.x().max(color.y().max(color.z()));
    let amt = mx
        .clone()
        .sub(average)
        .mul(adjustment.into())
        .mul(float(-3.0));
    mix(color.rgb(), mx, amt).max(float(0.0))
}

/// `cdl( color, slope, offset, power, saturation, luminanceCoefficients )` —
/// `ColorAdjustment.js`, the ASC Color Decision List v1.2 grade, a `Fn()`
/// with no layout, so inlined. Three's defaults are `slope = vec3( 1 )`,
/// `offset = vec3( 0 )`, `power = vec3( 1 )`, `saturation = float( 1 )` and
/// the Rec. 709 coefficients `vec3( 0.2126, 0.7152, 0.0722 )`; pass them.
pub fn cdl(
    color: NodeRef,
    slope: NodeRef,
    offset: NodeRef,
    power: NodeRef,
    saturation: impl Into<NodeRef>,
    luminance_coefficients: NodeRef,
) -> NodeRef {
    let luma = color.rgb().dot(luminance_coefficients);
    let v = to_var_intent(color.rgb().mul(slope).add(offset).max(float(0.0)));
    // Three's `pv = v.pow( power )` is one node read in three `If` scopes, and
    // its builder re-emits it in each; a fresh `pow` per channel does the
    // same here, where one shared node would be promoted to a var per scope.
    let channel = |c: &'static str| {
        if_then(
            v.swizzle(c).greater_than(0.0),
            vec![v.swizzle(c).assign(v.clone().pow(power.clone()).swizzle(c))],
        )
    };
    let statements = vec![
        channel("x"),
        channel("y"),
        channel("z"),
        v.assign(
            luma.clone()
                .add(v.clone().sub(luma).mul(saturation.into()))
                .max(float(0.0)),
        ),
    ];
    block(statements, vec4_join(vec![v.rgb(), color.a()]))
}

/// `oscSine( t )` — `Oscillators.js`: `t.add( 0.75 ).mul( PI2 ).sin().mul( 0.5 ).add( 0.5 )`.
pub fn osc_sine(t: NodeRef) -> NodeRef {
    t.add(float(0.75))
        .mul(float(std::f64::consts::TAU))
        .sin()
        .mul(float(0.5))
        .add(float(0.5))
}

/// `sRGBTransferOETF` — `ColorSpaceFunctions.js`, emitted as a real `fn`.
pub fn srgb_transfer_oetf(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("sRGBTransferOETF"),
                vec![("color", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let color = args[0].clone();
                    mix(
                        color
                            .pow(float(0.41666))
                            .mul(float(1.055))
                            .sub(float(0.055)),
                        color.mul(float(12.92)),
                        color.less_than_equal(float(0.0031308)).to(Type::Vec3),
                    )
                },
            )
        })
    });
    call(&def, vec![color])
}

/// `linearToneMapping` — `ToneMappingFunctions.js`. The cheapest of the three:
/// exposure and a clamp, and nothing else.
pub fn linear_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("linearToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    args[0]
                        .clone()
                        .mul(args[1].clone())
                        .clamp(float(0.0), float(1.0))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `cineonToneMapping` — `ToneMappingFunctions.js`, emitted as a real `fn`:
/// Hejl and Burgess-Dawson's filmic operator, gamma 2.2 baked in.
pub fn cineon_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("cineonToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let color = args[0]
                        .clone()
                        .mul(args[1].clone())
                        .sub(float(0.004))
                        .max(float(0.0));
                    let a = color
                        .clone()
                        .mul(color.clone().mul(float(6.2)).add(float(0.5)));
                    let b = color
                        .clone()
                        .mul(color.mul(float(6.2)).add(float(1.7)))
                        .add(float(0.06));
                    a.div(b).pow(float(2.2))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `sRGBTransferEOTF` — `ColorSpaceFunctions.js`, emitted as a real `fn`. The
/// inverse of [`srgb_transfer_oetf`]: sRGB in, working (linear-sRGB) out.
pub fn srgb_transfer_eotf(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("sRGBTransferEOTF"),
                vec![("color", Type::Vec3)],
                Type::Vec3,
                |args| {
                    let color = args[0].clone();
                    mix(
                        color
                            .mul(float(0.9478672986))
                            .add(float(0.0521327014))
                            .pow(float(2.4)),
                        color.mul(float(0.0773993808)),
                        color.less_than_equal(float(0.04045)).to(Type::Vec3),
                    )
                },
            )
        })
    });
    call(&def, vec![color])
}

/// `colorSpaceToWorking( node, SRGBColorSpace )` — `ColorSpaceNode.setup()`'s
/// `SRGBTransfer` branch: `vec4( sRGBTransferEOTF( node.rgb ), node.a )`.
pub fn srgb_to_working(color: NodeRef) -> NodeRef {
    vec4_join(vec![srgb_transfer_eotf(color.rgb()), color.a()])
}

/// `packNormalToRGB( node )` — `Packing.js`: `node * 0.5 + 0.5`, the
/// convention that puts a unit direction in a colour.
pub fn pack_normal_to_rgb(node: NodeRef) -> NodeRef {
    node.mul(float(0.5)).add(float(0.5))
}

/// `reinhardToneMapping` — `ToneMappingFunctions.js`, emitted as a real `fn`.
pub fn reinhard_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("reinhardToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    // `color = color.mul( exposure )`, a var because it is
                    // read twice.
                    let color = args[0].clone().mul(args[1].clone());
                    color
                        .clone()
                        .div(color.add(float(1.0)))
                        .clamp(float(0.0), float(1.0))
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `premultiplyAlpha` — `PremultiplyAlphaFunctions.js`.
pub fn premultiply_alpha(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec4)], Type::Vec4, |args| {
                let color = args[0].clone();
                vec4_join(vec![color.rgb().mul(color.a()), color.a()])
            })
        })
    });
    call(&def, vec![color])
}

/// `unpremultiplyAlpha` — `PremultiplyAlphaFunctions.js`.
pub fn unpremultiply_alpha(color: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(None, vec![("color", Type::Vec4)], Type::Vec4, |args| {
                let color = args[0].clone();
                color.a().equal(float(0.0)).select(
                    vec4(0.0, 0.0, 0.0, 0.0),
                    vec4_join(vec![color.rgb().div(color.a().to(Type::Vec3)), color.a()]),
                )
            })
        })
    });
    call(&def, vec![color])
}

// ---------------------------------------------------------------------------
// statements (`Fn()` bodies, `Loop()`, `If()`, `Discard()`)
// ---------------------------------------------------------------------------

/// A sequence of statements followed by the value they produce — what an
/// inlined `Fn()` whose body uses `toVar()` / `assign()` amounts to.
pub fn block(statements: Vec<NodeRef>, result: NodeRef) -> NodeRef {
    NodeRef::new(Node::Block { statements, result })
}

/// `Loop( count, ( { i } ) => { … } )`. `body` is called with the loop index.
pub fn loop_n(
    name: &'static str,
    count: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::I32,
    });
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: None,
        count,
        index,
        condition: "<",
        update: None,
        body,
    })
}

/// `Loop( { start, end }, ( { i } ) => { … } )` — the two-bounded form.
///
/// Three.js writes the start into the loop header exactly as the node builds,
/// so a `start` of `halfSamples.negate()` becomes
/// `for ( var i : i32 = i32( ( - nodeVar1 ) ); i < i32( nodeVar1 ); i ++ )`
/// and not a rebased `0`. Both bounds are the caller's to cast: the loop index
/// is `i32` whatever the bounds' own type is.
pub fn loop_range(
    name: &'static str,
    start: NodeRef,
    end: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::I32,
    });
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        condition: "<",
        update: None,
        index,
        body,
    })
}

/// `Loop( { start, end, type, condition, name }, ( { i } ) => { … } )` — the
/// full options object.
///
/// `ty` is the index type: `Type::I32` (three's default `'int'`) or
/// `Type::F32` (`type: 'float'`, `hashBlur`'s), which three writes as
/// `for ( var i : f32 = 0.0; i < 45.0; i += 1. )`. `condition` is the
/// comparison, `"<"` by default and `"<="` in `boxBlur`.
pub fn loop_options(
    name: &'static str,
    ty: Type,
    start: NodeRef,
    end: NodeRef,
    condition: &'static str,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param { name, ty });
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        index,
        condition,
        update: None,
        body,
    })
}

/// `Loop( { type: 'float', start, end, update }, () => { … } )` — a float
/// index stepped by `update`: `for ( var i : f32 = start; i < end; i +=
/// update )`. `RaymarchingBox` is the one user.
pub fn loop_float(
    name: &'static str,
    start: NodeRef,
    end: NodeRef,
    update: NodeRef,
    body: impl FnOnce(&NodeRef) -> Vec<NodeRef>,
) -> NodeRef {
    let index = NodeRef::new(Node::Param {
        name,
        ty: Type::F32,
    });
    let body = body(&index);
    NodeRef::new(Node::Loop {
        start: Some(start),
        count: end,
        index,
        condition: "<",
        update: Some(update),
        body,
    })
}

/// `Break()` — out of the innermost `Loop`.
pub fn break_loop() -> NodeRef {
    NodeRef::new(Node::Break)
}

/// `Continue()` — on to the next iteration of the innermost `Loop`.
pub fn continue_loop() -> NodeRef {
    NodeRef::new(Node::Continue)
}

/// `If( cond, () => { … } )`.
pub fn if_then(cond: NodeRef, body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body: Vec::new(),
    })
}

/// `If( cond, () => { … } ).Else( () => { … } )`.
pub fn if_else(cond: NodeRef, body: Vec<NodeRef>, else_body: Vec<NodeRef>) -> NodeRef {
    NodeRef::new(Node::If {
        cond,
        body,
        else_body,
    })
}

/// `If( cond, … ).ElseIf( other, … )`.
///
/// `StackNode.ElseIf()` is `this.Else( () => If( other, … ) )`, so the second
/// condition is a whole nested `If` inside the else block and the generated
/// WGSL is a nested `if`/`else` rather than an `else if`. Reproducing that
/// shape is the point — three's own dumps have the nesting.
pub fn if_else_if(
    cond: NodeRef,
    body: Vec<NodeRef>,
    other: NodeRef,
    other_body: Vec<NodeRef>,
) -> NodeRef {
    if_else(cond, body, vec![if_then(other, other_body)])
}

/// `return value;` inside a `Fn()` body — the statement an early-out `If(
/// cond, () => { return x; } )` compiles to.
pub fn return_statement(value: NodeRef) -> NodeRef {
    NodeRef::new(Node::Return { value })
}

/// `Discard()`.
pub fn discard() -> NodeRef {
    NodeRef::new(Node::Discard)
}

/// `Discard( condition )` — `NodeMaterial.setupDiscard()`'s
/// `If( cond.not(), () => Discard() )`.
pub fn discard_if(cond: NodeRef) -> NodeRef {
    if_then(cond.not(), vec![discard()])
}

/// WGSL's `select( falseValue, trueValue, condition )` builtin, which is what
/// MaterialX's `mx_select` / `mx_negate_if` emit.
pub fn wgsl_select(f: NodeRef, t: NodeRef, cond: NodeRef) -> NodeRef {
    let ty = t.ty();
    math("select", vec![f, t, cond], ty)
}

/// `step( edge, x )`.
pub fn step(edge: impl Into<NodeRef>, x: impl Into<NodeRef>) -> NodeRef {
    let (edge, x) = (edge.into(), x.into());
    // `MathNode.getNodeType()`: the wider of the two operands.
    let ty = if edge.ty().components() > x.ty().components() {
        edge.ty()
    } else {
        x.ty()
    };
    math("step", vec![edge, x], ty)
}

/// `uint( x )`.
pub fn uint(v: u32) -> NodeRef {
    constant(Type::U32, vec![v as f64])
}

// ---------------------------------------------------------------------------
// shadows (`ShadowBaseNode`, `ShadowNode`, `ShadowFilterNode`)
// ---------------------------------------------------------------------------

prop!(
    /// `shadowPositionWorld` — `property( 'vec3', 'shadowPositionWorld' )`,
    /// assigned by `ShadowBaseNode.setupShadowPosition()` once per shadow.
    shadow_position_world,
    "shadowPositionWorld",
    Type::Vec3
);
/// `cameraViewMatrix.transformDirection( dir )` —
/// `MathNode.TRANSFORM_DIRECTION`: `normalize( ( m * vec4( dir, 0 ) ).xyz )`.
/// Spelt out because the port's `mul` pads a `mat4 * vec3` with `1.0`.
pub fn transform_direction(matrix: NodeRef, dir: NodeRef) -> NodeRef {
    matrix
        .mul(vec4_join(vec![dir, float(0.0)]))
        .xyz()
        .normalize()
}

/// `lightTargetDirection( light )` — `Lights.js`.
pub fn light_target_direction(index: usize) -> NodeRef {
    transform_direction(
        camera_view_matrix(),
        light_world_position(index).sub(light_target_position(index)),
    )
}

/// `texture( depthTexture, uv ).compare( z )` — `ShadowFilterNode`'s
/// `depthCompare`, which lowers to `textureSampleCompare`.
pub fn shadow_map_compare(map: &DepthTexture, coord: NodeRef, z: NodeRef) -> NodeRef {
    assert_eq!(map.layers(), 1, "use shadow_map_compare_layer for arrays");
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::Compare(z),
        Type::F32,
    )
}

/// `texture( depthTexture, uv ).depth( layer ).compare( z )` for a shadow array.
pub fn shadow_map_compare_layer(
    map: &DepthTexture,
    coord: NodeRef,
    layer: u32,
    z: NodeRef,
) -> NodeRef {
    assert!(
        map.layers() > 1 && layer < map.layers(),
        "invalid shadow array layer"
    );
    texture_node(
        TextureSource::ShadowMap(map.clone()),
        coord,
        SampleMode::CompareLayer(layer, z),
        Type::F32,
    )
}

/// `interleavedGradientNoise( position )` — `PostProcessingUtils.js`.
pub fn interleaved_gradient_noise(position: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("interleavedGradientNoise"),
                vec![("position", Type::Vec2)],
                Type::F32,
                |args| {
                    float(52.9829189)
                        .mul(dot(args[0].clone(), vec2(0.06711056, 0.00583715)).fract())
                        .fract()
                },
            )
        })
    });
    call(&def, vec![position])
}

/// `vogelDiskSample( sampleIndex, samplesCount, phi )` —
/// `PostProcessingUtils.js`.
pub fn vogel_disk_sample(sample_index: NodeRef, samples_count: NodeRef, phi: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("vogelDiskSample"),
                vec![
                    ("sampleIndex", Type::I32),
                    ("samplesCount", Type::I32),
                    ("phi", Type::F32),
                ],
                Type::Vec2,
                |args| {
                    let (index, count, phi) = (args[0].clone(), args[1].clone(), args[2].clone());
                    // `goldenAngle = 2π * ( 2 - φ )`.
                    let theta = index
                        .clone()
                        .to(Type::F32)
                        .mul(float(2.399963229728653))
                        .add(phi);
                    let r = index
                        .to(Type::F32)
                        .add(float(0.5))
                        .div(count.to(Type::F32))
                        .sqrt();
                    vec2_join(vec![theta.cos(), theta.sin()]).mul(r)
                },
            )
        })
    });
    call(&def, vec![sample_index, samples_count, phi])
}

/// `acesFilmicToneMapping( color, exposure )` —
/// `ToneMappingFunctions.js`, emitted as a real `fn`.
pub fn aces_filmic_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("acesFilmicToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, exposure) = (args[0].clone(), args[1].clone());
                    // sRGB → ACEScg, with three.js' `/ 0.6` pre-exposure.
                    let input = constant(
                        Type::Mat3,
                        vec![
                            0.59719, 0.076, 0.0284, //
                            0.35458, 0.90834, 0.13383, //
                            0.04823, 0.01566, 0.83777,
                        ],
                    );
                    let output = constant(
                        Type::Mat3,
                        vec![
                            1.60475, -0.10208, -0.00327, //
                            -0.53108, 1.10813, -0.07276, //
                            -0.07367, -0.00605, 1.07602,
                        ],
                    );
                    let c = input.mul(color.mul(exposure).div(float(0.6)));
                    // `RRTAndODTFit( v )`.
                    let a = c
                        .clone()
                        .mul(c.clone().add(float(0.0245786)))
                        .sub(float(0.000090537));
                    let b = c
                        .clone()
                        .mul(c.add(float(0.432951)).mul(float(0.983729)))
                        .add(float(0.238081));
                    output.mul(a.div(b)).saturate()
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `agxToneMapping( color, exposure )` — `ToneMappingFunctions.js`' AgX,
/// emitted as a real `fn`. `agxDefaultContrastApprox` has no layout upstream,
/// so it inlines here too, with its three `toVar()`s.
///
/// The matrices are `mat3( vec3, vec3, vec3 )` — columns — and are written
/// out column by column, as the WGSL prints them. The first and last are
/// `LINEAR_SRGB_TO_LINEAR_REC2020` and its inverse from `ColorSpaceFunctions`.
pub fn agx_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("agxToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let (color, exposure) = (args[0].clone(), args[1].clone());
                    let srgb_to_rec2020 = constant(
                        Type::Mat3,
                        vec![
                            0.6274, 0.0691, 0.0164, //
                            0.3293, 0.9195, 0.088, //
                            0.0433, 0.0113, 0.8956,
                        ],
                    );
                    let inset = constant(
                        Type::Mat3,
                        vec![
                            0.856627153315983,
                            0.137318972929847,
                            0.11189821299995,
                            0.0951212405381588,
                            0.761241990602591,
                            0.0767994186031903,
                            0.0482516061458583,
                            0.101439036467562,
                            0.811302368396859,
                        ],
                    );
                    let outset = constant(
                        Type::Mat3,
                        vec![
                            1.1271005818144368,
                            -0.1413297634984383,
                            -0.14132976349843826,
                            -0.11060664309660323,
                            1.157823702216272,
                            -0.11060664309660294,
                            -0.016493938717834573,
                            -0.016493938717834257,
                            1.2519364065950405,
                        ],
                    );
                    let rec2020_to_srgb = constant(
                        Type::Mat3,
                        vec![
                            1.6605, -0.1246, -0.0182, //
                            -0.5876, 1.1329, -0.1006, //
                            -0.0728, -0.0083, 1.1187,
                        ],
                    );
                    let min_ev = || float(-12.47393);
                    let max_ev = float(4.026069);

                    let colortone = to_var(None, color);
                    // `agxDefaultContrastApprox( colortone )`, inlined.
                    let x = to_var(None, colortone.clone());
                    let x2 = to_var(None, x.clone().mul(x.clone()));
                    let x4 = to_var(None, x2.clone().mul(x2.clone()));
                    let contrast = float(15.5)
                        .mul(x4.clone().mul(x2.clone()))
                        .sub(float(40.14).mul(x4.clone().mul(x.clone())))
                        .add(
                            float(31.96)
                                .mul(x4)
                                .sub(float(6.868).mul(x2.clone().mul(x.clone())))
                                .add(
                                    float(0.4298)
                                        .mul(x2)
                                        .add(float(0.1191).mul(x).sub(float(0.00232))),
                                ),
                        );
                    block(
                        vec![
                            colortone.assign(colortone.mul(exposure)),
                            colortone.assign(srgb_to_rec2020.mul(colortone.clone())),
                            colortone.assign(inset.mul(colortone.clone())),
                            colortone.assign(max(colortone.clone(), float(1e-10))),
                            colortone.assign(log2(colortone.clone())),
                            colortone.assign(colortone.sub(min_ev()).div(max_ev.sub(min_ev()))),
                            colortone.assign(colortone.clamp(0.0, 1.0)),
                            colortone.assign(contrast),
                            colortone.assign(outset.mul(colortone.clone())),
                            colortone.assign(
                                max(vec3(0.0, 0.0, 0.0), colortone.clone())
                                    .pow(vec3(2.2, 2.2, 2.2)),
                            ),
                            colortone.assign(rec2020_to_srgb.mul(colortone.clone())),
                            colortone.assign(colortone.clamp(0.0, 1.0)),
                        ],
                        colortone,
                    )
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

/// `neutralToneMapping( color, exposure )` — `ToneMappingFunctions.js`'
/// Khronos PBR Neutral, emitted as a real `fn`.
///
/// `StartCompression` is `0.8 - 0.04`; three.js prints the double as `0.76`,
/// and `0.76f32` is the same float, so the literal is written out.
pub fn neutral_tone_mapping(color: NodeRef, exposure: NodeRef) -> NodeRef {
    thread_local! { static CELL: Lazy<Rc<FnDef>> = const { Lazy::new() }; }
    let def = CELL.with(|c| {
        c.get(|| {
            shader_fn(
                Some("neutralToneMapping"),
                vec![("color", Type::Vec3), ("exposure", Type::F32)],
                Type::Vec3,
                |args| {
                    let start_compression = || float(0.76);
                    let desaturation = float(0.15);
                    // `color = color.mul( exposure )` — reassigned twice
                    // below, so it is a var, not a temp.
                    let color = to_var(None, args[0].clone().mul(args[1].clone()));
                    let x = color.x().min(color.y().min(color.z()));
                    let offset = x
                        .less_than(float(0.08))
                        .select(x.sub(float(6.25).mul(x.mul(x.clone()))), float(0.04));
                    let peak = color.x().max(color.y().max(color.z()));
                    let d = float(1.0).sub(start_compression());
                    let new_peak =
                        float(1.0).sub(d.mul(d.clone()).div(peak.add(d.sub(start_compression()))));
                    let g = float(1.0).sub(
                        float(1.0)
                            .div(desaturation.mul(peak.sub(new_peak.clone())).add(float(1.0))),
                    );
                    block(
                        vec![
                            color.assign(color.sub(offset)),
                            // `If( peak.lessThan( StartCompression ), () => {
                            // return color; } )`.
                            if_statement(
                                peak.less_than(start_compression()),
                                vec![return_statement(color.clone())],
                            ),
                            color.assign(color.mul(new_peak.div(peak))),
                        ],
                        mix(color, new_peak.to(Type::Vec3), g),
                    )
                },
            )
        })
    });
    call(&def, vec![color, exposure])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_type_follows_threes_format_mapping() {
        use wgpu::TextureFormat as F;
        let cases = [
            (F::R8Unorm, Type::F32),
            (F::R16Float, Type::F32),
            (F::R32Float, Type::F32),
            (F::R32Uint, Type::U32),
            (F::R32Sint, Type::I32),
            (F::Rg16Float, Type::Vec2),
            (F::Rg32Uint, Type::UVec2),
            (F::Rgba8Unorm, Type::Vec4),
            (F::Rgba16Uint, Type::UVec4),
            (F::Depth32Float, Type::F32),
            (F::Depth24PlusStencil8, Type::F32),
            // One- and two-channel in wgpu, `vec4` in three.
            (F::Bc4RUnorm, Type::Vec4),
            (F::Bc4RSnorm, Type::Vec4),
            (F::Bc5RgUnorm, Type::Vec4),
            (F::EacR11Unorm, Type::Vec4),
            (F::EacR11Snorm, Type::Vec4),
            (F::EacRg11Unorm, Type::Vec4),
        ];
        for (format, ty) in cases {
            assert_eq!(texture_type_for_format(format), ty, "{format:?}");
        }
    }

    #[test]
    fn a_swizzle_of_a_scalar_splats_it() {
        let s = float(0.5);
        // `.x` / `.y` on a float is the float: three ignores the components.
        assert!(matches!(s.x().node(), Node::Const { .. }));
        assert_eq!(s.y().ty(), Type::F32);
        assert!(matches!(s.y().node(), Node::Const { .. }));
        // `.xyz` is the float widened to a vec3 — a cast, never `s.xyz`.
        let v = s.xyz();
        assert_eq!(v.ty(), Type::Vec3);
        assert!(matches!(v.node(), Node::Cast { ty: Type::Vec3, .. }));
    }
}
