//! Procedural finishes and part masks for the street furniture, people and vehicles.
use super::facade::bump;
use three_rs::nodes::materialx::{mx_fractal_noise_float, mx_noise_float};
use three_rs::nodes::tsl::{
    attribute, color, float, fwidth, instance_index, mix, normal_geometry, normal_view,
    normal_world_geometry, position_geometry, position_local, position_view_direction,
    position_world, smoothstep, step, time, to_varying_with_interpolation, uv, vec2, vec2_join,
    vec3, vec3_join, vec3s, Interpolation,
};
use three_rs::nodes::Type;
use three_rs::{Color, MeshStandardNodeMaterial};
fn part_id() -> three_rs::nodes::NodeRef {
    to_varying_with_interpolation(
        None,
        attribute("partId", Type::F32),
        Interpolation::FlatEither,
    )
}

pub fn streetlight() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_lens = part_id.equal(1.);
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_lens.select(color(0xfff0cc), color(0x40433d)));
    material.roughness_node = Some(is_lens.select(float(0.3), float(0.5)));
    material.metalness_node = Some(is_lens.select(float(0.), float(0.7)));
    material.emissive_node = Some(is_lens.select(color(0xffe2a6).mul(60.), color(0x000000)));
    material
}

pub fn trafficlight() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_green = part_id.equal(3.);
    let is_lens = part_id.greater_than(0.5);
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(part_id.equal(1.).select(
        color(0x3a0a06),
        part_id.equal(2.).select(
            color(0x402608),
            is_green.select(color(0x2bd24b), color(0x233029)),
        ),
    ));
    material.roughness_node = Some(is_lens.select(float(0.3), float(0.5)));
    material.metalness_node = Some(is_lens.select(float(0.), float(0.7)));
    material.emissive_node = Some(is_green.select(color(0x2bd24b).mul(18.), color(0x000000)));
    material
}

pub fn bench() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_wood = part_id.equal(0.);
    let p = position_geometry();
    let grain = mx_fractal_noise_float(p.mul(vec3(3., 60., 60.)), 2, 2., 0.5, 1.)
        .mul(0.5)
        .add(0.5);
    let board = p
        .z()
        .mul(10.5)
        .floor()
        .add(p.y().mul(8.).floor().mul(7.3))
        .mul(17.53)
        .sin()
        .mul(43758.5453)
        .fract();
    let weather = mx_fractal_noise_float(p.mul(1.6), 2, 2., 0.5, 1.)
        .mul(0.5)
        .add(0.5);
    let stained = mix(
        color(0x5e412a),
        color(0x8a6242),
        grain.mul(0.7).add(board.mul(0.3)),
    );
    let wood = mix(&stained, color(0x7c7468), weather.mul(0.45));
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_wood.select(&wood, color(0x232322)));
    material.roughness_node = Some(is_wood.select(grain.mul(0.25).add(0.65), float(0.5)));
    material.metalness_node = Some(is_wood.select(float(0.), float(0.6)));
    material
}

pub fn hydrant() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_cap = part_id.equal(1.);
    let p = position_geometry();
    let wear = mx_fractal_noise_float(p.mul(9.), 3, 2., 0.5, 1.)
        .mul(0.5)
        .add(0.5);
    let faded = mix(color(0x8f2f1e), color(0xb85a38), wear.mul(0.6));
    let rust_mask = smoothstep(0.28, 0.02, p.y()).max(smoothstep(0.55, 0.85, &wear).mul(0.5));
    let body = mix(&faded, color(0x4a2c1a), rust_mask.mul(0.8));
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_cap.select(color(0x8a8a80), &body));
    material.roughness_node =
        Some(is_cap.select(float(0.45), wear.mul(0.3).add(rust_mask.mul(0.25)).add(0.5)));
    material.metalness_node = Some(is_cap.select(float(0.8), float(0.15)));
    material
}

pub fn trashcan() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_rim = part_id.equal(1.);
    let is_trash = part_id.equal(2.);
    let weave = {
        let u = uv().x().mul(26.);
        let v = uv().y().mul(9.);
        let a = u.add(&v).fract().sub(0.5).abs();
        let b = u.sub(&v).fract().sub(0.5).abs();
        smoothstep(0.3, 0.2, a.min(&b))
    };
    let p = position_geometry();
    let grime = smoothstep(0.45, 0.05, p.y()).mul(0.5).one_minus();
    let green = color(0x39543a).mul(&grime);
    let drum_color = mix(color(0x101210), &green, &weave);
    let fleck = step(
        0.82,
        mx_fractal_noise_float(p.mul(34.), 2, 2., 0.5, 1.)
            .mul(0.5)
            .add(0.5),
    );
    let trash = mix(
        color(0x24221d),
        color(0xa89e88),
        fleck.mul(smoothstep(0.6, 0.75, p.y())),
    );
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node =
        Some(is_trash.select(&trash, is_rim.select(green.mul(1.15), &drum_color)));
    material.roughness_node = Some(is_trash.select(float(0.9), float(0.55)));
    material.metalness_node = Some(is_trash.select(float(0.), float(0.5)));
    material
}

pub fn street_tree() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_leaf = part_id.equal(1.);
    let is_grate = part_id.equal(2.);
    let p = position_geometry();
    let patch = mx_fractal_noise_float(position_world().mul(0.55), 2, 2., 0.5, 1.)
        .mul(0.5)
        .add(0.5);
    let tufts = mx_fractal_noise_float(position_world().mul(2.2), 2, 2., 0.5, 1.)
        .mul(0.5)
        .add(0.5);
    let sparkle = mx_noise_float(position_world().mul(9.), 1., 0.)
        .mul(0.5)
        .add(0.5);
    let crown_dist = p.sub(vec3(0., 3.9, 0.1)).length().div(3.1);
    let interior_ao = smoothstep(0.1, 1.05, &crown_dist).mul(0.5).add(0.5);
    let tree_lane = instance_index()
        .to_float()
        .mul(12.9898)
        .sin()
        .mul(43758.5453)
        .fract();
    let sky_lift = normal_world_geometry().y().mul(0.5).add(0.5);
    let leaf_base = mix(color(0x33511f), color(0x5d7c33), &sky_lift);
    let leaf_varied = mix(&leaf_base, color(0x77822f), patch.mul(0.55));
    let leaf_tinted = mix(&leaf_varied, color(0x7d7c2c), tree_lane.mul(0.3));
    let leaf_lit = leaf_tinted
        .mul(tufts.mul(0.35).add(0.75))
        .mul(sparkle.mul(0.24).add(0.88));
    let leaf = leaf_lit.mul(&interior_ao);
    let ridge = mx_fractal_noise_float(
        vec3_join(vec![p.x().mul(9.), p.y().mul(1.4), p.z().mul(9.)]),
        2,
        2.,
        0.5,
        1.,
    )
    .abs()
    .one_minus();
    let bark = mix(
        color(0x4a3a2a),
        color(0x6f5e46),
        smoothstep(0.55, 1., &ridge).mul(0.7),
    );
    let gr = p.xz().length();
    let slots = smoothstep(0.35, 0.5, gr.mul(11.).fract());
    let grate = mix(color(0x121110), color(0x3a3835), &slots);
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_leaf.select(&leaf, is_grate.select(&grate, &bark)));
    material.roughness_node = Some(is_grate.select(
        float(0.7),
        is_leaf.select(sparkle.mul(0.15).add(0.8), ridge.mul(0.12).add(0.82)),
    ));
    material.metalness_node = Some(is_grate.select(float(0.4), float(0.)));
    let grazing_fade = smoothstep(
        0.08,
        0.35,
        normal_view().dot(position_view_direction()).abs(),
    );
    let detail_height = is_leaf
        .select(tufts.mul(0.07), is_grate.select(float(0.), ridge.mul(0.02)))
        .mul(&grazing_fade);
    material.normal_node = Some(bump(detail_height));
    let is_leaf_vertex = attribute("partId", Type::F32).equal(1.);
    let phase = instance_index().to_float().mul(1.7);
    let height_gate = smoothstep(2., 5., p.y());
    let lean = vec3_join(vec![
        time().mul(0.8).add(&phase).sin().mul(0.05),
        float(0.),
        time().mul(0.61).add(phase.mul(1.3)).sin().mul(0.04),
    ]);
    let flutter = time()
        .mul(3.1)
        .add(p.y().mul(2.4))
        .add(p.x().mul(1.9))
        .sin()
        .mul(0.015);
    let sway = lean
        .add(vec3_join(vec![
            flutter.clone(),
            flutter.negate(),
            float(0.),
        ]))
        .mul(&height_gate);
    material.position_node = Some(position_local().add(is_leaf_vertex.select(&sway, vec3s(0.))));
    material
}
const COAT_COLORS: &[u32] = &[
    0x2b3a52, 0x33332f, 0x8a6a44, 0x5a2f2f, 0x4f5238, 0x6a6a66, 0x222024, 0x7d3f22,
];
const SHIRT_COLORS: &[u32] = &[0xe8e6e0, 0xb8c4d8, 0xcfc8b8, 0x9aa7b8];
const LEG_COLORS: &[u32] = &[0x22242c, 0x35485b, 0x51473d, 0x7c7160, 0x252526];
const SKIN_COLORS: &[u32] = &[0xc68863, 0xa96f4c, 0x8a5535, 0x6b3d24, 0xd9a077];
const HAIR_COLORS: &[u32] = &[0x1a1512, 0x3a2a1a, 0x584022, 0x6e6862, 0x2a2624];
pub fn person() -> MeshStandardNodeMaterial {
    let part_id = part_id();
    let is_skin = part_id.equal(0.);
    let is_head = part_id.equal(1.);
    let is_coat = part_id.equal(2.);
    let is_sleeve = part_id.equal(6.);
    let is_legs = part_id.equal(3.);
    let is_shoes = part_id.equal(4.);
    let is_bag = part_id.equal(5.);
    let is_handle = part_id.equal(7.);
    let seed = attribute("personSeed", Type::F32);
    let lane = |salt: f64| seed.add(salt).mul(12.9898).sin().mul(43758.5453).fract();
    let pick = |colors: &[u32], salt: f64| {
        let index = lane(salt).mul(colors.len() as f64).floor();
        let mut value = color(colors[0]);
        for (i, c) in colors.iter().enumerate().skip(1) {
            value = index.greater_than_equal(i as f64).select(color(*c), value);
        }
        value
    };
    let q = position_geometry().mul(float(1.));
    let texcoord = uv();
    let angle = texcoord.y().mul(std::f64::consts::PI * 2.);
    let face = vec3_join(vec![
        angle.sin().mul(0.09),
        texcoord.x(),
        angle.cos().mul(0.09),
    ]);
    let style = lane(13.);
    let hairline = mix(
        mix(float(1.55), float(1.61), &style),
        mix(float(1.67), float(1.71), &style),
        smoothstep(-0.025, 0.07, face.z()),
    )
    .add(face.x().mul(style.sub(0.5)).mul(0.35));
    let hair = smoothstep(hairline.sub(0.003), hairline.add(0.003), face.y());
    let forward = smoothstep(0.045, 0.075, face.z());
    let eye_width = smoothstep(0.013, 0.006, face.x().abs().sub(0.036).abs());
    let eyes = eye_width
        .mul(smoothstep(0.005, 0.0015, face.y().sub(1.651).abs()))
        .mul(&forward);
    let brows = eye_width
        .mul(smoothstep(0.0035, 0.001, face.y().sub(1.665).abs()))
        .mul(&forward);
    let mouth = smoothstep(0.03, 0.016, face.x().abs())
        .mul(smoothstep(0.004, 0.001, face.y().sub(1.58).abs()))
        .mul(&forward);
    let skin = pick(SKIN_COLORS, 17.);
    let head = mix(
        skin.mul(
            eyes.mul(0.65)
                .add(brows.mul(0.35))
                .add(mouth.mul(0.25))
                .one_minus(),
        ),
        pick(HAIR_COLORS, 3.),
        &hair,
    );
    let jacket = lane(89.).greater_than(0.42);
    let coat = pick(COAT_COLORS, 29.);
    let shirt = pick(SHIRT_COLORS, 71.);
    let front = smoothstep(0.03, 0.07, q.z());
    let opening = q.y().sub(1.33).mul(0.42);
    let shirtv = smoothstep(1.33, 1.35, q.y())
        .mul(smoothstep(1.5, 1.48, q.y()))
        .mul(smoothstep(0.004, 0., q.x().abs().sub(&opening)))
        .mul(&front);
    let lapel = smoothstep(0.025, 0.009, q.x().abs().sub(&opening).abs())
        .mul(shirtv.one_minus())
        .mul(smoothstep(1.32, 1.37, q.y()))
        .mul(&front);
    let zipper = smoothstep(0.008, 0.003, q.x().abs()).mul(&front);
    let hem = smoothstep(1.065, 1.035, q.y());
    let collar = smoothstep(1.455, 1.48, q.y());
    let tailored = mix(
        coat.mul(lapel.mul(0.25).add(zipper.mul(0.35)).one_minus()),
        &shirt,
        &shirtv,
    );
    let casual = coat.mul(hem.max(&collar).mul(0.18).add(zipper.mul(0.3)).one_minus());
    let cuff = smoothstep(0.94, 0.985, texcoord.x());
    let sleeve = mix(&coat, jacket.select(&shirt, coat.mul(0.75)), &cuff);
    let sneaker = lane(5.).greater_than(0.4);
    let leather = mix(color(0x201e1c), color(0x4a3524), lane(23.));
    let upper = sneaker.select(
        mix(color(0x252b32), color(0xc8c3b8), lane(31.).step(0.55)),
        &leather,
    );
    let sole = smoothstep(-0.064, -0.074, texcoord.x());
    let lace_coord = texcoord.y().mul(110.);
    let laces = smoothstep(0.68, 0.78, lace_coord.fract())
        .mul(fwidth(&lace_coord).one_minus().saturate())
        .mul(smoothstep(-0.015, 0.005, texcoord.x()))
        .mul(smoothstep(-0.01, 0.015, texcoord.y()));
    let shoe = mix(
        mix(
            &upper,
            sneaker.select(color(0xd5d1c8), color(0x191816)),
            &sole,
        ),
        color(0xaba89f),
        laces.mul(0.45),
    );
    let bag_edge = texcoord.min(texcoord.one_minus());
    let seam = smoothstep(0.045, 0.02, bag_edge.x().min(bag_edge.y()));
    let flap = smoothstep(0.02, 0.008, texcoord.y().sub(0.72).abs());
    let buckle = smoothstep(0.06, 0.045, texcoord.x().sub(0.5).abs())
        .mul(smoothstep(0.07, 0.05, texcoord.y().sub(0.72).abs()))
        .mul(normal_geometry().x().abs().greater_than(0.8).select(1., 0.));
    let bag = mix(
        color(0x49372a).mul(seam.max(&flap).mul(0.35).one_minus()),
        color(0x8f8878),
        &buckle,
    );
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_skin.select(
        &skin,
        is_head.select(
            &head,
            is_coat.select(
                jacket.select(&tailored, &casual),
                is_sleeve.select(
                    &sleeve,
                    is_legs.select(
                        pick(LEG_COLORS, 47.),
                        is_shoes.select(&shoe, is_bag.select(&bag, color(0x30261f))),
                    ),
                ),
            ),
        ),
    ));
    material.roughness_node = Some(is_skin.select(
        float(0.6),
        is_head.select(
            mix(float(0.6), float(0.85), &hair),
            is_bag.or(&is_handle).select(float(0.55), float(0.85)),
        ),
    ));
    material
}

pub fn car(suv: bool) -> MeshStandardNodeMaterial {
    let paint = attribute("paintColor", Type::Vec3);
    let (axle, radius, lamps, belt, end) = if suv {
        (
            float(1.40),
            float(0.39),
            vec2(0.91, 0.94),
            float(1.15),
            -1.16 - 0.08,
        )
    } else {
        (
            float(1.38),
            float(0.35),
            vec2(0.71, 0.76),
            float(0.99),
            -1.15 + 0.1,
        )
    };
    let seams = vec3(0.78 - 0.04, -0.30, end);
    let handles = vec2(-0.30 + 0.17, end + 0.17);
    let rounded_rect = |point: three_rs::nodes::NodeRef, size: three_rs::nodes::NodeRef, r: f64| {
        let q = point.abs().sub(size).add(r);
        let d = q.max(0.).length().add(q.x().max(q.y()).min(0.)).sub(r);
        let edge = fwidth(&d).max(0.001);
        smoothstep(&edge, edge.negate(), d)
    };
    let part_id = part_id();
    let is_window = part_id.equal(1.);
    let is_tyre = part_id.equal(2.);
    let is_alloy = part_id.equal(3.);
    let is_trim = part_id.equal(4.);
    let is_mirror = part_id.equal(5.);
    let is_sign = part_id.equal(6.);
    let p = position_geometry();
    let side = normal_geometry().x().abs().greater_than(0.5);
    let pane_uv = uv().sub(0.5);
    let mut glass = rounded_rect(
        pane_uv.clone(),
        vec2_join(vec![float(0.455), float(0.405)]),
        0.035,
    );
    let mut seal = rounded_rect(pane_uv, vec2_join(vec![float(0.47), float(0.43)]), 0.045);
    for pillar in [-0.30, if suv { -1.16 } else { 9. }] {
        let distance = p.z().sub(pillar).abs();
        glass = glass.mul(side.select(smoothstep(0.043, 0.053, &distance), 1.));
        seal = seal.mul(side.select(smoothstep(0.026, 0.035, &distance), 1.));
    }
    let window_color = mix(mix(&paint, color(0x13191c), &seal), color(0x1d2b35), &glass);
    let mirror_glass = is_mirror.and(normal_geometry().z().less_than(-0.5));
    let glazing = is_window.select(&glass, mirror_glass.select(1., 0.));
    let wheel = vec2_join(vec![p.z().abs().sub(&axle), p.y().sub(&radius)]);
    let wheel_distance = wheel.length();
    let flank = smoothstep(0.65, 0.85, p.x().abs());
    let arch_shade = smoothstep(radius.add(0.025), radius.add(0.095), &wheel_distance);
    let shading = mix(float(1.), arch_shade.mul(0.28).add(0.72), &flank)
        .mul(smoothstep(0.25, 0.65, p.y()).mul(0.3).add(0.7));
    let mut seam = float(0.);
    for z in [seams.x(), seams.y(), seams.z()] {
        seam = seam.max(smoothstep(0.012, 0.004, p.z().sub(&z).abs()));
    }
    for z in [handles.x(), handles.y()] {
        seam = seam.max(rounded_rect(
            vec2_join(vec![p.z().sub(&z), p.y().sub(belt.sub(0.1))]),
            vec2_join(vec![float(0.06), float(0.011)]),
            0.006,
        ));
    }
    seam = seam
        .mul(&flank)
        .mul(smoothstep(0.36, 0.43, p.y()))
        .mul(smoothstep(&belt, belt.sub(0.025), p.y()));
    let mut body_color = paint.mul(&shading).mul(seam.mul(0.5).one_minus());
    let front = part_id.equal(7.);
    let rear = part_id.equal(8.);
    let end = front.or(&rear);
    let lamp_y = front.select(lamps.x(), lamps.y());
    let light = rounded_rect(
        vec2_join(vec![p.x().abs().sub(0.61), p.y().sub(&lamp_y)]),
        vec2_join(vec![float(0.19), float(0.055)]),
        0.018,
    )
    .mul(end.select(1., 0.));
    let grille = rounded_rect(
        vec2_join(vec![p.x(), p.y().sub(lamps.x().sub(0.025))]),
        vec2_join(vec![float(0.3), float(0.075)]),
        0.025,
    )
    .mul(front.select(1., 0.));
    let intake = rounded_rect(
        vec2_join(vec![p.x(), p.y().sub(lamp_y.sub(0.29))]),
        vec2_join(vec![float(0.66), float(0.045)]),
        0.03,
    )
    .mul(end.select(1., 0.));
    let plate_y = front.select(lamps.x().sub(0.2), lamps.y().sub(0.17));
    let plate = rounded_rect(
        vec2_join(vec![p.x(), p.y().sub(&plate_y)]),
        vec2_join(vec![float(0.155), float(0.055)]),
        0.008,
    )
    .mul(end.select(1., 0.));
    let slats = p.y().mul(65.).fract().step(0.5).mul(0.35).add(0.65);
    body_color = mix(
        &body_color,
        color(0x161a1c).mul(&slats),
        grille.max(&intake),
    );
    body_color = mix(&body_color, color(0xd8d9d3), &plate);
    body_color = mix(
        &body_color,
        front.select(color(0xd1e4eb), color(0x7b1015)),
        &light,
    );
    let spoke_angle = wheel.y().atan2(wheel.x()).mul(5. / std::f64::consts::TAU);
    let spokes = smoothstep(0.62, 0.42, spoke_angle.fract().sub(0.5).abs().mul(2.));
    let rim = smoothstep(radius.mul(0.53), radius.mul(0.59), &wheel_distance);
    let hub = smoothstep(0.06, 0.035, &wheel_distance);
    let alloy = mix(color(0x171b20), color(0xafb6ba), spokes.max(&rim).max(&hub));
    let tyre = color(0x18191b).mul(
        smoothstep(radius.mul(0.85), radius.mul(0.94), &wheel_distance)
            .mul(0.2)
            .add(0.8),
    );
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    material.color_node = Some(is_tyre.select(
        &tyre,
        is_alloy.select(
            &alloy,
            is_trim.select(
                color(0x202326),
                is_sign.select(
                    color(0xffd66a),
                    is_window.select(
                        &window_color,
                        mirror_glass.select(color(0x70808a), &body_color),
                    ),
                ),
            ),
        ),
    ));
    material.roughness_node = Some(
        is_tyre
            .or(&is_trim)
            .select(float(0.85), mix(float(0.32), float(0.055), &glazing)),
    );
    material.metalness_node = Some(
        is_alloy.select(
            float(0.8),
            is_tyre
                .or(&is_trim)
                .or(&is_sign)
                .select(float(0.), mix(float(0.25), float(0.85), &glazing)),
        ),
    );
    material.emissive_node = Some(
        front
            .select(color(0xd9efff).mul(4.), color(0xf00008).mul(1.5))
            .mul(&light)
            .add(is_sign.select(color(0xffd77b).mul(2.), color(0x000000))),
    );
    material
}
