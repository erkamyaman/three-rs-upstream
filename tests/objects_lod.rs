use std::rc::Rc;
use three_rs::core::{ObjectRef, Raycaster};
use three_rs::geometries::box_geometry_default;
use three_rs::math::Vector3;
use three_rs::objects::{Group, Lod, Mesh};
use three_rs::{MeshBasicNodeMaterial, PerspectiveCamera};

#[test]
fn stable_levels_detach_and_copy_their_own_children() {
    let lod = Lod::new();
    assert!(lod.get_object_for_distance(0.).is_none());
    let (first, other, near) = (Group::new(), Group::new(), Group::new());
    first.add(&Group::new());
    lod.add_level(&first, -10., 0.2)
        .add_level(&other, 10., 0.)
        .add_level(&near, 0., 0.)
        .set_auto_update(false);
    assert!(ObjectRef::ptr_eq(&lod.levels()[1].object, &first));
    assert!(ObjectRef::ptr_eq(
        &lod.get_object_for_distance(10.).unwrap(),
        &other
    ));
    let cloned = lod.clone();
    assert!(!cloned.auto_update());
    assert_eq!(cloned.children().len(), 3);
    assert!(!ObjectRef::ptr_eq(&cloned.levels()[1].object, &first));
    assert_eq!(cloned.levels()[1].object.children().len(), 1);
    assert!(!lod.remove_level(-10.));
    assert!(lod.remove_level(10.));
    assert!(first.parent().is_none());
    assert!(ObjectRef::ptr_eq(&lod.levels()[1].object, &other));
    assert_eq!(cloned.levels()[1].hysteresis, 0.2);
    assert_eq!(cloned.levels().len(), 3);
}

#[test]
fn hysteresis_uses_previous_visibility_world_distance_and_zoom() {
    let parent = Group::new();
    parent.borrow_mut().position.z = 3.;
    let lod = Lod::new();
    parent.add(&lod);
    let (near, far) = (Group::new(), Group::new());
    lod.add_level(&near, 0., 0.).add_level(&far, 10., 0.2);
    parent.update_matrix_world(true);
    let mut camera = PerspectiveCamera::new(45., 1., 0.1, 100.);
    camera.zoom = 2.;
    for (z, expected) in [(3., 0), (22., 0), (23., 1), (19., 1), (18.9, 0), (-17., 1)] {
        camera.node.borrow_mut().position.z = z;
        camera.update_matrix_world();
        lod.update(&camera);
        assert_eq!(lod.get_current_level(), expected);
        assert_eq!(near.borrow().visible, expected == 0);
        assert_eq!(far.borrow().visible, expected == 1);
    }
    lod.remove_level(10.);
    near.borrow_mut().visible = false;
    lod.update(&camera);
    assert!(!near.borrow().visible);
}

#[test]
fn nonrecursive_raycast_uses_ray_distance_without_changing_selection() {
    let lod = Lod::new();
    let make = || {
        Mesh::new(
            Rc::new(box_geometry_default()),
            MeshBasicNodeMaterial::new(),
        )
    };
    let (near, far) = (make(), make());
    lod.add_level(&near, 0., 0.).add_level(&far, 10., 0.);
    lod.update_matrix_world(true);
    for (z, selected) in [(9., &near), (10., &far)] {
        let cast = Raycaster::new(
            Vector3::new(0.1, 0., z),
            Vector3::new(0., 0., -1.),
            0.,
            100.,
        );
        let hits = cast.intersect_object(&lod, false);
        assert_eq!(hits.len(), 1);
        assert!(ObjectRef::ptr_eq(&hits[0].object, selected));
        assert_eq!(lod.get_current_level(), 0);
    }
}
