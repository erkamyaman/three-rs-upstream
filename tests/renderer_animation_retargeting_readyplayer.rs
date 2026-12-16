//! Cross-check the Mixamo character and Ready Player Me playback against
//! the original FBXLoader and SkeletonUtils.retargetClip on these assets.
#[path = "../examples/webgpu_animation_retargeting_readyplayer.rs"]
#[allow(dead_code)]
mod page;

use three_rs::loaders::FbxLoader;

fn close(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "{actual:?} vs {expected:?}"
    );
}

#[test]
fn fbx_character_transfers_to_a_different_rig_in_metres() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    let children = app.source.children();
    assert_eq!(children.len(), 3);
    assert_eq!(children[0].borrow().name, "mixamorigHips");
    for (child, (name, count, n)) in children[1..]
        .iter()
        .zip([("Beta_Surface", 84816, 65), ("Beta_Joints", 62520, 64)])
    {
        let source = child.borrow();
        assert_eq!(source.name, name);
        let skin = source.payload.skinned_mesh().unwrap();
        assert_eq!(skin.skeleton.as_ref().unwrap().borrow().bones.len(), n);
        let attr = |key| skin.mesh.geometry.get_attribute(key).unwrap();
        for key in ["position", "normal", "uv", "skinIndex", "skinWeight"] {
            assert_eq!(attr(key).count(), count);
        }
        let weights = attr("skinWeight");
        let joints = attr("skinIndex");
        for i in 0..count {
            let mut total = 0.;
            for j in 0..4 {
                assert!(joints.get_component(i, j) < n as f64);
                total += weights.get_component(i, j);
            }
            assert!((total - 1.).abs() < 1e-6);
        }
    }

    assert_eq!(app.clip.name, "mixamo.com");
    assert_eq!(app.clip.tracks.len(), 66);
    assert!(app.clip.tracks.iter().all(|t| t.times.len() == 539));
    let track = |path: &str| app.clip.tracks.iter().find(|t| t.name == path).unwrap();
    let hips = track(".bones[Hips].position");
    let foot = track(".bones[LeftFoot].quaternion");
    let frame = 121;
    let time = hips.times[frame];
    let position = [-0.12300793, 1.0123539, 0.02345631];
    let rotation = [0.44249687, -0.15906578, 0.02621724, 0.88216054];
    close(&hips.values[frame * 3..][..3], &position);
    close(&foot.values[frame * 4..][..4], &rotation);
    page::animate(&mut app);
    three_rs::testing::pin_time(Some(time * 1000.));
    page::animate(&mut app);
    let rig = app
        .target
        .borrow()
        .payload
        .skinned_mesh()
        .unwrap()
        .skeleton
        .clone()
        .unwrap();
    let bone = |name| rig.borrow().get_bone_by_name(name).unwrap();
    close(&bone("Hips").borrow().position.to_array(), &position);
    close(&bone("LeftFoot").borrow().quaternion.to_array(), &rotation);
    three_rs::testing::pin_time(None);
}

#[test]
fn fbx_rejects_truncated_records_and_corrupt_compressed_data() {
    let mut bytes =
        std::fs::read(three_rs::testing::three_js_dir().join("examples/models/fbx/mixamo.fbx"))
            .unwrap();
    let loader = FbxLoader::new();
    assert!(loader.parse(&bytes[..1024]).is_err());
    let at = bytes.windows(8).position(|w| w == b"Vertices").unwrap() + 8;
    assert_eq!(bytes[at], b'd');
    assert_eq!(&bytes[at + 5..at + 9], &1u32.to_le_bytes());
    let length = u32::from_le_bytes(bytes[at + 9..at + 13].try_into().unwrap()) as usize;
    bytes[at + 13 + length - 1] ^= 1;
    assert!(loader.parse(&bytes).is_err());
}
