use three_rs::core::ArrayKind;
use three_rs::loaders::LoaderUtils;
use three_rs::math::math_utils::{self as math, SeededRandom};

// JS unsigned right shift by zero converts the seed to uint32.
fn word(value: f64) -> u32 {
    if value.is_finite() {
        value.trunc().rem_euclid(4294967296.0) as u32
    } else {
        0
    }
}

fn array_kind(kind: f64) -> ArrayKind {
    use ArrayKind::*;
    [F32, U32, U16, U8, U8Clamped, I32, I16, I8][(word(kind) & 7) as usize]
}

pub fn seeded(seed: f64) -> Result<f64, String> {
    Ok(math::seeded_random(Some(word(seed))))
}
pub fn random_integer(seed: f64, low: f64, high: f64) -> Result<f64, String> {
    Ok(math::rand_int(low, high, || {
        SeededRandom::new(word(seed)).draw()
    }))
}
pub fn random_float(seed: f64, low: f64, high: f64) -> Result<f64, String> {
    Ok(math::rand_float(low, high, || {
        SeededRandom::new(word(seed)).draw()
    }))
}
pub fn random_spread(seed: f64, range: f64) -> Result<f64, String> {
    Ok(math::rand_float_spread(range, || {
        SeededRandom::new(word(seed)).draw()
    }))
}
pub fn uuid(seed: f64) -> Result<String, String> {
    let mut stream = SeededRandom::new(word(seed));
    Ok(math::generate_uuid_with(|| stream.draw()))
}
pub fn normalized(kind: f64, value: f64) -> Result<f64, String> {
    Ok(math::normalize(value, array_kind(kind)))
}
pub fn denormalized(kind: f64, value: f64) -> Result<f64, String> {
    Ok(math::denormalize(value, array_kind(kind)))
}
pub fn url_base(url: String) -> Result<String, String> {
    Ok(LoaderUtils::extract_url_base(&url).into())
}
pub fn resolve_path(url: String, base: String) -> Result<String, String> {
    Ok(LoaderUtils::resolve_url(&url, &base))
}

pub fn lod_sweep(first: f64, second: f64, zoom: f64) -> Result<String, String> {
    use three_rs::core::ObjectRef;
    use three_rs::objects::{Group, Lod};
    use three_rs::PerspectiveCamera;
    let lod = Lod::new();
    for (distance, hysteresis) in [(-25., 0.1), (0., 0.), (10., 0.2)] {
        lod.add_level(&Group::new(), distance, hysteresis);
    }
    let mut camera = PerspectiveCamera::new(45., 1., 0.1, 100.);
    camera.zoom = zoom;
    let mut trace = Vec::new();
    for z in [first, second] {
        camera.node.borrow_mut().position.z = z;
        camera.update_matrix_world();
        lod.update(&camera);
        let selected = lod.get_object_for_distance(z.abs()).unwrap();
        let levels = lod.levels();
        let index = levels
            .iter()
            .position(|l| ObjectRef::ptr_eq(&l.object, &selected))
            .unwrap();
        let flags: String = levels
            .iter()
            .map(|l| if l.object.borrow().visible { '1' } else { '0' })
            .collect();
        trace.push(format!("{}/{flags}/{index}", lod.get_current_level()));
    }
    Ok(trace.join(","))
}

pub fn texture_bytes(width: f64, height: f64, kind: f64) -> Result<f64, String> {
    let formats = [1023, 33776, 33779, 35841, 37809, 37814, 37820, 37821];
    three_rs::extras::texture_utils::get_byte_length(
        word(width) & 65535,
        word(height) & 65535,
        formats[(word(kind) & 7) as usize],
        1009,
    )
    .map_err(|e| e.to_string())
}

pub fn crease(height: f64, gap: f64, threshold: f64) -> Result<String, String> {
    use three_rs::core::BufferGeometry;
    use three_rs::geometries::{edges_geometry, wireframe_geometry};
    use three_rs::math::Vector3;
    let mut source = BufferGeometry::new();
    source.set_from_points(&[
        Vector3::ZERO,
        Vector3::new(1., 0., 0.),
        Vector3::new(0., 1., 0.),
        Vector3::new(1., gap, 0.),
        Vector3::new(0., gap, 0.),
        Vector3::new(0., -1., height),
    ]);
    fn words(geometry: BufferGeometry) -> String {
        let p = geometry.position().unwrap();
        (0..p.count() * 3)
            .map(|i| {
                let x = p.get_component(i / 3, i % 3) as f32;
                x.to_bits().to_string()
            })
            .collect::<Vec<_>>()
            .join(",")
    }
    Ok(format!(
        "{}/{}",
        words(edges_geometry(&source, threshold)),
        words(wireframe_geometry(&source))
    ))
}

pub fn sandbox_rgba(hex: f64) -> Result<String, String> {
    let color = three_rs::math::Color::from_hex(word(hex));
    let byte = |v: f64| (v * 255.0).floor() as u8;
    Ok(format!(
        "{},{},{},255",
        byte(color.r),
        byte(color.g),
        byte(color.b)
    ))
}

pub fn bitonic_trace(size: f64, group: f64) -> Result<String, String> {
    use three_rs::addons::bitonic_sort::{plan, Dispatch::*};
    let plan =
        plan(2 << (word(size) % 15), 1 << (word(group) & 7)).ok_or("invalid bitonic plan")?;
    let mut trace = format!(
        "{},{},{},{}",
        plan.dispatch_size, plan.workgroup_size, plan.swap_op_count, plan.step_count
    );
    for dispatch in plan.dispatches {
        trace.push(',');
        trace.push_str(match dispatch {
            SwapLocal => "swap",
            FlipGlobal {
                from_temp: false, ..
            } => "flipData",
            FlipGlobal {
                from_temp: true, ..
            } => "flipTemp",
            DisperseGlobal {
                from_temp: false, ..
            } => "disperseData",
            DisperseGlobal {
                from_temp: true, ..
            } => "disperseTemp",
            DisperseLocal { from_temp: false } => "localData",
            DisperseLocal { from_temp: true } => "localTemp",
            SetAlgo => "next",
            Align => "align",
            Reset => "reset",
        });
    }
    Ok(trace)
}

pub fn varying_pair(first: f64, second: f64) -> Result<String, String> {
    use three_rs::nodes::builder::{MaterialFlow, NodeBuilder};
    use three_rs::nodes::node::Type;
    use three_rs::nodes::tsl::{
        attribute, to_varying_with_interpolation, vec4, vec4_join, Interpolation,
    };
    let varying = |name, attr, index| {
        let mode = match word(index) % 5 {
            0 => Interpolation::Default,
            1 => Interpolation::PerspectiveCentroid,
            2 => Interpolation::PerspectiveSample,
            3 => Interpolation::FlatFirst,
            _ => Interpolation::FlatEither,
        };
        to_varying_with_interpolation(Some(name), attribute(attr, Type::Vec2), mode)
    };
    let output = vec4_join(vec![
        varying("uvA", "uv", first),
        varying("uvB", "uv1", second),
    ]);
    let flow = MaterialFlow::new(output, vec4(0., 0., 0., 1.));
    let program = NodeBuilder::new().build(&flow);
    let (_, signature) = program
        .fragment_wgsl
        .split_once("fn main(")
        .ok_or("missing fragment entry")?;
    let (params, _) = signature
        .split_once(") ->")
        .ok_or("missing return declaration")?;
    Ok(params.split_whitespace().collect())
}

pub fn compute_dispatch(count: f64, shape: f64, limit: f64) -> Result<String, String> {
    let groups = [[64, 1, 1], [8, 8, 1], [4, 4, 4], [3, 5, 7], [16, 16, 1]];
    let [x, y, z] = three_rs::nodes::compute_dispatch(
        word(count) & 0x7fff_ffff,
        groups[word(shape) as usize % groups.len()],
        if limit == 131072.0 { 131072 } else { 65535 },
    );
    Ok(format!("{x},{y},{z}"))
}
