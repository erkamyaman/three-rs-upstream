//! One geometry, two independent morph rows. Probe actual rendered positions
//! for relative and absolute targets before and after updating those rows.
use std::rc::Rc;
use three_rs::core::BufferAttribute;
use three_rs::{
    plane_geometry, Color, InstancedMesh, Matrix4, MeshBasicNodeMaterial, OrthographicCamera,
    Renderer, RendererParameters, Scene,
};

#[test]
fn instanced_morph_rows_are_independent_and_refresh_without_recompiling() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(96., 96.);
    let mut camera = OrthographicCamera::new(-1., 1., 1., -1., 0., 2.);
    camera.object.position.z = 1.;
    for relative in [true, false] {
        let mut shape = plane_geometry(0.5, 0.5, 1, 1);
        let p = shape.position().unwrap();
        let mut target = Vec::new();
        for i in 0..p.count() {
            if relative {
                target.extend([0., 0.6, 0.]);
            } else {
                target.extend([p.get_x(i) as f32, p.get_y(i) as f32 + 0.6, 0.]);
            }
        }
        shape.set_morph_attribute("position", vec![BufferAttribute::new(target, 3)]);
        shape.morph_targets_relative = relative;
        let geometry = Rc::new(shape);
        let mut scene = Scene::new();
        scene.set_background(Color::from_hex(0));
        let object = InstancedMesh::new(geometry.clone(), MeshBasicNodeMaterial::new(), 2);
        let update = |weights: [f64; 2]| {
            let mut node = object.borrow_mut();
            let mesh = node.payload.instanced_mesh_mut().unwrap();
            for (i, weight) in weights.into_iter().enumerate() {
                let mut m = Matrix4::identity();
                m.make_translation(i as f64 - 0.5, -0.3, 0.);
                mesh.set_matrix_at(i, &m);
                mesh.set_morph_at(i, &[weight]);
                assert_eq!(mesh.get_morph_at(i).unwrap(), &[weight as f32]);
            }
            assert!(mesh.get_morph_at(2).is_none());
            mesh.morph_texture().unwrap()
        };
        scene.add(&object);
        let map = update([1., 0.]);
        let first_version = map.version();
        let draw = |renderer: &mut Renderer, camera: &mut OrthographicCamera| {
            renderer.render(&scene, camera);
            let (_, _, rgba) = renderer.read_canvas_pixels().unwrap();
            [(24, 34), (72, 34), (24, 62), (72, 62)].map(|(x, y)| rgba[(y * 96 + x) * 4] > 200)
        };
        assert_eq!(draw(&mut renderer, &mut camera), [true, false, false, true]);
        let cached = renderer.program_cache_lens();
        assert_eq!(update([1., 0.]).version(), first_version);
        let next = update([0., 1.]);
        assert_eq!(next.id(), map.id());
        assert_eq!(next.version(), first_version + 1);
        assert_eq!(draw(&mut renderer, &mut camera), [false, true, true, false]);
        assert_eq!(renderer.program_cache_lens(), cached);
        // A cloned mesh has its own texture even though the geometry is shared.
        let mut copy = object.borrow().payload.instanced_mesh().unwrap().clone();
        copy.set_morph_at(0, &[1.]);
        assert_ne!(copy.morph_texture().unwrap().id(), map.id());
        assert!(three_rs::nodes::morph::get_entry(&geometry)
            .unwrap()
            .instance_weights
            .is_none());
        assert_eq!(draw(&mut renderer, &mut camera), [false, true, true, false]);
    }
}
