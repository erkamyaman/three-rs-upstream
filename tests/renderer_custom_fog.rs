//! Check the generator outputs and the camera-dependent forest culling.
//! FNV-1a over little-endian Float32Array bytes from the pinned JS generators,
//! using the seed, size, erosion and tree count in webgpu_custom_fog.html.
#[allow(dead_code)]
#[path = "../examples/webgpu_custom_fog.rs"]
mod page;

fn hash(values: &[f32]) -> u32 {
    values
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .fold(0x811c9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x01000193)
        })
}

#[test]
fn eroded_terrain_and_tree_locations_match_js_and_respond_to_culling() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    {
        let terrain = app.terrain.borrow();
        let g = &terrain.mesh().unwrap().geometry;
        assert_eq!(g.index.as_ref().unwrap().count(), 1_572_864);
        assert_eq!(hash(&g.position().unwrap().array()), 0x949335bc);
        assert_eq!(hash(&g.normal().unwrap().array()), 0x280b8de1);
        let forest = app.forest.borrow();
        let instances = forest.payload.instanced_mesh().unwrap();
        assert_eq!(instances.count, 500_000);
        let tree = &instances.mesh.geometry;
        assert_eq!(hash(&tree.position().unwrap().array()), 0xab167ea7);
        assert_eq!(
            hash(&tree.get_attribute("cull").unwrap().array()),
            0x80f27705
        );
        assert_eq!(
            hash(&tree.get_attribute("region").unwrap().array()),
            0xaf36de96
        );
    }
    let frame = |app: &mut page::App| {
        page::animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let normal = frame(&mut app);
    app.cull_from.set(vec![50.]);
    app.cull_to.set(vec![100.]);
    let sparse = frame(&mut app);
    let changed = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 8).count();
    assert!(changed(&normal, &sparse) > 1000);
    app.fog_top.set(vec![115.]);
    app.haze.set(vec![0.004]);
    let dense = frame(&mut app);
    assert!(changed(&sparse, &dense) > 10000);
}
