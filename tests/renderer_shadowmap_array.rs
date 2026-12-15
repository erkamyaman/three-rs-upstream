//! Verify tiled shadows independently of the large randomized scenery.
use std::rc::Rc;
use three_rs::addons::tile_shadow::TileShadowNode;
use three_rs::lights::LightShadow;
use three_rs::nodes::tsl::{float, shadow_map_compare_layer, vec2, vec4_join};
use three_rs::textures::DepthTexture;
use three_rs::{
    box_geometry, Mesh, MeshBasicNodeMaterial, QuadMesh, RenderTarget, Renderer,
    RendererParameters, Scene, Vector3,
};

fn compare(renderer: &mut Renderer, depth: &DepthTexture, z: f64) -> [u8; 4] {
    // A channel per layer. Sampling a single view for all layers cannot
    // produce different values within this pixel.
    let mut material = MeshBasicNodeMaterial::new();
    material.fragment_node = Some(vec4_join(
        (0..4)
            .map(|layer| shadow_map_compare_layer(depth, vec2(0.5, 0.5), layer, float(z)))
            .collect(),
    ));
    let target = RenderTarget::new(1, 1);
    renderer.set_render_target(Some(target.clone()));
    renderer.render_quad(&QuadMesh::new(material));
    renderer.set_render_target(None);
    let (_, _, rgba) = renderer.read_target_pixels(&target).unwrap();
    rgba.try_into().unwrap()
}

#[test]
fn tiled_shadow_layers_preserve_order_and_independent_depth() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    let mut source = LightShadow::directional();
    source.map_size.set(32., 32.);
    source.camera.set_bounds(-6., 6., 5., -3.);
    source.camera.set_near(1.);
    source.camera.set_far(11.);
    let mut tiles = TileShadowNode::new(0, &source, 2, 2);
    let position = Vector3::new(0., 0., 10.);
    tiles.update(&source, position, Vector3::ZERO);
    let mut scene = Scene::new();
    let geometry = Rc::new(box_geometry(1., 1., 0.5, 1, 1, 1));
    let mut boxes = Vec::new();
    // Shoot straight down -Z. The tile centers are (-3,3), (3,3),
    // (-3,-1), (3,-1) and the back faces sit at depths .225, .425, .625, .825.
    for (x, y, z) in [(-3., 3., 7.), (3., 3., 5.), (-3., -1., 3.), (3., -1., 1.)] {
        let object = Mesh::new(geometry.clone(), MeshBasicNodeMaterial::new());
        object.borrow_mut().position.set(x, y, z);
        object.borrow_mut().cast_shadow = true;
        scene.add(&object);
        boxes.push(object);
    }
    tiles.render_maps(&mut renderer, &mut scene);
    let depth = tiles.depth();
    assert_eq!(depth.layers(), 4);
    for (i, z) in [0.15, 0.3, 0.5, 0.7, 0.9].into_iter().enumerate() {
        let expected = std::array::from_fn(|layer| if layer < i { 0 } else { 255 });
        assert_eq!(compare(&mut renderer, &depth, z), expected, "depth {z}");
    }
    // Disable just one caster and change the map size. Its old shadow must
    // disappear, but the other three layers must still hold their occluders.
    boxes[1].borrow_mut().cast_shadow = false;
    source.map_size.set(64., 48.);
    tiles.update(&source, position, Vector3::ZERO);
    tiles.render_maps(&mut renderer, &mut scene);
    assert!(boxes[1].borrow().visible);
    assert_eq!(compare(&mut renderer, &depth, 0.9), [0, 255, 0, 0]);
    // A cleared depth of 1 is equal to the reference. TileShadowNode uses
    // strict Less, unlike the normal LessEqual shadow sampler.
    assert_eq!(compare(&mut renderer, &depth, 1.), [0; 4]);
}

#[test]
#[should_panic(expected = "depth layer out of bounds")]
fn invalid_layer_is_rejected_before_rendering() {
    let target = RenderTarget::new(2, 2);
    target.set_depth_texture(DepthTexture::new_array(4));
    target.set_depth_layer(4);
}

#[test]
fn batch_colors_survive_vertex_colors_without_a_color_attribute() {
    use three_rs::objects::BatchedMesh;
    use three_rs::{plane_geometry, Color, Matrix4, OrthographicCamera};

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(16., 8.);
    // Keep the source geometry outside the camera, with only its two
    // transformed copies inside. Culling on the packed geometry drops both.
    let mut camera = OrthographicCamera::new(18., 22., 1., -1., -1., 1.);
    let scene = Scene::new();
    let mut material = MeshBasicNodeMaterial::new();
    material.vertex_colors = true;
    let mesh = BatchedMesh::new(2, 4, 6, material);
    {
        let mut object = mesh.borrow_mut();
        let batch = object.payload.batched_mesh_mut().unwrap();
        let plane = plane_geometry(1., 1., 1, 1);
        assert!(!plane.has_attribute("color"));
        let id = batch.add_geometry(&plane);
        for (x, color) in [(19., 0xff0000), (21., 0x00ff00)] {
            let instance = batch.add_instance(id);
            let mut matrix = Matrix4::identity();
            matrix.make_translation(x, 0., 0.);
            batch.set_matrix_at(instance, &matrix);
            batch.set_color_at(instance, &Color::from_hex(color));
        }
    }
    scene.add(&mesh);
    renderer.render(&scene, &mut camera);
    let (_, _, pixels) = renderer.read_canvas_pixels().unwrap();
    for (x, expected) in [(4, [255, 0, 0]), (12, [0, 255, 0])] {
        let start = (4 * 16 + x) * 4;
        assert_eq!(&pixels[start..start + 3], &expected);
    }
    let mut object = mesh.borrow_mut();
    let batch = object.payload.batched_mesh_mut().unwrap();
    let bounds = batch.bounding_sphere.unwrap();
    assert!((bounds.center.x - 20.).abs() < 1e-6);
    assert!((bounds.radius - 1. - 0.5_f64.sqrt()).abs() < 1e-6);
    let mut moved = Matrix4::identity();
    moved.make_translation(27., 0., 0.);
    batch.set_matrix_at(1, &moved);
    assert!(batch.bounding_sphere.is_none());
    batch.compute_bounding_sphere();
    let bounds = batch.bounding_sphere.unwrap();
    assert!((bounds.center.x - 23.).abs() < 1e-6);
    assert!((bounds.radius - 4. - 0.5_f64.sqrt()).abs() < 1e-6);
}
