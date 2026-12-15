//! Differential PLY coverage. Set THREE_JS_DIR to run the live JavaScript loader.

use std::{path::Path, process::Command};

use serde_json::Value;
use three_rs::core::{ArrayKind, Index};
use three_rs::loaders::PlyLoader;

const TRI: &str = "ply
format ascii 1.0
element vertex 3
property float x
property float y
property float z
element face 1
property list uchar int vertex_indices
end_header
0 0 0
1 0 0
0 1 0
3 0 1 2";

#[test]
fn ascii_quad_expands_face_colors_and_uvs_in_triangle_order() {
    let text = "ply
format ascii 1.0
element vertex 4
property short px
property short py
property short pz
element face 1
property list uchar int vertex_index
property list uchar float texcoord
property uchar red
property uchar green
property uchar blue
end_header
0 0 0
1 0 0
1 1 0
0 1 0
4 0 1 2 3 8 0 0 1 0 1 1 0 1 128 255 0";
    let geometry = PlyLoader::new().parse(text.as_bytes()).unwrap();
    assert!(geometry.index.is_none());
    let p = geometry.position().unwrap();
    assert_eq!(p.count(), 6);
    assert_eq!(p.data().kind(), ArrayKind::I16);
    let uv = geometry.get_attribute("uv").unwrap();
    assert_eq!(
        &uv.array()[..],
        &[0., 0., 1., 0., 1., 1., 0., 0., 1., 1., 0., 1.]
    );
    let color = geometry.get_attribute("color").unwrap();
    assert!(color.normalized);
    assert_eq!(color.data().kind(), ArrayKind::U8);
    for i in 0..6 {
        assert_eq!(p.get_x(i), uv.get_x(i));
        assert_eq!(p.get_y(i), uv.get_y(i));
        assert_eq!(color.data().get(i * 3), 55.);
        assert_eq!(color.data().get(i * 3 + 1), 255.);
        assert_eq!(color.data().get(i * 3 + 2), 0.);
    }
}

#[test]
fn both_byte_orders_decode_double_positions_and_reject_every_short_prefix() {
    for little in [false, true] {
        let order = if little { "little" } else { "big" };
        let mut data=format!("ply\r\nformat binary_{order}_endian 1.0\r\nelement vertex 1\r\nproperty double x\r\nproperty float64 y\r\nproperty double z\r\nend_header\r\n").into_bytes();
        for v in [1.125f64, -9., 0.1] {
            data.extend(if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            });
        }
        let loader = PlyLoader::new();
        let geometry = loader.parse(&data).unwrap();
        assert_eq!(
            &geometry.position().unwrap().array()[..],
            &[1.125, -9., 0.1]
        );
        for n in 0..data.len() {
            assert!(loader.parse(&data[..n]).is_err(), "accepted {n} bytes");
        }
        data.extend([0]);
        assert!(loader.parse(&data).is_err());
    }
}

#[test]
fn custom_attributes_and_renamed_columns_remain_aligned_after_expansion() {
    let mut loader = PlyLoader::new();
    loader
        .set_property_name_mapping(&[("height", "y")])
        .set_custom_property_name_mapping(&[("labels", &["x", "height_after_mapping"])]);
    let text = TRI
        .replace("float y", "float height")
        .replace(
            "vertex_indices",
            "vertex_indices\nproperty list uchar float texcoord",
        )
        .replace("3 0 1 2", "3 2 0 1 6 0 0 1 1 2 2");
    assert!(loader.parse(text.as_bytes()).is_err());
    loader.set_custom_property_name_mapping(&[("labels", &["x", "y"])]);
    let geometry = loader.parse(text.as_bytes()).unwrap();
    assert!(geometry.index.is_none());
    assert_eq!(
        &geometry.get_attribute("labels").unwrap().array()[..],
        &[0., 1., 0., 0., 1., 0.]
    );
}

#[test]
fn malformed_files_cannot_return_partial_meshes_or_gather_bad_indices() {
    let loader = PlyLoader::new();
    assert!(loader.parse(TRI.as_bytes()).unwrap().index.is_some());
    for bad in [
        TRI.replace("ply", "other"),
        TRI.replace("ascii", "bad"),
        TRI.replace("end_header", ""),
        TRI.replace("vertex 3", "vertex 4294967295"),
        TRI.replace("float x", "float y"),
        TRI.replace("float x", "unknown x"),
        TRI.replace("float x", "float X"),
        TRI.replace("1 0 0", "NaN 0 0"),
        TRI.replace("1 0 0", "1e88 0 0"),
        TRI.replace("list uchar", "list float"),
        TRI.replace("list uchar", "list int")
            .replace("3 0 1 2", "-1"),
        TRI.replace("3 0 1 2", "5 0 1 2 1 2"),
        TRI.replace("3 0 1 2", "3 -1 0 1"),
        TRI.replace("3 0 1 2", "3 0 1"),
        TRI.replace("3 0 1 2", "3 0 1 2 0"),
        TRI.replace(
            "vertex_indices",
            "vertex_indices\nproperty list uchar int vertex_index",
        )
        .replace("3 0 1 2", "3 0 1 2 3 2 1 0"),
        TRI.replace(
            "vertex_indices",
            "vertex_indices\nproperty list uchar float texcoord",
        )
        .replace("3 0 1 2", "3 0 1 2 6 1e88 0 1 1 0 0"),
        TRI.replace(
            "vertex_indices",
            "vertex_indices\nproperty list uchar float texcoord",
        )
        .replace("3 0 1 2", "3 0 1 2 8 0 0 0 0 1 1 1 1"),
        TRI.replace(
            "vertex_indices",
            "vertex_indices\nproperty list uchar float texcoord",
        )
        .replace("3 0 1 2", "3 0 1 3 6 0 0 0 0 1 1"),
        TRI.replace(
            "vertex_indices",
            "vertex_indices\nproperty list uint float extras",
        )
        .replace("3 0 1 2", "3 0 1 2 4294967295"),
    ] {
        assert!(loader.parse(bad.as_bytes()).is_err(), "accepted {bad}");
    }
}

#[test]
fn three_js_oracle_matches_all_vendor_models_and_synthetic_cases() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("examples/jsm/loaders/PLYLoader.js").is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "missing three.js at {}",
            three.display()
        );
        eprintln!("skipped PLY oracle: set THREE_JS_DIR");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/ply_reference.mjs");
    let output = match Command::new("node").arg(script).arg(&three).output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            eprintln!("skipped PLY oracle: install Node");
            return;
        }
        Err(e) => panic!("cannot run Three.js oracle: {e}"),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cases: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(cases.len(), 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut loader = PlyLoader::new();
        if case["mapped"].as_bool().unwrap() {
            loader
                .set_property_name_mapping(&[("vertical", "y")])
                .set_custom_property_name_mapping(&[
                    ("labels", &["a", "b"]),
                    ("mixed", &["x", "a"]),
                ]);
        }
        let result = if let Some(file) = case["file"].as_str() {
            loader.load(three.join("examples/models/ply").join(file))
        } else {
            let bytes: Vec<u8> = serde_json::from_value(case["input"].clone()).unwrap();
            loader.parse(&bytes)
        };
        let geometry = result.unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(index) = &geometry.index {
            let ty = match index {
                Index::U16(_) => "Uint16Array",
                Index::U32(_) => "Uint32Array",
            };
            assert_eq!(case["indexType"], ty, "{name}");
            let values = case["index"].as_array().unwrap();
            assert_eq!(index.count(), values.len());
            for (i, want) in values.iter().enumerate() {
                assert_eq!(
                    index.get_x(i) as u64,
                    want.as_u64().unwrap(),
                    "{name} index[{i}]"
                );
            }
        } else {
            assert!(case["index"].is_null(), "{name}");
        }
        let sphere = geometry.compute_bounding_sphere().unwrap();
        for (i, value) in [
            sphere.center.x,
            sphere.center.y,
            sphere.center.z,
            sphere.radius,
        ]
        .iter()
        .enumerate()
        {
            assert!(
                (value - case["sphere"][i].as_f64().unwrap()).abs() < 1e-10,
                "{name} sphere[{i}]"
            );
        }
        assert_eq!(
            geometry.attributes().count(),
            case["attributes"].as_object().unwrap().len(),
            "{name}"
        );
        for (key, a) in geometry.attributes() {
            let attribute = &case["attributes"][key];
            let array = a.data();
            let ty = match array.kind() {
                ArrayKind::F32 => "Float32Array",
                ArrayKind::I8 => "Int8Array",
                ArrayKind::U8 => "Uint8Array",
                ArrayKind::I16 => "Int16Array",
                ArrayKind::U16 => "Uint16Array",
                ArrayKind::I32 => "Int32Array",
                ArrayKind::U32 => "Uint32Array",
                other => panic!("unexpected type {other:?}"),
            };
            assert_eq!(attribute["type"], ty, "{name} {key}");
            assert_eq!(attribute["normalized"], a.normalized, "{name} {key}");
            assert_eq!(attribute["itemSize"], a.item_size, "{name} {key}");
            let words = attribute["words"].as_array().unwrap();
            assert_eq!(array.len(), words.len(), "{name} {key}");
            for (i, word) in words.iter().enumerate() {
                let actual = if let Some(values) = array.as_f32() {
                    i64::from(values[i].to_bits())
                } else {
                    array.get(i) as i64
                };
                assert_eq!(actual, word.as_i64().unwrap(), "{name} {key}[{i}]");
            }
        }
    }
}
