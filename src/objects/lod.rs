//! Distance-based level selection from three.js/src/objects/LOD.js.

use crate::cameras::RenderCamera;
use crate::core::{Object3D, ObjectRef};
use crate::math::{Matrix4, Vector3};
use crate::objects::Payload;
use std::cell::{Ref, RefMut};
use std::ops::Deref;

/// One child and its switching distance in world units.
#[derive(Clone)]
pub struct LodLevel {
    /// The scene child for this level.
    pub object: ObjectRef,
    /// Minimum distance at which the child becomes active.
    pub distance: f64,
    /// Fractional reduction in distance while this child is visible.
    pub hysteresis: f64,
}

impl LodLevel {
    fn threshold(&self) -> f64 {
        if self.object.borrow().visible {
            self.distance - self.distance * self.hysteresis
        } else {
            self.distance
        }
    }
}

/// The renderer and raycaster share these levels with the scene graph.
#[derive(Clone)]
pub struct LodState {
    /// Whether rendering selects a level automatically.
    pub auto_update: bool,
    levels: Vec<LodLevel>,
    current: usize,
}

impl Default for LodState {
    fn default() -> Self {
        Self {
            auto_update: true,
            levels: Vec::new(),
            current: 0,
        }
    }
}

impl LodState {
    /// Levels in nondecreasing order of switching distance.
    pub fn levels(&self) -> &[LodLevel] {
        &self.levels
    }

    /// Index selected on the previous update.
    pub fn get_current_level(&self) -> usize {
        self.current
    }

    /// Look up a level without changing visibility. An empty LOD returns None.
    pub fn get_object_for_distance(&self, distance: f64) -> Option<ObjectRef> {
        let mut selected = self.levels.first()?;
        for level in &self.levels[1..] {
            if distance < level.threshold() {
                break;
            }
            selected = level;
        }
        Some(selected.object.clone())
    }

    pub(crate) fn update(&mut self, world: &Matrix4, camera: &Vector3, zoom: f64) {
        if self.levels.len() < 2 {
            return;
        }
        let mut position = Vector3::ZERO;
        position.set_from_matrix_position(world);
        let distance = camera.distance_to(&position) / zoom;

        // Visibility is part of the threshold. Read each entering level
        // before writing it, including on the first update.
        self.levels[0].object.borrow_mut().visible = true;
        self.current = 0;
        for (i, level) in self.levels.iter().enumerate().skip(1) {
            if distance >= level.threshold() {
                self.levels[i - 1].object.borrow_mut().visible = false;
                level.object.borrow_mut().visible = true;
                self.current = i;
            } else {
                break;
            }
        }
        for level in &self.levels[self.current + 1..] {
            level.object.borrow_mut().visible = false;
        }
    }
}

/// A scene node which draws one of its children according to camera distance.
/// Use `scene.add(&lod)` to enable automatic selection at render time.
pub struct Lod {
    node: ObjectRef,
}

impl Deref for Lod {
    type Target = ObjectRef;
    fn deref(&self) -> &ObjectRef {
        &self.node
    }
}

impl Default for Lod {
    fn default() -> Self {
        Self::new()
    }
}

impl Lod {
    /// Create an empty node with automatic updates enabled.
    pub fn new() -> Self {
        Self {
            node: Object3D {
                object_type: "LOD",
                payload: Payload::Lod(LodState::default()),
                ..Default::default()
            }
            .into_node(),
        }
    }

    fn state(&self) -> Ref<'_, LodState> {
        Ref::map(self.node.borrow(), |o| {
            o.payload.lod().expect("LOD payload")
        })
    }

    fn state_mut(&self) -> RefMut<'_, LodState> {
        RefMut::map(self.node.borrow_mut(), |o| {
            o.payload.lod_mut().expect("LOD payload")
        })
    }

    /// Levels in nondecreasing order of switching distance.
    pub fn levels(&self) -> Ref<'_, [LodLevel]> {
        Ref::map(self.state(), LodState::levels)
    }

    /// Whether the renderer selects levels for this node.
    pub fn auto_update(&self) -> bool {
        self.state().auto_update
    }

    /// Choose between automatic and manual updates.
    pub fn set_auto_update(&self, enabled: bool) -> &Self {
        self.state_mut().auto_update = enabled;
        self
    }

    /// Insert after existing levels with the same absolute distance and attach the child.
    pub fn add_level(&self, object: &ObjectRef, distance: f64, hysteresis: f64) -> &Self {
        if ObjectRef::ptr_eq(&self.node, object) {
            return self;
        }
        let distance = distance.abs();
        {
            let mut state = self.state_mut();
            let levels = &mut state.levels;
            let index = levels
                .iter()
                .position(|l| distance < l.distance)
                .unwrap_or(levels.len());
            levels.insert(
                index,
                LodLevel {
                    object: object.clone(),
                    distance,
                    hysteresis,
                },
            );
        }
        // Scene events can inspect the updated levels.
        self.node.add(object);
        self
    }

    /// Detach the first level at exactly this distance, returning whether one existed.
    pub fn remove_level(&self, distance: f64) -> bool {
        let removed = {
            let mut state = self.state_mut();
            let Some(index) = state.levels.iter().position(|l| l.distance == distance) else {
                return false;
            };
            state.levels.remove(index)
        };
        self.node.remove(&removed.object);
        true
    }

    /// Index selected on the previous update.
    pub fn get_current_level(&self) -> usize {
        self.state().get_current_level()
    }

    /// Look up a level without changing visibility. An empty LOD returns None.
    pub fn get_object_for_distance(&self, distance: f64) -> Option<ObjectRef> {
        self.state().get_object_for_distance(distance)
    }

    /// Explicit updates also work when automatic selection is disabled.
    /// As in Three, both world matrices must already be up to date.
    pub fn update(&self, camera: &dyn RenderCamera) {
        let world = self.node.borrow().matrix_world;
        let mut eye = Vector3::ZERO;
        eye.set_from_matrix_position(&camera.matrix_world());
        self.state_mut().update(&world, &eye, camera.zoom());
    }
}

/// Three copies only an LOD's registered levels, recursively cloning each
/// child while retaining shared geometry and material handles.
fn clone_tree(source: &ObjectRef) -> ObjectRef {
    let node = source.borrow().clone().into_node();
    if let Some(state) = source.borrow().payload.lod() {
        let copy = Lod { node };
        copy.set_auto_update(state.auto_update);
        for level in state.levels() {
            copy.add_level(&clone_tree(&level.object), level.distance, level.hysteresis);
        }
        copy.node
    } else {
        for child in source.children() {
            node.add(&clone_tree(&child));
        }
        node
    }
}

impl Clone for Lod {
    fn clone(&self) -> Self {
        Self {
            node: clone_tree(&self.node),
        }
    }
}
