//! Mesh.count alone cannot establish that a skinned draw uses the matrices
//! or that a new pose reaches the GPU on the next frame.
#[path = "../examples/webgpu_skinning_instancing.rs"]
#[allow(dead_code)]
mod page;

fn frame(app: &mut page::App) -> Vec<u8> {
    page::animate(app);
    app.renderer.read_canvas_pixels().unwrap().2
}

fn visible(pixels: &[u8]) -> usize {
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[..3].iter().any(|c| *c > 20))
        .count()
}

#[test]
fn copies_share_a_live_pose_and_are_spread_across_the_ground() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let mut skins = vec![];
    app.scene.borrow().node.traverse(&mut |node| {
        if node.borrow().payload.skinned_mesh().is_some() {
            skins.push(node.clone());
        }
    });
    assert!(!skins.is_empty());
    for node in &skins {
        let mut n = node.borrow_mut();
        let skin = n.payload.skinned_mesh_mut().unwrap();
        assert_eq!(skin.instance_matrix.as_ref().unwrap().count(), page::COUNT);
        assert_eq!(skin.mesh.count, Some(page::COUNT));
        skin.mesh.count = Some(1);
    }
    let single = frame(&mut app);
    for node in &skins {
        node.borrow_mut()
            .payload
            .skinned_mesh_mut()
            .unwrap()
            .mesh
            .count = Some(page::COUNT);
    }
    let crowd = frame(&mut app);
    assert!(visible(&single) > 100);
    assert!(visible(&crowd) > 3 * visible(&single));
    let bones = skins[0]
        .borrow()
        .payload
        .skinned_mesh()
        .unwrap()
        .skeleton
        .clone()
        .unwrap();
    let pose = bones.borrow().bone_matrices.clone();
    three_rs::testing::pin_time(Some(500.));
    let next = frame(&mut app);
    assert_ne!(pose, bones.borrow().bone_matrices);
    assert!(
        next.as_chunks::<4>()
            .0
            .iter()
            .zip(crowd.as_chunks::<4>().0.iter())
            .filter(|(a, b)| (a[..3].iter().any(|c| *c > 20)) != (b[..3].iter().any(|c| *c > 20)))
            .count()
            > 100
    );
    three_rs::testing::pin_time(None);
}
