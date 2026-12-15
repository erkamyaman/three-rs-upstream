//! Three's Renderer._renderTransparents() draws the complete glass back list
//! before the first front face takes its viewport copy. Drawing back and
//! front adjacent to one another made only the first glass object see its
//! own tinted back, even with non-overlapping silhouettes.
use std::cell::RefCell;
use std::rc::Rc;
use three_rs::geometries::sphere_geometry;
use three_rs::materials::Side;
use three_rs::{
    Color, Mesh, MeshPhysicalNodeMaterial, PerspectiveCamera, Renderer, RendererParameters, Scene,
};

#[test]
fn changing_the_transparent_order_keeps_both_glass_backs_in_the_viewport_copy() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(192., 96.);
    let mut camera = PerspectiveCamera::new(45., 2., 0.1, 100.);
    camera.node.borrow_mut().position.z = 5.;
    let mut scene = Scene::new();
    scene.set_background(Color::new(1., 1., 1.));
    scene.add(&three_rs::AmbientLight::new(Color::from_hex(0xffffff), 1.0));
    let log = Rc::new(RefCell::new(Vec::new()));
    let sphere = Rc::new(sphere_geometry(0.8, 32, 24));
    let [left, right] = [-1.35, 1.35].map(|x| {
        let mut material = MeshPhysicalNodeMaterial::physical(Color::new(1., 1., 1.), 0., 0.);
        material.side = Side::Double;
        material.transparent = true;
        material.transmission = 1.;
        material.thickness = 0.5;
        material.attenuation_distance = 0.5;
        material.attenuation_color = Color::new(0.9, 0.4, 0.1);
        let mesh = Mesh::new(sphere.clone(), material);
        mesh.borrow_mut().position.x = x;
        let calls = log.clone();
        mesh.borrow_mut()
            .set_on_before_render(move |_, _, _, _, _| calls.borrow_mut().push(x < 0.));
        scene.add(&mesh);
        mesh
    });
    right.borrow_mut().render_order = 1.;
    renderer.render(&scene, &mut camera);
    let first = renderer.read_canvas_pixels().unwrap().2;
    left.borrow_mut().render_order = 2.;
    renderer.render(&scene, &mut camera);
    let second = renderer.read_canvas_pixels().unwrap().2;
    // A clear image or a missing sphere cannot pass by equality alone.
    for x in [65, 127] {
        let i = (48 * 192 + x) * 4;
        assert!(
            first[i].abs_diff(first[i + 2]) > 50,
            "untinted glass at {x}: {:?}",
            &first[i..i + 4]
        );
    }
    let changed = first
        .iter()
        .zip(&second)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    assert_eq!(changed, 0, "changing order changed transmission");
    assert_eq!(
        log.take(),
        [true, false, true, false, false, true, false, true]
    );
    // The transmission flag alone requests the second pass. forceSinglePass
    // opts out, as it does for ordinary alpha-blended double-sided materials.
    {
        let mut object = right.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        material.transparent = false;
    }
    {
        let mut object = left.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        material.force_single_pass = true;
    }
    renderer.render(&scene, &mut camera);
    assert_eq!(log.take(), [false, false, true]);
    for node in [&left, &right] {
        let mut object = node.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        assert_eq!(material.side, Side::Double);
        material.transmission = 0.;
        material.transparent = true;
        material.force_single_pass = false;
    }
    renderer.render(&scene, &mut camera);
    assert_eq!(log.take(), [false, true]);
}
