//! Animation transfers must match on nonzero frames, including joints
//! that require different local offsets in the two rigs.
#[path = "../examples/webgpu_animation_retargeting.rs"]
#[allow(dead_code)]
mod page;

use std::{cell::RefCell, rc::Rc};
use three_rs::animation::{property_binding::parse_track_name, SceneResolver, TargetResolver};
use three_rs::objects::{Bone, Skeleton};
use three_rs::{Group, Vector3};

fn close(actual: &[f64], expected: &[f64], epsilon: f64) {
    assert_eq!(actual.len(), expected.len());
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < epsilon),
        "{actual:?} vs {expected:?}"
    );
}

#[test]
fn transfer_the_motion_and_play_it_on_the_target_skeleton() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    // Three's SkeletonUtils.retargetClip on Michelle.glb and Soldier.glb
    // using the page's exact target-to-source names and rotations.
    assert_eq!(app.clip.name, "SambaDance");
    assert_eq!(app.clip.tracks.len(), 50);
    assert!(app.clip.tracks.iter().all(|t| t.times.len() == 547));
    let track = |path: &str| app.clip.tracks.iter().find(|t| t.name == path).unwrap();
    let hips = track(".bones[mixamorigHips].position");
    close(
        &hips.values[..3],
        &[-11.792862, 11.999996, 9886.073242],
        1e-3,
    );
    let frame = 137;
    let time = hips.times[frame];
    let expected = [3545.422607, 234.707153, 9086.604492];
    close(&hips.values[frame * 3..][..3], &expected, 1e-3);
    close(
        &hips.values[546 * 3..],
        &[-11.792183, 12.000138, 9886.071289],
        1e-3,
    );
    let foot = track(".bones[mixamorigLeftFoot].quaternion");
    let rotation = [-0.7984882, 0.018061625, 0.3318033, 0.50199324];
    close(&foot.values[frame * 4..][..4], &rotation, 1e-6);
    page::animate(&mut app);
    three_rs::testing::pin_time(Some(1000. * time));
    app.helpers.borrow_mut().visible = true;
    page::animate(&mut app);
    let bone = |name: &str| {
        app.target_helper
            .bones
            .iter()
            .find(|b| b.borrow().name == name)
            .unwrap()
            .borrow()
    };
    close(&bone("mixamorigHips").position.to_array(), &expected, 1e-3);
    close(
        &bone("mixamorigLeftFoot").quaternion.to_array(),
        &rotation,
        1e-6,
    );
    three_rs::testing::pin_time(None);
}

#[test]
fn pose_only_removes_bone_parents_and_bone_names_win_over_indices() {
    let container = Group::new();
    let root = Bone::named("Root");
    let child = Bone::named("0");
    container.borrow_mut().position.x = 7.;
    root.borrow_mut().position.x = 2.;
    child.borrow_mut().position.x = 1.;
    container.add(&root);
    root.add(&child);
    container.update_matrix_world(true);
    let mut skeleton = Skeleton::new(vec![root.clone(), child.clone()], None);
    skeleton.pose();
    assert_eq!(root.borrow().position.x, 9.);
    assert_eq!(child.borrow().position.x, 1.);
    let mut resolver = SceneResolver::new(container).with_skeleton(Rc::new(RefCell::new(skeleton)));
    for (i, index) in ["0", "1"].iter().enumerate() {
        let path = parse_track_name(&format!(".bones[{index}].position")).unwrap();
        let value = Vector3::new(5., i as f64, 0.);
        resolver
            .resolve(&path)
            .unwrap()
            .set_value(&value.to_array(), 0);
        assert_eq!(child.borrow().position, value);
        assert_eq!(root.borrow().position.x, 9.);
    }
    for index in ["00", "-1", "2", "Missing"] {
        let path = parse_track_name(&format!(".bones[{index}].position")).unwrap();
        assert!(resolver.resolve(&path).is_none());
    }
}
