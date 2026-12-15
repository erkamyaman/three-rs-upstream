//! Sun and tiled cascades draw into a normal render target. Each caster must
//! retain its own face culling and alpha discard, as on a regular shadow map.
use std::rc::Rc;
use three_rs::addons::sun_shadow::SunShadowNode;
use three_rs::lights::LightShadow;
use three_rs::materials::Side;
use three_rs::nodes::tsl::vec4;
use three_rs::{
    plane_geometry, Mesh, MeshBasicNodeMaterial, PerspectiveCamera, Renderer, Scene, Vector3,
};

#[test]
fn atlas_respects_double_sided_cutouts_and_restores_the_scene() {
    let mut camera = PerspectiveCamera::new(60., 1., 0.1, 10.);
    camera.node.borrow_mut().position.z = 3.;
    camera.update_matrix_world();
    let mut source = LightShadow::directional();
    let mut shadow = SunShadowNode::new(0, &mut source, 128);
    shadow.update(&camera, &source, Vector3::new(0., 0., 1.));
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.shadow_map_enabled = true;
    let mut scene = Scene::new();
    let geometry = Rc::new(plane_geometry(2., 2., 1, 1));
    let mut sample = |side: Side, opacity: f64| {
        let mut mat = MeshBasicNodeMaterial::new();
        mat.side = side;
        mat.color_node = Some(vec4(1., 1., 1., opacity));
        mat.alpha_test = 0.5;
        let mesh = Mesh::new(geometry.clone(), mat);
        mesh.borrow_mut().cast_shadow = true;
        scene.add(&mesh);
        shadow.render_maps(&mut renderer, &mut scene);
        scene.remove(&mesh);
        assert!(scene.override_material.is_none());
        assert!(renderer.shadow_map_enabled);
        renderer
            .read_render_target_pixels(shadow.atlas(), 64, 64, 1, 1, 0)
            .unwrap()[3]
    };
    assert_eq!(sample(Side::Front, 1.), 0);
    assert_eq!(sample(Side::Double, 1.), 255);
    assert_eq!(sample(Side::Double, 0.25), 0);
}
