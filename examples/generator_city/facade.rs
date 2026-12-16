//! Facade shading shared by the single building and generated streets.
//! Flat room centres keep the interior random seed identical across a pane.
use three_rs::nodes::materialx::mx_fractal_noise_float;
use three_rs::nodes::tsl::{
    attribute, call, call_wgsl, camera_position, color, dpdx, dpdy, float, fwidth, hash, length,
    mix, mod_, model_world_matrix_inverse, normal_local, normal_view, normal_world_geometry,
    position_local, position_view, position_world, shader_fn, sign, smoothstep, to_const,
    to_varying, to_varying_with_interpolation, uv, vec3, vec3_join, vec4_join, wgsl_fn,
    Interpolation,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{Color, MeshStandardNodeMaterial};

fn bind(node: NodeRef) -> NodeRef {
    to_const(None, node)
}

pub fn bump(height: NodeRef) -> NodeRef {
    let height = bind(height);
    let dx = bind(dpdx(position_view()));
    let r1 = bind(dpdy(position_view()).cross(normal_view()));
    let r2 = normal_view().cross(&dx);
    let det = bind(dx.dot(&r1));
    let gradient = sign(&det).mul(dpdx(&height).mul(r1).add(dpdy(height).mul(r2)));
    det.abs().mul(normal_view()).sub(gradient).normalize()
}

fn key(x: NodeRef, y: NodeRef, offset: f64) -> NodeRef {
    x.add(offset)
        .to_uint()
        .mul(73856093u32)
        .bit_xor(y.add(offset).to_uint().mul(19349663u32))
}

fn value_noise(p: &NodeRef) -> NodeRef {
    let i = bind(p.floor());
    let f = bind(p.fract());
    let u = bind(f.mul(&f).mul(f.mul(-2.).add(3.)));
    let corner = |x, y, z| {
        let c = bind(i.add(vec3(x, y, z)));
        hash(key(c.x(), c.y(), 1048576.).bit_xor(c.z().add(1048576.).to_uint().mul(83492791u32)))
    };
    let row = |y, z| mix(corner(0., y, z), corner(1., y, z), u.x());
    let plane = |z| mix(row(0., z), row(1., z), u.y());
    mix(plane(0.), plane(1.), u.z()).mul(2.).sub(1.)
}

fn mortar(coord: &NodeRef, derivative: NodeRef, width: f64) -> (NodeRef, NodeRef) {
    let delta = bind(derivative.clamp(1e-6, 0.5));
    let dist = bind(float(0.5).sub(coord.fract().sub(0.5).abs()));
    let draw = bind(delta.max(width));
    let line =
        smoothstep(draw.add(&delta), draw.sub(delta), &dist).mul(float(width).div(draw).min(1.));
    (line, dist)
}

pub fn material(base: NodeRef) -> MeshStandardNodeMaterial {
    let noise = shader_fn(
        Some("valueNoise"),
        vec![("p", Type::Vec3)],
        Type::F32,
        |args| value_noise(&args[0]),
    );
    let value = |p| call(&noise, vec![p]);
    let fractal = |p: NodeRef, octaves| {
        let mut total = value(p.clone());
        for i in 1..octaves {
            let freq = 2_f64.powi(i);
            total = total.add(value(p.mul(freq)).mul(1. / freq));
        }
        total
    };
    let mx = |p| mx_fractal_noise_float(p, 2, 2., 0.5, 1.);
    let world = position_world();
    let local = position_local();
    let normal = normal_world_geometry();
    let n = normal.abs();
    let tone = to_varying(None, mx(world.mul(0.03))).mul(0.18);
    let mottle = value(world.mul(0.7)).mul(0.06);
    let streak = mx(world.mul(vec3(1.5, 0.04, 1.5)));
    let dirt = smoothstep(-0.1, 0.45, streak)
        .mul(smoothstep(210., 0., world.y()))
        .mul(0.6);
    let across = local.x().mul(normal.z()).sub(local.z().mul(normal.x()));
    let row = bind(local.y().div(0.3));
    let col = bind(across.div(0.6).add(mod_(row.floor(), 2.).mul(0.5)));
    let du = n
        .z()
        .mul(fwidth(world.x()))
        .add(n.x().mul(fwidth(world.z())))
        .div(0.6);
    let (line_u, dist_u) = mortar(&col, du, 0.010 / (2. * 0.6));
    let (line_v, dist_v) = mortar(&row, fwidth(&row), 0.010 / (2. * 0.3));
    let wall = bind(smoothstep(0.7, 0.45, n.y()));
    let joint = bind(line_u.max(line_v).mul(&wall));
    let brick = bind(key(row.floor(), col.floor(), 65536.));
    let tint = float(1.)
        .add(&tone)
        .add(mottle)
        .add(hash(&brick).sub(0.5).mul(0.14));
    let shift = bind(hash(brick.add(1u32)).sub(0.5).mul(0.14));
    let shift = vec3_join(vec![shift.add(1.), float(1.), shift.one_minus()]);
    let texel = bind(length(fwidth(&world)));
    let bevel = bind(texel.mul(1.5).max(0.008));
    let face = smoothstep(0., &bevel, dist_u.mul(0.6))
        .mul(smoothstep(0., bevel, dist_v.mul(0.3)))
        .mul(&wall);
    let rough = value(world.mul(0.5))
        .mul(0.08)
        .add(0.82)
        .add(joint.mul(0.12));
    let flat = |name, ty| {
        to_varying_with_interpolation(None, attribute(name, ty), Interpolation::FlatEither)
    };
    let part = flat("partId", Type::F32);
    let frame = part.equal(2.);
    let ornament = part.equal(3.);
    let glass = part.equal(4.);
    let ac = part.equal(5.);
    let shop = part.equal(6.);
    let store = part.equal(7.);
    let awning = part.equal(8.);
    let glazing = glass.or(&shop);
    let lighten = part.equal(1.).select(0.12, ornament.select(0.2, 0.));
    let tinted = bind(mix(&base, color(0xffffff), lighten).mul(tint).mul(shift));
    let masonry = mix(&tinted, tinted.mul(0.6), joint);
    let roof = wall.one_minus();
    let roof_grime = roof.greater_than(0.).select(
        smoothstep(0., 0.55, fractal(world.mul(0.025), 3)).mul(0.22),
        0.,
    );
    let stone = mix(masonry, color(0x4a4236), mix(dirt, roof_grime, roof));

    let interior = wgsl_fn(include_str!("interior.wgsl"), vec![]);
    let camera = model_world_matrix_inverse()
        .mul(vec4_join(vec![camera_position(), float(1.)]))
        .xyz();
    let room = bind(call_wgsl(
        &interior,
        vec![
            ("part", part),
            ("center", flat("roomCenter", Type::Vec3)),
            ("size", attribute("roomSize", Type::Vec2)),
            ("position", local),
            ("normal", normal_local()),
            ("camera", camera),
        ],
    ));
    let dust = smoothstep(-0.15, 0.5, mx(world.mul(vec3(1.3, 0.06, 1.3)))).mul(0.45);
    let pooled = smoothstep(0.32, 0., uv().y()).mul(0.4);
    let grime = bind(dust.add(0.64).add(&pooled).clamp(0., 0.95));
    let dirty = mix(
        color(0x13161a),
        color(0x232b31),
        fractal(world.mul(0.3), 2).mul(0.5).add(0.5),
    );
    let glass_rough = pooled.mul(0.45).add(0.16).add(dust.mul(0.2));
    let ornament_color = mix(&base, color(0xffffff), 0.22).mul(tone.add(1.));

    let vents = smoothstep(0.65, 0.4, n.y()).mul(smoothstep(0.08, 0.015, &texel));
    let dinge = bind(value(world.mul(0.4)).mul(0.5).add(0.5));
    let paint = mix(color(0xf2f1ec), color(0xcfccc2), &dinge).add(value(world.mul(5.)).mul(0.04));
    let grille = bind(
        smoothstep(0.06, 0.14, uv().x())
            .mul(smoothstep(0.94, 0.86, uv().x()))
            .mul(smoothstep(0.12, 0.2, uv().y()))
            .mul(smoothstep(0.96, 0.88, uv().y()))
            .mul(vents),
    );
    let slats = uv().y().mul(6.).fract();
    let body = paint.mul(mix(1., mix(0.82, 1.04, &slats).mul(0.42), &grille));
    let streak = fractal(world.mul(vec3(6., 0.5, 6.)), 3).mul(0.5).add(0.5);
    let wear = smoothstep(0.4, 0., uv().y())
        .mul(streak)
        .mul(dinge.add(0.3));
    let ac_color = mix(body, color(0x6f685a), wear.mul(0.5));
    let ac_relief = grille.mul(slats.mul(0.012).sub(0.01));
    let ac_rough = grille.mul(0.08).add(0.52);

    let tint = shop.select(color(0xccd4cf), color(0xb6c6bf));
    let back = shop.select(color(0x161a1e), dirty);
    let film = shop.select(dust.mul(0.22).add(0.14), &grime);
    let glass_color = mix(room.xyz().mul(tint), back, film);
    let emit = shop.select(2., grime.mul(0.6).one_minus().mul(2.2));
    let store_color = mix(base.mul(0.3), color(0x24201c), 0.5);
    let cell = world.xz().mul(0.2).floor();
    let pick = bind(hash(key(cell.x(), cell.y(), 65536.)).mul(5.));
    let mut fabric = color(0x6a2f2f);
    for (i, c) in [0x244a32, 0x22384f, 0x5a5e58, 0x201f22]
        .into_iter()
        .enumerate()
    {
        fabric = pick.greater_than((i + 1) as f64).select(color(c), fabric);
    }

    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    let cladding = ac.select(ac_color, stone);
    let cladding = frame.select(base.mul(0.55), ornament.select(ornament_color, cladding));
    let cladding = store.select(store_color, awning.select(fabric, cladding));
    material.color_node = Some(glazing.select(glass_color, cladding));
    let surface = ornament.select(0.8, ac.select(ac_rough, rough));
    let surface = store.select(0.6, glass.select(glass_rough, surface));
    material.roughness_node = Some(shop.select(0.14, awning.select(0.85, surface)));
    material.emissive_node = Some(glazing.select(room.xyz().mul(room.w()).mul(emit), color(0)));
    let flat = glazing.or(frame).or(ornament).or(store).or(awning);
    material.normal_node = Some(bump(flat.select(0., ac.select(ac_relief, face.mul(0.003)))));
    material
}
