//! CPU-only parity with Three.js' STLLoader. Set THREE_JS_DIR for the live oracle.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};
use three_rs::loaders::StlLoader;

const FACET: &str = "facet normal 0 -0 2 outer loop vertex 0 0 0 vertex -1.5 2E-3 +.4 vertex 2. 3 4 endloop endfacet";

#[test]
fn ascii_solids_keep_names_empty_groups_and_unnormalized_normals() {
    let text = format!("\u{feff}solid  Å\r\n{FACET}\r\nendsolid Å\r\nsolid empty\nendsolid\nsolid tail\n{FACET}\nendsolid");
    let stl = StlLoader::new().parse(text.as_bytes()).unwrap();
    assert_eq!(stl.group_names, [" Å", "empty", "tail"]);
    assert_eq!(stl.alpha, None);
    assert!(!stl.has_colors());
    let g = stl.geometry;
    assert!(g.index.is_none());
    let groups: Vec<_> = g
        .groups
        .iter()
        .map(|v| (v.start, v.count, v.material_index))
        .collect();
    assert_eq!(groups, [(0, 3, 0), (3, 0, 1), (3, 3, 2)]);
    assert_eq!(&g.position().unwrap().array()[3..6], &[-1.5, 0.002, 0.4]);
    for normal in g
        .get_attribute("normal")
        .unwrap()
        .array()
        .as_chunks::<3>()
        .0
    {
        assert_eq!(*normal, [0., -0., 2.]);
        assert!(normal[1].is_sign_negative());
    }
}

#[test]
fn binary_header_wins_over_solid_and_magics_opacity_can_be_zero() {
    let mut data = [0u8; 184];
    data[..12].copy_from_slice(b"solid COLOR=");
    data[12..16].copy_from_slice(&[0, 255, 0, 0]);
    data[80] = 2;
    data[84..88].copy_from_slice(&(-2.5f32).to_le_bytes());
    data[96..100].copy_from_slice(&(-0.0f32).to_le_bytes());
    data[132..134].copy_from_slice(&0x8000u16.to_le_bytes());
    data[182..184].copy_from_slice(&(31u16 << 10).to_le_bytes());
    let stl = StlLoader::new().parse(&data).unwrap();
    assert_eq!(stl.alpha, Some(0.0));
    assert!(stl.has_colors());
    assert!(stl.geometry.groups.is_empty());
    assert!(stl.geometry.position().unwrap().array()[0].is_sign_negative());
    assert_eq!(
        &stl.geometry.get_attribute("normal").unwrap().array()[..9],
        [-2.5, 0., 0.].repeat(3)
    );
    let colors = stl.geometry.get_attribute("color").unwrap().array();
    assert_eq!(&colors[..9], [0., 1., 0.].repeat(3));
    assert_eq!(&colors[9..], [0., 0., 1.].repeat(3));
}

#[test]
fn reject_short_files_impossible_counts_and_nonfinite_data() {
    let loader = StlLoader::new();
    let mut data = [0u8; 134];
    data[80] = 1;
    for n in 0..data.len() {
        assert!(loader.parse(&data[..n]).is_err(), "accepted {n} bytes");
    }
    data[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(loader.parse(&data).is_err());
    data[80..84].copy_from_slice(&1u32.to_le_bytes());
    for offset in [84, 96, 128] {
        data[offset..offset + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(loader.parse(&data).is_err());
        data[offset..offset + 4].fill(0);
    }
    data[..5].copy_from_slice(b"solid");
    assert!(loader.parse(&data[..133]).is_err());
    let empty = loader.parse(&[0; 84]).unwrap();
    assert_eq!(empty.geometry.position().unwrap().count(), 0);
}

#[test]
fn malformed_second_face_cannot_inherit_a_normal_or_return_partial_geometry() {
    let loader = StlLoader::new();
    for bad in [
        FACET.replace("normal 0 -0 2", ""),
        FACET.replace("normal 0 -0 2", "normal 1 0 0 normal 0 1 0"),
        FACET.replace("vertex 0 0 0", ""),
        FACET.replace("vertex 0 0 0", "vertex 1 1 1 vertex 0 0 0"),
        FACET.replace("2E-3", "1E99"),
        FACET.replace("2E-3", "NaN"),
        FACET.replace("endfacet", ""),
    ] {
        let text = format!("solid x\n{FACET}\n{bad}\nendsolid");
        assert!(loader.parse(text.as_bytes()).is_err(), "{bad}");
    }
    assert!(loader
        .parse(format!("solid x\n{FACET}").as_bytes())
        .is_err());
}

#[test]
fn three_js_oracle_matches_all_six_assets_and_edge_cases() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("examples/jsm/loaders/STLLoader.js").is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "missing three.js at {}",
            three.display()
        );
        eprintln!("skipped STL oracle: set THREE_JS_DIR");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/stl_reference.mjs");
    let output = match Command::new("node").arg(script).arg(&three).output() {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            eprintln!("skipped STL oracle: install Node");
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
    assert_eq!(cases.len(), 14);
    let loader = StlLoader::new();
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let result = if let Some(file) = case["file"].as_str() {
            loader.load(three.join("examples/models/stl").join(file))
        } else {
            let data: Vec<u8> = serde_json::from_value(case["input"].clone()).unwrap();
            loader.parse(&data)
        };
        if matches!(name, "short header" | "truncated facet") {
            assert_eq!(case["error"], "RangeError");
            assert!(result.is_err(), "{name}");
            continue;
        }
        let stl = result.unwrap_or_else(|e| panic!("{name}: {e}"));
        let geometry = &stl.geometry;
        assert!(geometry.index.is_none());
        assert_eq!(stl.alpha, case["alpha"].as_f64(), "{name}");
        assert_eq!(json!(stl.has_colors()), case["hasColors"], "{name}");
        assert_eq!(json!(stl.group_names), case["names"], "{name}");
        let groups: Vec<_> = geometry
            .groups
            .iter()
            .map(|g| [g.start, g.count, g.material_index])
            .collect();
        assert_eq!(json!(groups), case["groups"], "{name}");
        assert_eq!(
            geometry.attributes().count(),
            case["attributes"].as_object().unwrap().len()
        );
        for (attr, a) in geometry.attributes() {
            let words = case["attributes"][attr].as_array().unwrap();
            assert_eq!(a.item_size, 3);
            assert_eq!(a.array().len(), words.len(), "{name} {attr}");
            for (i, (v, word)) in a.array().iter().zip(words).enumerate() {
                assert_eq!(
                    u64::from(v.to_bits()),
                    word.as_u64().unwrap(),
                    "{name} {attr}[{i}]"
                );
            }
        }
    }
}
