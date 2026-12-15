//! SkeletonUtils.retargetClip for a source skeleton and a skinned mesh.
//! Preserve the target bind positions and the mesh transform, transfer
//! mapped rotations in world space, and animate only the hips' position.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::animation::{AnimationClip, AnimationMixer, KeyframeTrack, SceneResolver};
use crate::core::ObjectRef;
use crate::helpers::SkeletonHelper;
use crate::math::{Matrix4, Quaternion, Vector3};
use crate::objects::Skeleton;

/// Bone mapping and bind-space adjustments for [retarget_clip].
pub struct RetargetOptions {
    /// Source bone that carries the character's translation.
    pub hip: String,
    /// Position scale converting source units into target units.
    pub scale: f64,
    /// Per-axis multiplier on the motion of the hip.
    pub hip_influence: Vector3,
    /// Target bone name to source bone name. Only these bones inherit source
    /// rotations. A same-named but unmapped bone retains its bind rotation.
    pub names: HashMap<String, String>,
    /// Rotation appended to the mapped source orientation, by target name.
    pub local_offsets: HashMap<String, Matrix4>,
}
impl Default for RetargetOptions {
    fn default() -> Self {
        Self {
            hip: "hip".into(),
            scale: 1.,
            hip_influence: Vector3::new(1., 1., 1.),
            names: HashMap::new(),
            local_offsets: HashMap::new(),
        }
    }
}

struct BoneTrack {
    target: ObjectRef,
    mapped: Option<ObjectRef>,
    offset: Option<Matrix4>,
    rest: Vector3,
    positions: Option<Vec<f64>>,
    rotations: Option<Vec<f64>>,
}

/// Retarget a source clip at its native sampling rate. The resulting clip
/// binds to the target mesh via .bones[name] tracks. Call this before
/// starting playback. It leaves the target skeleton at the last sampled pose.
///
/// Returns None if there is no finite animation to sample, no skeleton on
/// the target, or no matching bones.
pub fn retarget_clip(
    target: &ObjectRef,
    source: &Rc<RefCell<Skeleton>>,
    clip: &AnimationClip,
    options: &RetargetOptions,
) -> Option<AnimationClip> {
    let frames = clip.tracks.iter().map(|t| t.times.len()).max()?;
    if frames == 0 || !clip.duration.is_finite() || clip.duration < 0. {
        return None;
    }
    let skeleton = target.borrow().payload.skinned_mesh()?.skeleton.clone()?;
    let helper = SkeletonHelper::new(source.borrow().bones.first()?);
    let mut mixer = AnimationMixer::new(Box::new(
        SceneResolver::new(helper.node.clone()).with_skeleton(source.clone()),
    ));
    let mut bones = Vec::new();
    for target in &skeleton.borrow().bones {
        let name = &target.borrow().name;
        let mapped = options.names.get(name);
        let source_name = mapped.unwrap_or(name);
        let matched = source.borrow().get_bone_by_name(source_name);
        let positions = (matched.is_some() && *source_name == options.hip)
            .then(|| Vec::with_capacity(frames * 3));
        let rotations = matched.is_some().then(|| Vec::with_capacity(frames * 4));
        bones.push(BoneTrack {
            target: target.clone(),
            mapped: mapped.and(matched),
            offset: options.local_offsets.get(name).copied(),
            rest: Vector3::ZERO,
            positions,
            rotations,
        });
    }
    if !bones.iter().any(|b| b.rotations.is_some()) {
        return None;
    }
    let action = mixer.clip_action(clip, None, None);
    mixer.play(action);
    mixer.update(0.);
    let delta = clip.duration / (frames - 1).max(1) as f64;
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        times.push(frame as f64 * delta);
        skeleton.borrow_mut().pose();
        for b in &mut bones {
            b.rest = b.target.borrow().position;
        }
        target.update_matrix_world(false);
        target.borrow_mut().matrix_world.set_identity();
        for child in target.children() {
            child.update_matrix_world(true);
        }
        for b in &bones {
            retarget_bone(b, options);
        }
        for b in &mut bones {
            let mut bone = b.target.borrow_mut();
            if let Some(positions) = &mut b.positions {
                positions.extend(bone.position.to_array());
            } else {
                bone.position = b.rest;
            }
            if let Some(rotations) = &mut b.rotations {
                rotations.extend(bone.quaternion.to_array());
            }
        }
        target.update_matrix_world(true);
        // Sample just before the loop wraps, preserving the last key.
        mixer.update(if frame + 2 == frames {
            delta - 1e-7
        } else {
            delta
        });
    }
    mixer.uncache_action(clip, None);
    let mut tracks = Vec::new();
    for b in bones {
        let name = format!(".bones[{}]", b.target.borrow().name);
        if let Some(positions) = b.positions {
            tracks.push(
                KeyframeTrack::vector(&format!("{name}.position"), times.clone(), positions, None)
                    .ok()?,
            );
        }
        if let Some(rotations) = b.rotations {
            tracks.push(
                KeyframeTrack::quaternion(
                    &format!("{name}.quaternion"),
                    times.clone(),
                    rotations,
                    None,
                )
                .ok()?,
            );
        }
    }
    Some(AnimationClip::from_tracks(&clip.name, tracks))
}

fn retarget_bone(bone: &BoneTrack, options: &RetargetOptions) {
    let mut global = bone.target.borrow().matrix_world;
    if let Some(source) = &bone.mapped {
        source.update_matrix_world(false);
        // preserveBoneMatrix temporarily makes the target world transform
        // identity. Remove source scale before extracting the rotation.
        let mut relative = source.borrow().matrix_world;
        let mut scale = Vector3::ZERO;
        scale.set_from_matrix_scale(&relative);
        relative.scale(&Vector3::new(1. / scale.x, 1. / scale.y, 1. / scale.z));
        let mut rotation = Quaternion::default();
        rotation.set_from_rotation_matrix(&relative);
        global.make_rotation_from_quaternion(&rotation);
        if let Some(offset) = &bone.offset {
            global.multiply(offset);
        }
        global.copy_position(&relative);
        if bone.positions.is_some() {
            for (v, influence) in global.elements[12..15]
                .iter_mut()
                .zip(options.hip_influence.to_array())
            {
                *v *= options.scale * influence;
            }
        }
    }
    let local = match bone.target.parent() {
        Some(parent) => {
            let mut inverse = parent.borrow().matrix_world;
            inverse.invert().multiply(&global);
            inverse
        }
        None => global,
    };
    {
        let mut node = bone.target.borrow_mut();
        node.matrix = local;
        let node = &mut *node;
        local.decompose(&mut node.position, &mut node.quaternion, &mut node.scale);
        node.sync_rotation_from_quaternion();
    }
    bone.target.update_matrix_world(false);
}
