//! A shadow catcher multiplies visibility from the lights. Ordinary lighting
//! and changes in tint or intensity must not affect the shadow opacity.
use std::rc::Rc;
use three_rs::materials::ShadowNodeMaterial;
use three_rs::nodes::tsl::float;
use three_rs::{
    plane_geometry, Background, Color, DirectionalLight, Mesh, PerspectiveCamera, Renderer, Scene,
};

#[test]
fn shadow_mask_uses_visibility_not_light_energy() {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_size(16., 16.);
    renderer.shadow_map_enabled = true;
    let mut camera = PerspectiveCamera::new(45., 1., 0.1, 100.);
    camera.node.borrow_mut().position.z = 2.;
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(0xffffff)));
    let plane = Mesh::new(
        Rc::new(plane_geometry(2., 2., 1, 1)),
        ShadowNodeMaterial::shadow(Color::from_hex(0), 0.8),
    );
    plane.borrow_mut().receive_shadow = true;
    scene.add(&plane);
    let light = |visibility: f64, intensity: f64| {
        let light = DirectionalLight::new(Color::from_hex(0xff0000), intensity);
        light.borrow_mut().cast_shadow = true;
        light
            .borrow_mut()
            .light_mut()
            .unwrap()
            .shadow
            .as_mut()
            .unwrap()
            .shadow_node = Some(float(visibility));
        scene.add(&light);
    };
    let mut pixel = || {
        renderer.render(&scene, &mut camera);
        let rgba = renderer.read_canvas_pixels().unwrap().2;
        let p = &rgba[4 * (16 * 8 + 8)..][..3];
        assert_eq!(p[0], p[1]);
        assert_eq!(p[0], p[2]);
        p[0]
    };
    light(1., 20.);
    assert_eq!(pixel(), 255);
    light(0.5, 0.1);
    let single = pixel();
    light(0.5, 10.);
    let double = pixel();
    light(0., 1.);
    let full = pixel();
    assert!(
        255 > single && single > double && double > full && full > 0,
        "{single},{double},{full}"
    );
}
