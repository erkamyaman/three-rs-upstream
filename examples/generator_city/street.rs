//! Block palette, lane paint, crosswalks, kerbs and scored concrete panels.
use super::{facade::bump, layout::*, skyscraper::PALETTE};
use three_rs::extras::Shape;
use three_rs::geometries::{extrude_geometry, ExtrudeGeometryOptions};
use three_rs::nodes::materialx::{mx_fractal_noise_float, mx_noise_float};
use three_rs::nodes::tsl::{
    block, camera_position, color, distance, float, fwidth, hash, if_then, mix, mod_,
    normal_world_geometry, position_world, smoothstep, step, to_const, to_var,
};
use three_rs::nodes::NodeRef;
use three_rs::{BufferGeometry, Color, MeshStandardNodeMaterial};

pub fn building_color(seed: u32) -> NodeRef {
    let p = position_world();
    let cell = |coord: NodeRef, city: f64, width: f64, lot: f64, n: f64| {
        let local = coord.add(city / 2.);
        let period = width + STREET;
        let block = local.div(period).floor();
        let index = local
            .sub(block.mul(period))
            .sub(WALK)
            .div(lot)
            .floor()
            .clamp(0., n - 1.);
        block.mul(n).add(index).add(4096.).to_uint()
    };
    let x = cell(p.x(), CITY_W, BLOCK_W, LOT_X, 3.);
    let z = cell(p.z(), CITY_D, BLOCK_D, LOT_Z, 2.);
    let key = to_const(
        None,
        x.mul(73856093u32)
            .bit_xor(z.mul(19349663u32))
            .bit_xor(seed.wrapping_mul(2654435761)),
    );
    let pick = to_const(None, hash(key.add(230900u32)));
    let mut base = color(PALETTE[0]);
    for (i, hex) in PALETTE.iter().enumerate().skip(1) {
        base = mix(
            base,
            color(*hex),
            step(i as f64 / PALETTE.len() as f64, &pick),
        );
    }
    base.mul(hash(key.add(155260u32)).mul(0.12).add(0.94))
}

fn grid(coord: NodeRef, period: f64, width: f64) -> NodeRef {
    let g = coord.div(period);
    let d = g.fract().sub(0.5).abs().one_minus().sub(0.5);
    let aa = fwidth(g).max(0.0001);
    let w = float(width / period);
    smoothstep(w.add(&aa), w.sub(aa), d)
}
fn line(coord: NodeRef, width: f64) -> NodeRef {
    let aa = fwidth(&coord).max(0.0001);
    let w = float(width);
    smoothstep(w.add(&aa), w.sub(aa), coord.abs())
}
fn noise(scale: f64) -> NodeRef {
    mx_noise_float(position_world().mul(scale), 1., 0.)
}
fn near(fade: &NodeRef, value: NodeRef, default: f64) -> NodeRef {
    let result = to_var(None, float(default));
    block(
        vec![
            result.clone(),
            if_then(fade.greater_than(0.), vec![result.assign(value)]),
        ],
        result,
    )
}
pub fn road() -> MeshStandardNodeMaterial {
    let p = position_world();
    let dist = to_const(None, distance(&p, camera_position()));
    let detail = to_const(None, smoothstep(240., 25., &dist));
    let fade = smoothstep(22., 4., dist);
    let fractal = |scale: f64, octaves| {
        mx_fractal_noise_float(p.mul(scale), octaves, 2., 0.5, 1.)
            .mul(0.5)
            .add(0.5)
    };
    let grit = to_const(None, near(&detail, noise(7.).add(noise(23.)).mul(0.5), 0.));
    let stain = near(&detail, smoothstep(0.5, 0.85, fractal(0.45, 3)), 0.);
    let worn = near(
        &detail,
        smoothstep(0.25, 0.7, fractal(0.7, 3)).mul(0.55).add(0.35),
        1.,
    );
    let micro = near(&fade, noise(45.).mul(0.6).add(noise(80.).mul(0.4)), 0.);
    let base = mix(color(0x24262b), color(0x3b3f46), fractal(0.2, 3));
    let gritty = base.mul(grit.mul(0.22).mul(&detail).add(1.));
    let asphalt = mix(&gritty, gritty.mul(0.5), stain.mul(0.5).mul(&detail));
    let wet = to_const(None, smoothstep(0.6, 0.85, fractal(0.14, 2)));
    let fx = mod_(p.x().add(CITY_W / 2.), BLOCK_W + STREET);
    let fz = mod_(p.z().add(CITY_D / 2.), BLOCK_D + STREET);
    let markings = |across: &NodeRef, along: &NodeRef, block: f64, length: f64, dashes: NodeRef| {
        let span = across.sub(block);
        let axis = step(block, across).mul(step(length, along).one_minus());
        let center = line(span.sub(STREET / 2.), 0.12);
        let divider = line(span.sub(STREET / 4.), 0.1)
            .max(line(span.sub(STREET * 0.75), 0.1))
            .mul(step(dashes.div(7.).fract(), 0.5));
        let near_corner = step(along, 5.).max(step(length - 5., along));
        let zebra = grid(span, 1.2, 0.38).mul(near_corner);
        center.max(divider).max(zebra).mul(axis)
    };
    let paint = to_const(
        None,
        markings(&fx, &fz, BLOCK_W, BLOCK_D, p.z())
            .max(markings(&fz, &fx, BLOCK_D, BLOCK_W, p.x()))
            .mul(&detail)
            .mul(worn),
    );
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    let surface = mix(&asphalt, asphalt.mul(0.6), &wet);
    material.color_node = Some(mix(surface, color(0xd0ccc0), &paint));
    material.roughness_node = Some(mix(float(0.95).sub(paint.mul(0.2)), float(0.32), wet));
    material.normal_node = Some(bump(
        grit.mul(0.003).mul(detail).add(micro.mul(0.0016).mul(fade)),
    ));
    material
}

fn rounded(width: f64, depth: f64, r: f64) -> Shape {
    let w = width / 2.;
    let d = depth / 2.;
    let mut shape = Shape::new();
    shape
        .move_to(-w + r, -d)
        .line_to(w - r, -d)
        .quadratic_curve_to(w, -d, w, -d + r)
        .line_to(w, d - r)
        .quadratic_curve_to(w, d, w - r, d)
        .line_to(-w + r, d)
        .quadratic_curve_to(-w, d, -w, d - r)
        .line_to(-w, -d + r)
        .quadratic_curve_to(-w, -d, -w + r, -d);
    shape
}
pub fn sidewalk(curb: bool) -> BufferGeometry {
    let shape = if curb {
        let mut outer = rounded(BLOCK_W, BLOCK_D, 5.);
        outer
            .holes
            .push(rounded(BLOCK_W - 0.26, BLOCK_D - 0.26, 4.87).path);
        outer
    } else {
        rounded(BLOCK_W - 0.26 + 0.06, BLOCK_D - 0.26 + 0.06, 4.87)
    };
    let mut options = ExtrudeGeometryOptions::default();
    options.depth = if curb { CURB + 0.01 } else { CURB };
    options.bevel_enabled = false;
    options.curve_segments = 6;
    let mut geometry = extrude_geometry(&[shape], &options);
    geometry.rotate_x(-std::f64::consts::FRAC_PI_2);
    geometry
}
pub fn paving(curb: bool) -> MeshStandardNodeMaterial {
    let p = position_world();
    let detail = to_const(None, smoothstep(200., 18., distance(&p, camera_position())));
    let detail_noise = |scale, amp: f64| near(&detail, noise(scale).mul(amp), 0.);
    let tone = noise(if curb { 0.6 } else { 0.5 }).mul(0.5).add(0.5);
    let width = if curb { 0.04 } else { 0.045 };
    let joints = grid(p.x(), 1.5, width)
        .max(grid(p.z(), 1.5, width))
        .mul(&detail);
    let mut m = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
    if curb {
        let stone =
            mix(color(0x46463f), color(0x5c5c54), &tone).add(detail_noise(18., 0.05).mul(&detail));
        let top = smoothstep(0.5, 0.85, normal_world_geometry().y());
        m.color_node = Some(mix(stone.mul(0.7), stone, top).mul(joints.mul(0.4).one_minus()));
        m.roughness_node = Some(float(0.7).add(tone.mul(0.1)));
        m.normal_node = Some(bump(detail_noise(4., 0.002).mul(&detail)));
    } else {
        let panel = p
            .x()
            .div(1.5)
            .floor()
            .mul(127.1)
            .add(p.z().div(1.5).floor().mul(311.7))
            .sin()
            .mul(43758.5453)
            .fract();
        let base =
            mix(color(0x6f6f68), color(0x8c8c82), tone).mul(panel.sub(0.5).mul(0.16).add(1.));
        m.color_node = Some(
            base.add(detail_noise(14., 0.07).mul(&detail))
                .mul(joints.mul(0.45).one_minus()),
        );
        m.roughness_node = Some(float(0.92).sub(panel.mul(0.05)));
        m.normal_node = Some(bump(
            detail_noise(3., 0.003).sub(joints.mul(0.012)).mul(&detail),
        ));
    }
    m
}
