//! Three's EdgesGeometry QUnit cases and a live, bit-exact comparison of
//! core wireframes, wide-line instance buffers and cumulative distances.

use std::path::Path;
use std::process::Command;
use std::rc::Rc;

use serde_json::Value;
use three_rs::addons::lines::{
    LineGeometry, LineSegments2, LineSegmentsGeometry, Wireframe, WireframeGeometry2,
};
use three_rs::core::{BufferAttribute, BufferGeometry, Index, InterleavedBuffer};
use three_rs::geometries::{
    box_geometry_default, box_line_geometry, box_line_geometry_default, edges_geometry,
    edges_geometry_default, plane_geometry, wireframe_geometry,
};
use three_rs::materials::MeshBasicNodeMaterial;
use three_rs::math::{Color, Matrix4, Vector2, Vector3};
use three_rs::objects::{Line, LineSegments, Mesh};

fn count(lines: &BufferGeometry) -> usize {
    assert!(lines.index.is_none());
    assert!(lines.groups.is_empty());
    assert_eq!(lines.attributes().count(), 1);
    let position = lines.position().unwrap();
    assert_eq!(position.item_size, 3);
    assert_eq!(position.count() % 2, 0);
    position.count() / 2
}

#[test]
fn box_line_slices_preserve_shared_outer_edges() {
    let cube = box_line_geometry_default();
    assert_eq!(count(&cube), 24);
    let grid = box_line_geometry(2., 4., 6., 2, 3, 4);
    assert_eq!(count(&grid), 4 * (3 + 4 + 5));
    let points = grid.position().unwrap();
    assert_eq!(points.get_vector3(0), Vector3::new(-1., -2., -3.));
    assert_eq!(points.get_vector3(8), Vector3::new(0., -2., -3.));
    assert_eq!(points.get_vector3(24), Vector3::new(-1., -2., -3.));
    assert_eq!(points.get_vector3(95), Vector3::new(-1., -2., 3.));
}

#[test]
fn edges_geometry_qunit() {
    // Three's last two non-manifold inputs differ only in face order.
    let cases: &[(&[u32], usize)] = &[
        (&[1, 1, 1], 0),
        (&[0, 0, 1], 0),
        (&[0, 1, 2], 3),
        (&[0, 1, 2, 5, 6, 4], 6),
        (&[0, 1, 2, 0, 2, 3], 4),
        (&[0, 1, 2, 0, 3, 2], 5),
        (&[0, 1, 2, 0, 4, 2], 5),
        (&[0, 2, 3, 0, 1, 2, 0, 4, 2], 7),
        (&[0, 1, 2, 0, 4, 2, 0, 2, 3], 6),
        (&[0, 1, 2, 0, 1, 4, 0, 4, 2, 1, 2, 4], 6),
    ];
    for &(indices, expected) in cases {
        let mut source = BufferGeometry::new();
        source.set_from_points(&[
            Vector3::ZERO,
            Vector3::new(1., 0., 0.),
            Vector3::new(1., 1., 0.),
            Vector3::new(0., 1., 0.),
            Vector3::new(1., 1., 1.),
            Vector3::new(0., 0., 1.),
            Vector3::new(1., 0., 1.),
        ]);
        source.set_index(indices);
        assert_eq!(
            count(&edges_geometry_default(&source)),
            expected,
            "{indices:?}"
        );
        for i in (0..indices.len()).step_by(3) {
            source.add_group(i, 3, 0);
        }
        assert_eq!(count(&edges_geometry_default(&source)), expected);
        assert_eq!(
            count(&edges_geometry_default(&source.to_non_indexed())),
            expected
        );
    }
}

#[test]
fn threshold_and_groups_select_different_edges() {
    let cube = box_geometry_default();
    assert_eq!(count(&edges_geometry_default(&cube)), 12);
    assert_eq!(count(&edges_geometry(&cube, 90.0)), 12);
    assert_eq!(count(&edges_geometry(&cube, 90.01)), 0);
    assert_eq!(count(&wireframe_geometry(&cube)), 18);

    let mut plane = plane_geometry(2., 2., 1, 1);
    plane.add_group(3, 3, 0);
    plane.set_draw_range(0, 0);
    assert_eq!(count(&edges_geometry_default(&plane)), 4);
    assert_eq!(count(&wireframe_geometry(&plane)), 3);
    assert_eq!(count(&wireframe_geometry(&plane.to_non_indexed())), 5);
}

#[test]
fn core_and_wide_lines_round_distances_at_different_steps() {
    // At 2^24 the next representable Float32 is two units away. The core
    // line accumulates both unit segments before rounding the final value.
    let mut geometry = BufferGeometry::new();
    geometry.set_from_points(&[
        Vector3::ZERO,
        Vector3::new(16_777_216., 0., 0.),
        Vector3::ZERO,
        Vector3::new(1., 0., 0.),
        Vector3::ZERO,
        Vector3::new(1., 0., 0.),
    ]);
    let mut wide = LineSegmentsGeometry::new();
    wide.from_wireframe_geometry(&geometry);
    let wire = Wireframe::new(&wide, MeshBasicNodeMaterial::line2(Color::default()));
    Wireframe::compute_line_distances(&wire);
    let material = MeshBasicNodeMaterial::line(Color::default());
    let core = LineSegments::new(Rc::new(geometry), material.clone());
    LineSegments::compute_line_distances(&core);
    let endpoint = |object: &three_rs::ObjectRef, attribute, index| {
        object
            .borrow()
            .payload
            .geometry()
            .unwrap()
            .get_attribute(attribute)
            .unwrap()
            .get_x(index)
    };
    assert_eq!(endpoint(&wire, "instanceDistanceEnd", 2), 16_777_216.);
    assert_eq!(endpoint(&core, "lineDistance", 5), 16_777_218.);

    // Three leaves indexed geometry alone.
    let indexed = Line::new(Rc::new(box_geometry_default()), material);
    Line::compute_line_distances(&indexed);
    assert!(indexed
        .borrow()
        .payload
        .geometry()
        .unwrap()
        .get_attribute("lineDistance")
        .is_none());
}

#[test]
fn wide_lines_from_points_mesh_and_segments() {
    let mut polyline = LineGeometry::new();
    let points = [
        Vector3::new(0., 1., 0.),
        Vector3::new(2., 3., 0.),
        Vector3::new(4., 5., 0.),
    ];
    let expected = [0., 1., 0., 2., 3., 0., 2., 3., 0., 4., 5., 0.];
    polyline.set_from_points(&points);
    assert_eq!(*instances(polyline.as_segments()), expected);
    polyline.set_from_points_2d(&points.map(|v| Vector2::new(v.x, v.y)));
    assert_eq!(*instances(polyline.as_segments()), expected);

    let mut positions = BufferGeometry::new();
    positions.set_from_points(&points);
    let mut line = Line {
        geometry: Rc::new(positions),
        material: None,
        is_line_segments: false,
    };
    polyline.from_line(&line);
    assert_eq!(*instances(polyline.as_segments()), expected);

    let mesh = Mesh::of(Rc::new(box_geometry_default()), None);
    let mut wide = LineSegmentsGeometry::new();
    wide.from_mesh(&mesh);
    let wire = wireframe_geometry(&mesh.geometry);
    assert_eq!(*instances(&wide), *wire.position().unwrap().array());
    wide.from_wireframe_geometry(&wire);
    assert_eq!(wide.instance_count(), 18);
    let edges = edges_geometry_default(&mesh.geometry);
    wide.from_edges_geometry(&edges);
    assert_eq!(*instances(&wide), *edges.position().unwrap().array());
    line.geometry = Rc::new(wire);
    line.is_line_segments = true;
    wide.from_line_segments(&line);
    let mut matrix = Matrix4::default();
    wide.apply_matrix4(matrix.make_translation(2., 3., 4.));
    let sphere = wide.geometry().bounding_sphere.unwrap();
    assert_eq!(sphere.center, Vector3::new(2., 3., 4.));
    assert_eq!(sphere.radius, 0.75f64.sqrt());
    assert_eq!(
        wide.geometry()
            .get_attribute("instanceEnd")
            .unwrap()
            .version(),
        1
    );
    assert_eq!(
        *wide.geometry().position().unwrap().array(),
        *LineSegmentsGeometry::new()
            .geometry()
            .position()
            .unwrap()
            .array()
    );
}

fn instances(wide: &LineSegmentsGeometry) -> std::cell::Ref<'_, Vec<f32>> {
    wide.geometry()
        .get_attribute("instanceStart")
        .unwrap()
        .data_buffer()
        .unwrap()
        .array()
}

fn words(value: &Value) -> Vec<u32> {
    serde_json::from_value(value.clone()).unwrap()
}

fn check_words(actual: &[f32], expected: &Value, label: &str) {
    let expected = words(expected);
    assert_eq!(actual.len(), expected.len(), "{label} length");
    for (i, (&a, &b)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(a.to_bits(), b, "{label} word {i}");
    }
}

#[test]
fn segment_order_and_float32_values_match_three_js() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("src/geometries/EdgesGeometry.js").is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "missing three.js at {}",
            three.display()
        );
        eprintln!("skipped edge oracle: set THREE_JS_DIR");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/edges_reference.mjs");
    let output = match Command::new("node").arg(script).arg(three).output() {
        Ok(output) => output,
        Err(err)
            if err.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() =>
        {
            eprintln!("skipped edge oracle: install Node");
            return;
        }
        Err(err) => panic!("cannot run Three.js oracle: {err}"),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    type BoxCase = ((f64, f64, f64, usize, usize, usize), Value);
    let (cases, boxes): (Vec<Value>, Vec<BoxCase>) =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(boxes.len(), 5);
    for ((w, h, d, nx, ny, nz), expected) in boxes {
        let grid = box_line_geometry(w, h, d, nx, ny, nz);
        check_words(
            &grid.position().unwrap().array(),
            &expected,
            "BoxLineGeometry",
        );
    }
    assert_eq!(cases.len(), 23);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut geometry = BufferGeometry::new();
        let attr = if case["normalized"].is_null() {
            // Read each Float32 triple through a strided view with a leading padding element.
            let mut data = Vec::new();
            for point in words(&case["positions"]).as_chunks::<3>().0 {
                data.push(-42.);
                data.extend(point.iter().copied().map(f32::from_bits));
            }
            BufferAttribute::interleaved(Rc::new(InterleavedBuffer::new(data, 4)), 3, 1, false)
        } else {
            BufferAttribute::uint8(
                serde_json::from_value(case["normalized"].clone()).unwrap(),
                3,
                true,
            )
        };
        geometry.set_attribute("position", attr);
        if !case["index"].is_null() {
            geometry.set_index_attribute(Index::U32(words(&case["index"])));
        }
        for group in case["groups"].as_array().unwrap() {
            let [start, count]: [usize; 2] = serde_json::from_value(group.clone()).unwrap();
            geometry.add_group(start, count, 0);
        }
        let edges = edges_geometry(&geometry, case["angle"].as_f64().unwrap());
        let wire = wireframe_geometry(&geometry);
        check_words(&edges.position().unwrap().array(), &case["edges"], name);
        check_words(&wire.position().unwrap().array(), &case["wire"], name);
        let shared = Rc::new(wire);
        let thin = LineSegments::new(
            shared.clone(),
            MeshBasicNodeMaterial::line(Color::default()),
        );
        let strip = Line::new(
            shared.clone(),
            MeshBasicNodeMaterial::line(Color::default()),
        );
        LineSegments::compute_line_distances(&thin);
        Line::compute_line_distances(&strip);
        assert!(shared.get_attribute("lineDistance").is_none());
        for (object, expected) in [(thin, &case["thin"]), (strip, &case["strip"])] {
            let node = object.borrow();
            let distances = node
                .payload
                .geometry()
                .unwrap()
                .get_attribute("lineDistance")
                .unwrap();
            check_words(&distances.array(), expected, name);
        }
        let mut wide = WireframeGeometry2::new(&geometry);
        check_words(&instances(&wide), &case["wire"], name);
        wide.apply_matrix4(Matrix4::default().make_translation(0.75, -0.125, 1.));
        check_words(&instances(&wide), &case["transformed"], name);

        let material = MeshBasicNodeMaterial::line2(Color::from_hex(0xffffff));
        let frame = Wireframe::new(&wide, material.clone());
        let line = LineSegments2::new(&wide, material);
        assert_eq!(frame.borrow().object_type, "Wireframe");
        assert!(frame
            .borrow()
            .payload
            .mesh()
            .unwrap()
            .line_segments
            .is_none());
        Wireframe::compute_line_distances(&frame);
        LineSegments2::compute_line_distances(&line);
        for object in [frame, line] {
            let node = object.borrow();
            let geometry = node.payload.geometry().unwrap();
            let start = geometry.get_attribute("instanceDistanceStart").unwrap();
            let end = geometry.get_attribute("instanceDistanceEnd").unwrap();
            assert_eq!(start.count(), wide.instance_count());
            assert_eq!(end.count(), start.count());
            let values: Vec<f32> = (0..start.count())
                .flat_map(|i| [start.get_x(i) as f32, end.get_x(i) as f32])
                .collect();
            check_words(&values, &case["distances"], name);
        }
    }
}
