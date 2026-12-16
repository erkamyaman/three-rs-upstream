//! Pinned SkyscraperGenerator.js with webgpu_generator_building.html inputs.
//! Seeds 7 and 3 select storefronts and the alternate arched arcade.
#[path = "../examples/generator_city/skyscraper.rs"]
mod skyscraper;

#[test]
fn facade_attributes_preserve_room_grouping_and_material_ids() {
    for (seed, color, n, expected) in [
        (
            7,
            0x8a6a52,
            97626,
            [
                0x544f168e, 0x260cee3d, 0x3bb830e4, 0x357eee25, 0xbc249bf5, 0x1c6dfc5d,
            ],
        ),
        (
            3,
            0xbdb7a8,
            83691,
            [
                0x2a5fba08, 0x8d3129a9, 0xbbcafa63, 0x80753bb5, 0x0545a26d, 0x492bae75,
            ],
        ),
    ] {
        assert_eq!(skyscraper::pick_color(seed), color);
        let g = skyscraper::Building {
            seed,
            ..Default::default()
        }
        .geometry();
        let actual = [
            "position",
            "normal",
            "uv",
            "partId",
            "roomCenter",
            "roomSize",
        ]
        .map(|name| {
            let a = g.get_attribute(name).unwrap();
            assert_eq!(a.count(), n);
            a.array()
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .fold(0x811c9dc5u32, |h, b| {
                    (h ^ b as u32).wrapping_mul(0x01000193)
                })
        });
        assert_eq!(actual, expected, "seed {seed}: {actual:x?}");
    }
}
