//! Fixed samples from three.js 5f610f5. tools/verify/native covers generated inputs.
use three_rs::core::ArrayKind;
use three_rs::math::{math_utils::*, Quaternion};

#[test]
fn seeded_sequences_reset_and_are_independent() {
    let mut stream = SeededRandom::default();
    let expected = [0.6074679309967905, 0.19144689152017236, 0.43751312675885856];
    for (i, draw) in expected.into_iter().enumerate() {
        assert_eq!(seeded_random((i == 0).then_some(1234567)), draw);
        assert_eq!(stream.draw(), draw);
    }
    assert_eq!(seeded_random(Some(1234567)), expected[0]);
    let mut wrap = SeededRandom::new(u32::MAX);
    assert_eq!(seeded_random(Some(u32::MAX)), wrap.draw());
    assert_eq!(seeded_random(None), wrap.draw());
}

#[test]
fn uuid_draw_order_version_and_variant_match_three() {
    let mut sequence = [0., 0.25, 0.5, 0.75].into_iter();
    assert_eq!(
        generate_uuid_with(|| sequence.next().unwrap()),
        "00000000-ffff-4f3f-bfff-ff7fffffffbf"
    );
    assert!(sequence.next().is_none());
    assert_ne!(generate_uuid(), generate_uuid());
    assert_eq!(rand_int(-2., 3., || 0.9999), 3.);
    assert_eq!(rand_float(2., 0., || 0.25), 1.5);
    assert_eq!(rand_float_spread(8., || 0.75), -2.);
}

#[test]
fn normalized_numbers_preserve_signed_zero_nan_and_js_half_ties() {
    for kind in [ArrayKind::I8, ArrayKind::I16, ArrayKind::I32] {
        assert!(denormalize(f64::NAN, kind).is_nan());
        assert_eq!(normalize(-0., kind).to_bits(), (-0.0_f64).to_bits());
    }
    assert_eq!(denormalize(-128., ArrayKind::I8), -1.);
    assert_eq!(normalize(-0.5, ArrayKind::I8), -63.);
    assert_eq!(normalize(0.5, ArrayKind::I8), 64.);
    assert_eq!(
        normalize(-0.5 / 255., ArrayKind::U8).to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(normalize((0.5_f64 / 255.).next_down(), ArrayKind::U8), 0.);
    assert_eq!(normalize(1., ArrayKind::U32), 4294967295.);
    assert_eq!(normalize(1., ArrayKind::F16), 65535.);
}

#[test]
fn all_proper_euler_orders_set_each_component() {
    use ProperEulerOrder::*;
    let (a, b, c, d) = (
        0.2695827943357956,
        -0.3324205024758627,
        -0.02665051891110248,
        0.903388884353559,
    );
    for (order, expected) in [
        (XYX, [a, b, c, d]),
        (YZY, [c, a, b, d]),
        (ZXZ, [b, c, a, d]),
        (XZX, [a, -c, b, d]),
        (YXY, [b, a, -c, d]),
        (ZYZ, [-c, b, a, d]),
    ] {
        let mut q = Quaternion::default();
        set_quaternion_from_proper_euler(&mut q, 0.37, -0.68, 0.21, order);
        for (x, y) in [q.x, q.y, q.z, q.w].into_iter().zip(expected) {
            assert!((x - y).abs() < 1e-14, "{order:?}: {x} != {y}");
        }
    }
}
