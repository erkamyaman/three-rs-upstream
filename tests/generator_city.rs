//! FNV-1a hashes of Float32Arrays in the pinned CityGenerator.js, seed 94.
#[path = "../examples/generator_city/facade.rs"]
pub mod facade;
#[path = "../examples/generator_city/finishes.rs"]
pub mod finishes;
#[path = "../examples/generator_city/layout.rs"]
pub mod layout;
#[path = "../examples/generator_city/parts.rs"]
pub mod parts;
#[path = "../examples/generator_city/props.rs"]
pub mod props;
#[path = "../examples/generator_city/skyscraper.rs"]
pub mod skyscraper;

fn hash(values: impl IntoIterator<Item = f32>) -> u32 {
    values
        .into_iter()
        .flat_map(f32::to_le_bytes)
        .fold(0x811c9dc5u32, |h, b| {
            (h ^ b as u32).wrapping_mul(0x01000193)
        })
}

#[test]
fn seeded_towers_and_street_placements() {
    let city = layout::Layout::new(94);
    assert_eq!(city.towers.len(), 24);
    assert_eq!(
        hash(city.towers.iter().flat_map(|(b, p)| {
            [p.x, p.y + b.height / 2., p.z, b.width, b.height, b.depth].map(|v| v as f32)
        })),
        0x3d1dcd22
    );
    for (poses, len, expected) in [
        (&city.slabs, 4, 0xab721145),
        (&city.lights, 40, 0x673deb05),
        (&city.signals, 8, 0x23b805c5),
        (&city.cans, 16, 0xdfa08a05),
        (&city.benches, 8, 0xdf57a407),
        (&city.hydrants, 16, 0x7f47c387),
        (&city.trees, 55, 0x3c59cf2d),
    ] {
        assert_eq!(poses.len(), len);
        let actual = hash(poses.iter().flat_map(|m| m.elements.map(|v| v as f32)));
        assert_eq!(actual, expected, "{len}: {actual:x}");
    }
    assert_eq!(city.people.len(), 92);
    assert_eq!(city.cars.len(), 144);
}

#[test]
fn indexed_props_preserve_part_attributes() {
    for (g, len, expected) in [
        (
            props::streetlight(),
            232,
            [0xf8136c51, 0x60c715, 0xd732a225, 0xee7a0785],
        ),
        (
            props::trafficlight(),
            472,
            [0x5ead49c9, 0xf3238cad, 0xd8a7c77c, 0x8cdf465],
        ),
        (
            props::trashcan(),
            367,
            [0x1ba8767a, 0x9f22274c, 0xde36154a, 0x49d3eef5],
        ),
        (
            props::bench(),
            480,
            [0xcf6c8c89, 0x8471a9e5, 0xa1650bc5, 0xca62eec5],
        ),
        (
            props::hydrant(),
            787,
            [0x2615c744, 0x9a7aa16a, 0x72f71ac3, 0x1ed07b15],
        ),
        (
            props::street_tree(),
            731,
            [0x1a558bb, 0x67eba843, 0x847aa77a, 0xfb93c985],
        ),
    ] {
        let actual = ["position", "normal", "uv", "partId"]
            .map(|a| hash(g.get_attribute(a).unwrap().array().iter().copied()));
        assert_eq!(g.position().unwrap().count(), len);
        assert_eq!(actual, expected);
    }
}
#[path = "../examples/generator_city/cars.rs"]
pub mod cars;
#[test]
fn car_models_and_buckets() {
    let city = layout::Layout::new(94);
    let cars = cars::buckets(&city.cars);
    assert_eq!(cars.len(), 3);
    for (car, (n, matrices, vertices, expected)) in cars.iter().zip([
        (
            47,
            0xafe25d09,
            1136,
            [0xad3c1c34u32, 0xddf9b7d4, 0x9a8283d3, 0x1cadd665],
        ),
        (
            68,
            0x27fb4835,
            1080,
            [0xd1962fcb, 0xa7ff4282, 0x861bfaf0, 0xff110e5],
        ),
        (
            29,
            0x48d09a63,
            1098,
            [0x6fa9ecf9, 0xfe2c3778, 0x7ad9951c, 0xe1683405],
        ),
    ]) {
        let g = cars::geometry(car.model);
        let actual = ["position", "normal", "uv", "partId"]
            .map(|a| hash(g.get_attribute(a).unwrap().array().iter().copied()));
        assert_eq!(g.position().unwrap().count(), vertices);
        assert_eq!(car.poses.len(), n);
        assert_eq!(
            hash(car.poses.iter().flat_map(|m| m.elements.map(|v| v as f32))),
            matrices
        );
        assert_eq!(actual, expected);
    }
}
#[path = "../examples/generator_city/people.rs"]
pub mod people;
#[test]
fn walking_and_standing_buckets() {
    let city = layout::Layout::new(94);
    for (pose, (walk, n, matrices, vertices, expected)) in
        people::buckets(&city.people).iter().zip([
            (
                true,
                59,
                0x797b5596,
                430,
                [0x9b9efea1u32, 0x8de292e5, 0xc377d9bb, 0xb441a035],
            ),
            (
                false,
                33,
                0x21609fa9,
                474,
                [0x7d341fdd, 0x5a463928, 0xade3b64, 0x4fbf4ff5],
            ),
        ])
    {
        let g = people::geometry(walk);
        let actual = ["position", "normal", "uv", "partId"]
            .map(|a| hash(g.get_attribute(a).unwrap().array().iter().copied()));
        assert_eq!(g.position().unwrap().count(), vertices);
        assert_eq!(pose.matrices.len(), n);
        assert_eq!(
            hash(
                pose.matrices
                    .iter()
                    .flat_map(|m| m.elements.map(|v| v as f32))
            ),
            matrices
        );
        assert_eq!(actual, expected);
    }
}
#[path = "../examples/generator_city/street.rs"]
pub mod street;
#[test]
fn extruded_sidewalk_and_curb() {
    for (curb, len, expected) in [
        (false, 324, [0xd6cc5452, 0x92352df5, 0x9cd24319]),
        (true, 672, [0xcbd88281, 0xd7284225, 0xd35ff00d]),
    ] {
        let g = street::sidewalk(curb);
        assert_eq!(g.position().unwrap().count(), len);
        let actual = ["position", "normal", "uv"]
            .map(|a| hash(g.get_attribute(a).unwrap().array().iter().copied()));
        assert_eq!(actual, expected, "{actual:x?}");
    }
}
