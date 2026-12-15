// Shared dependencies of the two RectAreaLight pages.
use std::rc::Rc;

use three_rs::extras::to_half_float;
use three_rs::loaders::{FileData, FileLoader};
use three_rs::materials::Side;
use three_rs::{
    BufferGeometry, Color, Line, LineBasicNodeMaterial, Mesh, MeshBasicNodeMaterial, MinFilter,
    ObjectRef, Renderer, Texture, Vector3,
};

/// Read the two 64² RGBA tables from the pinned RectAreaLightTexturesLib.
/// Only the decimal literals are parsed. No script is evaluated, and the data
/// goes through FileLoader so native and web read the very same asset.
pub fn textures(renderer: &Renderer) -> [Texture; 2] {
    let path =
        three_rs::testing::three_js_dir().join("examples/jsm/lights/RectAreaLightTexturesLib.js");
    let source = FileLoader::default()
        .load(path)
        .expect("RectAreaLightTexturesLib.js");
    let FileData::Text(source) = source.as_ref() else {
        panic!("expected RectAreaLightTexturesLib.js as text");
    };
    let filterable = renderer
        .features()
        .contains(wgpu::Features::FLOAT32_FILTERABLE);
    ["const LTC_MAT_1 = [", "const LTC_MAT_2 = ["].map(|name| {
        let (_, tail) = source.split_once(name).expect("LTC table declaration");
        let (body, _) = tail.split_once(']').expect("LTC table end");
        let values: Vec<_> = body
            .split(',')
            .map(|value| {
                let s = value.trim();
                let n = if let Some(abs) = s.strip_prefix('-') {
                    -abs.trim().parse::<f64>().expect("negative LTC value")
                } else {
                    s.parse::<f64>().expect("LTC value")
                };
                assert!(n.is_finite(), "non-finite LTC value");
                n
            })
            .collect();
        assert_eq!(values.len(), 64 * 64 * 4);
        let map = if filterable {
            let pixels: Vec<_> = values.into_iter().map(|v| v as f32).collect();
            Texture::data_rgba32float(64, 64, &pixels)
        } else {
            let pixels: Vec<_> = values.into_iter().map(to_half_float).collect();
            Texture::data_rgba16float(64, 64, &pixels)
        };
        map.set_min_filter(MinFilter::Nearest);
        map
    })
}

/// RectAreaLightHelper's five-vertex outline and back-facing panel. Both
/// pages keep their lights at unit scale, so the helper can be a child.
pub fn add_helper(light: &ObjectRef, color: Color, width: f64, height: f64) {
    let corners = [
        Vector3::new(1., 1., 0.),
        Vector3::new(-1., 1., 0.),
        Vector3::new(-1., -1., 0.),
        Vector3::new(1., -1., 0.),
    ];
    let geometry = |indices: &[usize]| {
        let mut geometry = BufferGeometry::new();
        geometry.set_from_points(&indices.iter().map(|&i| corners[i]).collect::<Vec<_>>());
        Rc::new(geometry)
    };
    let mut line = LineBasicNodeMaterial::line(color);
    line.fog = false;
    let outline = Line::new(geometry(&[0, 1, 2, 3, 0]), line);
    let panel = MeshBasicNodeMaterial {
        color,
        side: Side::Back,
        fog: false,
        ..Default::default()
    };
    outline.add(&Mesh::new(geometry(&[0, 1, 2, 0, 2, 3]), panel));
    outline
        .borrow_mut()
        .scale
        .set(width * 0.5, height * 0.5, 1.);
    light.add(&outline);
}
