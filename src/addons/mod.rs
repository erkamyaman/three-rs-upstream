//! Port of `three.js/examples/jsm/` — the addons, the tier above the core
//! library that three.js ships from a separate directory and that applications
//! import as `three/addons/…`.
//!
//! The crate keeps them in a module rather than a workspace crate (which is
//! what `scouts/webgpu_lines_fat/PLAN.md` §9 proposed) for one reason: the e2e
//! harness pulls each example into `tests/e2e/main.rs` with `#[path =
//! "../../examples/…"]`, so an example that lived in another crate would need
//! its own test binary and the ladder would stop being one command. Where an
//! addon needs no core change — `controls` — it is a workspace crate, and that
//! stays the preferred shape. See `README.md`, "Addons".
//!
//! [`controls::OrbitControls`] is the exception, and for the harness reason
//! above: most of the graded examples create one in their `init()`, and an
//! example included by path cannot reach a crate that depends on this one. The
//! `three-rs-controls` workspace crate is a different addon — a map camera
//! over a ground, not a port of anything in three.js — and stays where it is.

pub mod bitonic_sort;
pub mod camera_utils;
pub mod clustered_lighting;
pub mod controls;
pub mod csm;
pub mod curve_modifier_gpu;
pub mod dynamic_lighting;
pub mod geometry_utils;
pub mod grounded_skybox;
pub mod helpers;
pub mod improved_noise;
pub mod light_probe_grid;
pub mod lights;
pub mod lines;
pub mod loft_geometry;
pub mod objects;
pub mod progressive_light_map;
pub mod raymarching;
pub mod simplex_noise;
pub mod skeleton_utils;
pub mod sun_shadow;
pub mod text_geometry;
pub mod textures;
pub mod tile_shadow;
pub mod vxgi;
