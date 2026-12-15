//! Port of `three.js/test/unit/src/animation/KeyframeTrack.tests.js` and
//! `three.js/test/unit/src/animation/tracks/*.tests.js`.
//!
//! Three's `Extending` tests assert `object instanceof KeyframeTrack`; the Rust
//! port has one `KeyframeTrack` struct whose `value_type()` says which subclass
//! it is, so those assertions become a `value_type()` check.

use three_rs::animation::{InterpolationMode, KeyframeTrack, TrackValueType};

// KeyframeTrack, through `NumberKeyframeTrack` as Three's suite does.
//
// const parameters = { name: '.material.opacity', times: [ 0, 1 ],
//                      values: [ 0, 0.5 ], interpolation: DefaultInterpolation };

fn parameters() -> (&'static str, Vec<f64>, Vec<f64>, InterpolationMode) {
    (
        ".material.opacity",
        vec![0.0, 1.0],
        vec![0.0, 0.5],
        TrackValueType::Number.default_interpolation(),
    )
}

// INHERITANCE
#[test]
fn extending() {
    let (name, times, values, _) = parameters();
    let object = KeyframeTrack::number(name, times, values, None).unwrap();
    assert_eq!(
        object.value_type(),
        TrackValueType::Number,
        "NumberKeyframeTrack extends from KeyframeTrack"
    );
}

// INSTANCING
#[test]
fn instancing() {
    let (name, times, values, interpolation) = parameters();

    // name, times, values
    let object = KeyframeTrack::number(name, times.clone(), values.clone(), None);
    assert!(object.is_ok(), "Can instantiate a NumberKeyframeTrack.");

    // name, times, values, interpolation
    let object_all = KeyframeTrack::number(name, times, values, Some(interpolation));
    assert!(
        object_all.is_ok(),
        "Can instantiate a NumberKeyframeTrack with name, times, values, interpolation."
    );
}

// PUBLIC

#[test]
fn validate() {
    let valid_track =
        KeyframeTrack::number(".material.opacity", vec![0.0, 1.0], vec![0.0, 0.5], None).unwrap();
    let invalid_track = KeyframeTrack::number(
        ".material.opacity",
        vec![0.0, 1.0],
        vec![0.0, f64::NAN],
        None,
    )
    .unwrap();

    assert!(valid_track.validate());

    assert!(!invalid_track.validate());
}

#[test]
fn optimize() {
    let mut track = KeyframeTrack::number(
        ".material.opacity",
        vec![0.0, 1.0, 2.0, 3.0, 4.0],
        vec![0.0, 0.0, 0.0, 0.0, 1.0],
        None,
    )
    .unwrap();

    assert_eq!(track.values.len(), 5);

    track.optimize();

    assert_eq!(track.times, [0.0, 3.0, 4.0]);
    assert_eq!(track.values, [0.0, 0.0, 1.0]);
}

// Not in Three's suite, but the three methods the clip/mixer work leans on.

#[test]
fn shift_scale_trim() {
    let mut track = KeyframeTrack::number(
        ".material.opacity",
        vec![0.0, 1.0, 2.0, 3.0],
        vec![0.0, 1.0, 2.0, 3.0],
        None,
    )
    .unwrap();

    track.shift(1.0);
    assert_eq!(track.times, [1.0, 2.0, 3.0, 4.0]);

    track.scale(2.0);
    assert_eq!(track.times, [2.0, 4.0, 6.0, 8.0]);

    track.trim(4.0, 6.0);
    assert_eq!(track.times, [4.0, 6.0]);
    assert_eq!(track.values, [1.0, 2.0]);

    // empty tracks are forbidden, so trimming past the end keeps one keyframe
    let mut track = KeyframeTrack::number(
        ".material.opacity",
        vec![0.0, 1.0, 2.0],
        vec![0.0, 1.0, 2.0],
        None,
    )
    .unwrap();
    track.trim(10.0, 20.0);
    assert_eq!(track.times, [2.0]);
    assert_eq!(track.values, [2.0]);
}

#[test]
fn create_interpolant_evaluates_the_track() {
    let track =
        KeyframeTrack::number(".material.opacity", vec![0.0, 1.0], vec![0.0, 0.5], None).unwrap();

    let mut interpolant = track.create_interpolant(None).unwrap();
    assert_eq!(interpolant.evaluate(0.5), [0.25]);

    // `InterpolateDiscrete` holds the preceding sample instead
    let track = KeyframeTrack::number(
        ".material.opacity",
        vec![0.0, 1.0],
        vec![0.0, 0.5],
        Some(InterpolationMode::Discrete),
    )
    .unwrap();
    let mut interpolant = track.create_interpolant(None).unwrap();
    assert_eq!(interpolant.evaluate(0.5), [0.0]);
}

// `setInterpolation` falls back to the default when the subclass suppresses the
// requested factory method (`InterpolantFactoryMethodSmooth = undefined`).
#[test]
fn set_interpolation_falls_back() {
    let mut track =
        KeyframeTrack::quaternion(".quaternion", vec![0.0], vec![0.5, 0.5, 0.5, 1.0], None)
            .unwrap();

    assert_eq!(track.get_interpolation(), InterpolationMode::Linear);
    track.set_interpolation(InterpolationMode::Smooth).unwrap();
    assert_eq!(track.get_interpolation(), InterpolationMode::Linear);

    let mut track = KeyframeTrack::boolean(".visible", vec![0.0, 1.0], &[true, false]).unwrap();
    assert_eq!(track.get_interpolation(), InterpolationMode::Discrete);
    track.set_interpolation(InterpolationMode::Linear).unwrap();
    assert_eq!(track.get_interpolation(), InterpolationMode::Discrete);
}

// `KeyframeTrack.toJSON` / `AnimationClip.parseKeyframeTrack`
#[test]
fn to_json_and_parse_round_trip() {
    let track = KeyframeTrack::vector(
        ".position",
        vec![0.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 2.0, 3.0],
        Some(InterpolationMode::Discrete),
    )
    .unwrap();

    let json = track.to_json();
    assert_eq!(json["type"], "vector");
    assert_eq!(json["interpolation"], 2300);

    let parsed = KeyframeTrack::parse(&json).unwrap();
    assert_eq!(parsed, track);

    // the default interpolation is left out of the JSON
    let track = KeyframeTrack::number(".material.opacity", vec![0.0], vec![1.0], None).unwrap();
    let json = track.to_json();
    assert!(json.get("interpolation").is_none());
    assert_eq!(KeyframeTrack::parse(&json).unwrap(), track);
}

// Tracks

// BooleanKeyframeTrack — name: '.visible', times: [ 0, 1 ], values: [ true, false ]
#[test]
fn boolean_keyframe_track() {
    let object = KeyframeTrack::boolean(".visible", vec![0.0, 1.0], &[true, false]).unwrap();
    assert_eq!(
        object.value_type(),
        TrackValueType::Bool,
        "BooleanKeyframeTrack extends from KeyframeTrack"
    );
    assert_eq!(object.values, [1.0, 0.0]);
    assert_eq!(object.to_json()["values"], serde_json::json!([true, false]));
}

// ColorKeyframeTrack — name: '.material.color', times: [ 0 ], values: [ 1, 1, 1 ]
#[test]
fn color_keyframe_track() {
    let object =
        KeyframeTrack::color(".material.color", vec![0.0], vec![1.0, 1.0, 1.0], None).unwrap();
    assert_eq!(object.value_type(), TrackValueType::Color);
    assert_eq!(object.get_value_size(), 3);
}

// NumberKeyframeTrack
#[test]
fn number_keyframe_track() {
    let (name, times, values, interpolation) = parameters();
    let object = KeyframeTrack::number(name, times.clone(), values.clone(), None).unwrap();
    assert_eq!(object.value_type(), TrackValueType::Number);

    let object_all = KeyframeTrack::number(name, times, values, Some(interpolation));
    assert!(object_all.is_ok());
}

// QuaternionKeyframeTrack — name: '.rotation', times: [ 0 ], values: [ .5, .5, .5, 1 ]
#[test]
fn quaternion_keyframe_track() {
    let object =
        KeyframeTrack::quaternion(".rotation", vec![0.0], vec![0.5, 0.5, 0.5, 1.0], None).unwrap();
    assert_eq!(object.value_type(), TrackValueType::Quaternion);
    assert_eq!(object.get_value_size(), 4);

    // `InterpolantFactoryMethodLinear` is the quaternion SLERP one
    let object = KeyframeTrack::quaternion(
        ".rotation",
        vec![0.0, 1.0],
        vec![
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
        ],
        None,
    )
    .unwrap();
    let mut interpolant = object.create_interpolant(None).unwrap();
    let actual = interpolant.evaluate(0.5).to_vec();
    let eighth = std::f64::consts::FRAC_PI_8;
    assert!((actual[2] - eighth.sin()).abs() < 1e-12);
    assert!((actual[3] - eighth.cos()).abs() < 1e-12);
}

#[test]
fn quaternion_bezier_without_handles_interpolates_components() {
    // three.js 5f610f5: the same keys in mode 2301 take the SLERP path.
    let mut track = KeyframeTrack::quaternion(
        ".quaternion",
        vec![0.0, 1.0],
        vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
        Some(InterpolationMode::Bezier),
    )
    .unwrap();
    assert_eq!(track.get_interpolation(), InterpolationMode::Bezier);
    let mut sampler = track.create_interpolant(None).unwrap();
    assert_eq!(sampler.evaluate(0.5), &[0.0, 0.0, 0.5, 0.5]);

    track.set_interpolation(InterpolationMode::Smooth).unwrap();
    assert_eq!(track.get_interpolation(), InterpolationMode::Linear);
    let mut sampler = track.create_interpolant(None).unwrap();
    assert!((sampler.evaluate(0.5)[2] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-12);
}

// StringKeyframeTrack — name: '.name', times: [ 0 ], values: [ 'foo' ]
#[test]
fn string_keyframe_track() {
    let object =
        KeyframeTrack::string(".name", vec![0.0, 1.0], vec!["foo".into(), "bar".into()]).unwrap();
    assert_eq!(object.value_type(), TrackValueType::String);
    assert_eq!(object.get_interpolation(), InterpolationMode::Discrete);
    assert_eq!(object.get_value_size(), 1);
    assert_eq!(
        object.to_json()["values"],
        serde_json::json!(["foo", "bar"])
    );
    assert_eq!(
        KeyframeTrack::parse(&object.to_json()).unwrap().strings,
        ["foo", "bar"]
    );
}

// VectorKeyframeTrack — name: '.position', times: [ 0 ], values: [ 0, 0, 0 ]
#[test]
fn vector_keyframe_track() {
    let object = KeyframeTrack::vector(".position", vec![0.0], vec![0.0, 0.0, 0.0], None).unwrap();
    assert_eq!(object.value_type(), TrackValueType::Vector);
    assert_eq!(object.get_value_size(), 3);
}

// Three throws for an empty `times` array.
#[test]
fn no_keyframes_is_an_error() {
    let error = KeyframeTrack::number(".material.opacity", Vec::new(), Vec::new(), None)
        .expect_err("an empty times array is an error");
    assert_eq!(
        error.to_string(),
        "no keyframes in track named .material.opacity"
    );
}

#[test]
fn bezier_without_handles_is_linear_and_bad_pairs_are_rejected() {
    let mut data = serde_json::json!({
        "name": ".weight", "type": "number", "times": [0,2], "values": [2,10],
        "interpolation": 2303
    });
    let track = KeyframeTrack::parse(&data).unwrap();
    let mut sampler = track.create_interpolant(Some(vec![])).unwrap();
    assert_eq!(sampler.evaluate(0.5), [4.0]);
    data["settings"] = serde_json::json!({"inTangents":[0,2,1,9]});
    let partial = KeyframeTrack::parse(&data).unwrap();
    assert_eq!(partial, track);
    for bad in [
        serde_json::json!([0, 2]),
        serde_json::json!([0, "x", 2, 10]),
    ] {
        data["settings"]["outTangents"] = bad;
        assert!(KeyframeTrack::parse(&data).is_err());
    }
}

#[test]
fn bezier_handles_follow_keys_through_clip_edits() {
    use three_rs::animation::{animation_utils, AnimationClip};
    let mut track = KeyframeTrack::parse(&serde_json::json!({
        "name": ".weight", "type": "number", "times": [0,1,2], "values": [1,1,1],
        "interpolation": 2303,
        "settings": {
            "inTangents": [0,1,0.75,2,1.75,5],
            "outTangents": [0.25,2,1.25,5,2,1]
        }
    }))
    .unwrap();
    assert!(track.validate());
    track.optimize();
    assert_eq!(track.times.len(), 3);
    let source = AnimationClip::from_tracks("curve", vec![track.clone_track()]);
    let mut part = animation_utils::subclip(&source, "tail", 1., 3., 1.);
    track.trim(1., 2.).shift(-1.);
    assert_eq!(part.tracks[0], track);
    assert_eq!(track.bezier_handles[0].outgoing, [0.25, 5.0]);
    let sample = |t: &KeyframeTrack| t.create_interpolant(None).unwrap().evaluate(0.5)[0];
    assert_eq!(sample(&track), 4.);
    animation_utils::make_clip_additive(&mut part, 0., None, 1.);
    assert_eq!(sample(&part.tracks[0]), 3.);
    assert_eq!(sample(&source.tracks[0]), 1.75);
}

#[test]
fn subclip_keeps_strings_in_step_with_numeric_tracks() {
    use three_rs::animation::{animation_utils, AnimationClip};
    let labels = KeyframeTrack::string(
        ".name",
        vec![0., 1., 2.],
        vec!["a".into(), "b".into(), "c".into()],
    )
    .unwrap();
    let source = AnimationClip::from_tracks("names", vec![labels]);
    let tail = animation_utils::subclip(&source, "tail", 1., 3., 1.);
    assert_eq!(tail.tracks[0].times, [0., 1.]);
    assert_eq!(tail.tracks[0].strings, ["b", "c"]);
}

#[test]
fn bezier_scale_preserves_large_adjacent_key_times_and_handles() {
    use three_rs::math::BezierHandles;

    let mut track = KeyframeTrack::number(
        ".weight",
        vec![100_000_000.0, 100_000_001.0],
        vec![0.0, 0.0],
        Some(InterpolationMode::Bezier),
    )
    .unwrap();
    track.bezier_handles = vec![
        BezierHandles {
            incoming: [100_000_000.0, 0.0],
            outgoing: [100_000_000.25, 1.0],
        },
        BezierHandles {
            incoming: [100_000_000.75, 1.0],
            outgoing: [100_000_001.0, 0.0],
        },
    ];

    track.scale(0.5);
    assert_eq!(track.times, [50_000_000.0, 50_000_000.5]);
    assert_eq!(track.bezier_handles[0].outgoing, [50_000_000.125, 1.0]);
    assert_eq!(track.bezier_handles[1].incoming, [50_000_000.375, 1.0]);
    let mut sampler = track.create_interpolant(None).unwrap();
    assert_eq!(sampler.evaluate(50_000_000.25), [0.75]);
}

// Three 5f610f5, AnimationClip.parse followed by createInterpolant([]).
#[test]
fn bezier_clip_rounds_before_and_after_frame_rate_conversion() {
    use three_rs::animation::AnimationClip;
    for (times, values, expected) in [
        ([0., 30.], [0., 1.], 0.7789532807934993),
        ([0.3, 29.3], [0.1, 0.7], 0.6858781423661254),
    ] {
        let clip = AnimationClip::parse(&serde_json::json!({
            "name":"ease", "fps":30, "tracks":[{
                "name":".weight", "type":"number", "times":times, "values":values,
                "interpolation":2303,
                "settings":{"inTangents":[0,0,8,1],"outTangents":[7,0,30,1]}
            }]
        }))
        .unwrap();
        let track = &clip.tracks[0];
        // At 0.3 and 29.3 frames the first Float32Array write changes
        // which representable time is nearest after conversion to seconds.
        let seconds = |frame: f64| f64::from((f64::from(frame as f32) / 30.0) as f32);
        assert_eq!(track.times, times.map(seconds));
        assert_eq!(track.bezier_handles[0].outgoing[0], seconds(7.0));
        assert_eq!(track.bezier_handles[1].incoming[0], seconds(8.0));
        let sample = track.create_interpolant(None).unwrap().evaluate(0.5)[0];
        assert!((sample - expected).abs() < 1e-12, "{sample} != {expected}");
        assert_eq!(
            AnimationClip::parse(&clip.to_json()).unwrap().tracks,
            clip.tracks
        );
    }
}
