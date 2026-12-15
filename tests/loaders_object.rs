//! Static Mesh ObjectLoader tests and the real three.js lightmap model.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::process::Command;
use three_rs::loaders::{MaterialLoader, ObjectLoader};
use three_rs::textures::{Texture, Wrapping};
use three_rs::{ColorSpace, Error};

fn triangle() -> Value {
    json!({
        "geometries": [{"type":"BufferGeometry","uuid":"geometry","data":{
            "attributes":{"position":{"type":"Float32Array","itemSize":3,"array":[0,0,0,1,0,0,0,1,0]}},
            "index":{"type":"Uint16Array","array":[0,1,2]},
            "groups":[{"start":0,"count":3,"materialIndex":0}]
        }}],
        "materials":[{"uuid":"phong","type":"MeshPhongMaterial","color":0xFF0000}],
        "object":{"type":"Mesh","name":"triangle","geometry":"geometry","material":["phong"],
            "position":[1,2,3],"scale":[2,3,4],"layers":4}
    })
}

#[test]
fn mesh_material_arrays_and_single_materials() {
    let mut json = triangle();
    let loader = ObjectLoader::new();
    let node = loader.parse(&json, ".").unwrap();
    let obj = node.borrow();
    assert_eq!(obj.name, "triangle");
    assert_eq!(obj.layers.mask, 4);
    assert_eq!(obj.position.to_array(), [1., 2., 3.]);
    assert_eq!(obj.scale.to_array(), [2., 3., 4.]);
    let mesh = obj.mesh().unwrap();
    assert!(mesh.material.is_none());
    assert_eq!(mesh.materials[0].color.get_hex(ColorSpace::Srgb), 0xff0000);
    assert_eq!(mesh.geometry.groups[0].count, 3);

    json["object"]["material"] = json!("phong");
    json["object"]["matrix"] = json!([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 4, 5, 6, 1]);
    let node = loader.parse(&json, ".").unwrap();
    let obj = node.borrow();
    assert!(obj.mesh().unwrap().material.is_some());
    assert_eq!(obj.position.to_array(), [4., 5., 6.]);
}

#[test]
fn reject_dangling_references_and_unsafe_ranges_before_a_draw() {
    for (pointer, value) in [
        ("/object/geometry", json!("missing")),
        ("/object/material", json!(["missing"])),
        ("/object/type", json!("Scene")),
        ("/object/scale", json!([1, 2])),
        ("/geometries/0/data/index/array", json!([0, 1, 3])),
        ("/geometries/0/data/index/array", json!([0, 1, 65536])),
        ("/geometries/0/data/attributes/position/itemSize", json!(0)),
        ("/geometries/0/data/groups/0/count", json!(4)),
        ("/geometries/0/data/groups/0/materialIndex", json!(1)),
        ("/materials/0/type", json!("ShaderMaterial")),
    ] {
        let mut json = triangle();
        *json.pointer_mut(pointer).unwrap() = value;
        assert!(
            matches!(
                ObjectLoader::new().parse(&json, "."),
                Err(Error::Object { .. })
            ),
            "{pointer}"
        );
    }
    let mut json = triangle();
    json["materials"] = json!([json["materials"][0], json["materials"][0]]);
    assert!(matches!(
        ObjectLoader::new().parse(&json, "."),
        Err(Error::Object { .. })
    ));
    for url in [
        "../outside.png",
        "/tmp/outside.png",
        "https://example.org/map.jpg",
        "C:\\other.png",
    ] {
        let mut json = triangle();
        json["images"] = json!([{"uuid":"image","url":url}]);
        three_rs::io::start_recording();
        assert!(matches!(
            ObjectLoader::new().parse(&json, "."),
            Err(Error::Object { .. })
        ));
        assert!(three_rs::io::stop_recording().is_empty());
    }
}

#[test]
fn material_texture_handles_are_shared_and_missing_maps_are_errors() {
    let loader = MaterialLoader::new();
    let row = json!({
        "type":"MeshPhongMaterial", "bumpMap":"tex", "specularMap":"tex",
        "displacementMap":"tex", "displacementScale":2.5, "displacementBias":-0.25
    });
    let mut maps = HashMap::new();
    assert!(matches!(
        loader.parse(&row, &maps),
        Err(Error::Object { .. })
    ));
    maps.insert("tex".to_owned(), Texture::new(1, 1, Some(vec![255; 4])));
    let mat = loader.parse(&row, &maps).unwrap();
    assert_eq!(mat.specular_map.unwrap().id(), maps["tex"].id());
    assert_eq!(mat.bump_map.unwrap().id(), maps["tex"].id());
    assert_eq!(mat.displacement_map.unwrap().id(), maps["tex"].id());
    assert_eq!(mat.displacement_scale, 2.5);
    assert_eq!(mat.displacement_bias, -0.25);
}

fn wrap(w: Wrapping) -> u32 {
    match w {
        Wrapping::Repeat => 1000,
        Wrapping::ClampToEdge => 1001,
        Wrapping::MirroredRepeat => 1002,
    }
}

// JSON.stringify writes whole-valued floats as integers.
fn num(n: f64) -> Value {
    if n.fract() == 0. {
        json!(n as i64)
    } else {
        json!(n)
    }
}

#[test]
fn lightmap_matches_pinned_object_loader_including_every_attribute_bit() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("src/loaders/ObjectLoader.js").exists() {
        assert!(std::env::var_os("CI").is_none(), "missing THREE_JS_DIR");
        eprintln!("no three.js source, skipping live model oracle");
        return;
    }
    let path = three.join("examples/models/json/lightmap/lightmap.json");
    three_rs::io::start_recording();
    let node = ObjectLoader::new().load(&path).unwrap();
    let paths = three_rs::io::stop_recording();
    assert_eq!(paths.len(), 4, "one model and three distinct image files");
    let run = Command::new("node")
        .arg("tools/object_loader_reference.mjs")
        .arg(&three)
        .output();
    let output = match run {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            eprintln!("no Node, skipping live model oracle");
            return;
        }
        other => other.unwrap(),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected: Value = serde_json::from_slice(&output.stdout).unwrap();
    let obj = node.borrow();
    let mesh = obj.mesh().unwrap();
    assert_eq!(json!(obj.matrix.to_array().map(num)), expected["matrix"]);
    assert_eq!(json!(obj.layers.mask), expected["layers"]);
    let groups: Vec<_> = mesh
        .geometry
        .groups
        .iter()
        .map(|g| [g.start, g.count, g.material_index])
        .collect();
    assert_eq!(json!(groups), expected["groups"]);
    for (name, reference) in expected["attributes"].as_object().unwrap() {
        let attr = mesh.geometry.get_attribute(name).unwrap();
        let mut bits = Vec::new();
        for i in 0..attr.count() {
            for j in 0..attr.item_size {
                bits.push((attr.get_component(i, j) as f32).to_bits());
            }
        }
        assert_eq!(
            json!([attr.item_size, bits]),
            *reference,
            "attribute {name}"
        );
    }
    let mut ids = HashMap::new();
    let mut texture = |map: &Texture| {
        let count = ids.len();
        let id = *ids.entry(map.id()).or_insert(count);
        let t = map.borrow();
        json!([
            id,
            t.channel,
            num(t.repeat.x),
            num(t.repeat.y),
            wrap(t.wrap_s),
            wrap(t.wrap_t),
            t.anisotropy,
            t.flip_y
        ])
    };
    let materials: Vec<_> = mesh
        .materials
        .iter()
        .map(|m| {
            json!([
                m.color.get_hex(ColorSpace::Srgb),
                m.specular.get_hex(ColorSpace::Srgb),
                m.emissive.get_hex(ColorSpace::Srgb),
                num(m.shininess),
                num(m.bump_scale),
                num(m.light_map_intensity),
                texture(m.light_map.as_ref().unwrap()),
                texture(m.bump_map.as_ref().unwrap()),
                texture(m.specular_map.as_ref().unwrap())
            ])
        })
        .collect();
    assert_eq!(json!(materials), expected["materials"]);
}

#[test]
fn unported_uv_channels_return_errors_before_texture_setup() {
    let mut json = triangle();
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("object-uv-test.png");
    three_rs::testing::write_png(path.to_str().unwrap(), 1, 1, &[255; 4]);
    json["images"] = json!([{"uuid":"image","url":"object-uv-test.png"}]);
    json["textures"] = json!([{"uuid":"map","image":"image","channel":2}]);
    assert!(
        matches!(ObjectLoader::new().parse(&json,dir), Err(Error::Object { reason }) if reason.contains("channel"))
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn rotation_order_survives_a_quaternion_override() {
    use three_rs::math::EulerOrder;
    let mut data = triangle();
    let loader = ObjectLoader::new();
    data["object"]["rotation"] = json!([0.4, 0.7, 0.2, "ZYX"]);
    let object = loader.parse(&data, ".").unwrap();
    assert_eq!(object.borrow().rotation.order, EulerOrder::ZYX);
    // ObjectLoader.parse from the pinned Three.js checkout.
    let reference = [
        0.15214191720853149,
        0.35301513337294266,
        0.02412847010119394,
        0.9228493753415947,
    ];
    for (a, b) in object
        .borrow()
        .quaternion
        .to_array()
        .into_iter()
        .zip(reference)
    {
        assert!((a - b).abs() < 1e-14);
    }
    data["object"]["quaternion"] = json!([0, 0, 0, 1]);
    let object = loader.parse(&data, ".").unwrap();
    assert_eq!(object.borrow().rotation.order, EulerOrder::ZYX);
    assert_eq!(object.borrow().quaternion.to_array(), [0., 0., 0., 1.]);
    data["object"]["rotation"][3] = json!("XXZ");
    assert!(loader.parse(&data, ".").is_err());
}
