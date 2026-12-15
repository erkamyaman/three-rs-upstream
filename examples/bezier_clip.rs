//! Play a three.js animation on a scene node without a GPU or external assets.
//! Run `cargo run --locked --example bezier_clip` from the repository root.

use three_rs::animation::{AnimationClip, AnimationMixer, SceneResolver};
use three_rs::Group;

fn main() -> Result<(), three_rs::Error> {
    // Travel from x=0 to x=1 in 30 frames. The Y handles lift the group
    // between two ground-level keys. Z remains fixed throughout.
    let clip = AnimationClip::parse(&serde_json::json!({
        "name": "hop", "fps": 30,
        "tracks": [{
            "name": ".position", "type": "vector", "interpolation": 2303,
            "times": [0, 30], "values": [0, 0, 0, 1, 0, 0],
            "settings": {
                "inTangents":  [0, 0, 0, 0, 0, 0,  8, 1, 20, 1, 20, 0],
                "outTangents": [7, 0, 10, 1, 10, 0,  30, 1, 30, 0, 30, 0]
            }
        }]
    }))?;
    let group = Group::new();
    let mut mixer = AnimationMixer::new(Box::new(SceneResolver::new(group.clone())));
    let action = mixer.clip_action(&clip, None, None);
    mixer.play(action);

    for step in 0..=4 {
        let t = step as f64 / 4.0;
        mixer.set_time(t);
        let p = group.borrow().position;
        println!("{t:.2}s   x={:.6}   y={:.6}   z={:.6}", p.x, p.y, p.z);
    }
    Ok(())
}
