//! Ports of `three.js/src/objects` (plus `Scene` and the renderer's `QuadMesh`).

mod batched_mesh;
mod bone;
mod clipping_group;
mod fog;
mod group;
mod instanced_mesh;
mod line;
mod lod;
mod mesh;
mod payload;
mod points;
mod quad_mesh;
mod scene;
mod skeleton;
mod skinned_mesh;
mod sprite;

pub use batched_mesh::{
    BatchCamera, BatchedMesh, CustomSort, GeometryInfo, MultiDrawItem, SortContext, SubDraw,
};
pub use bone::{is_bone, Bone};
pub use clipping_group::ClippingGroup;
pub use fog::{Fog, FogExp2, SceneFog};
pub use group::Group;
pub(crate) use instanced_mesh::InstanceData;
pub use instanced_mesh::{InstancedBufferAttribute, InstancedMesh};
pub use line::{Line, LineSegments};
pub use lod::{Lod, LodLevel, LodState};
pub use mesh::Mesh;
pub use payload::Payload;
pub use points::Points;
pub use quad_mesh::QuadMesh;
pub use scene::{Background, Scene};
pub use skeleton::Skeleton;
pub use skinned_mesh::{BindMode, SkinnedMesh};
pub use sprite::Sprite;
