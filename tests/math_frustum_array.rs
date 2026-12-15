use std::rc::Rc;
use three_rs::cameras::{ArrayCamera, PerspectiveCamera};
use three_rs::geometries::box_geometry_default;
use three_rs::math::{Box3, CoordinateSystem, FrustumArray, Sphere, Vector3};
use three_rs::objects::{Mesh, Sprite};

fn view(x: f64, system: CoordinateSystem) -> PerspectiveCamera {
    let mut camera = PerspectiveCamera::new(50., 1., 0.1, 10.);
    camera.node.borrow_mut().position.x = x;
    camera.coordinate_system = system;
    camera.update_projection_matrix();
    camera.update_matrix_world();
    camera
}

#[test]
fn visible_to_either_camera_until_the_array_shrinks() {
    let mut camera = ArrayCamera::new(vec![
        view(-20., CoordinateSystem::WebGl),
        view(20., CoordinateSystem::WebGpu),
    ]);
    let mut views = FrustumArray::new();
    let left = Vector3::new(-20., 0., -3.);
    let right = Vector3::new(20., 0., -3.);
    assert!(!views.contains_point(&left));
    views.set_from_array_camera(&camera);
    assert_eq!(views.len(), 2);
    assert!(views.contains_point(&left) && views.contains_point(&right));
    assert!(!views.contains_point(&Vector3::new(0., 0., -3.)));
    let sphere = Sphere::new(right, 0.1);
    let bounds = Box3::new(Vector3::new(19., -1., -4.), Vector3::new(21., 1., -2.));
    let sprite = Sprite::new(None);
    let mesh = Mesh::new(Rc::new(box_geometry_default()), None);
    for object in [&mesh, &sprite] {
        object.borrow_mut().position.copy(&right);
        object.update_matrix_world(false);
    }
    let snapshot = views.clone();
    camera.cameras.pop();
    views.set_from_array_camera(&camera);
    for (array, expected) in [(&snapshot, true), (&views, false)] {
        assert_eq!(array.intersects_sphere(&sphere), expected);
        assert_eq!(array.intersects_box(&bounds), expected);
        assert_eq!(array.intersects_object(&mesh), expected);
        assert_eq!(array.intersects_sprite(&sprite), expected);
    }
    assert!(views.contains_point(&left));
    camera.cameras.clear();
    views.set_from_array_camera(&camera);
    assert!(views.is_empty());
    assert!(!views.contains_point(&left));
    views.copy(&snapshot);
    assert_eq!(views, snapshot);
}
