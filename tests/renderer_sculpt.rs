//! Single-stamp measurements from the pinned Sculptor.js, plus the full
//! pointer gesture, topology, live rendering and exported mesh round trip.
#[path = "../examples/webgpu_sculpt.rs"]
#[allow(dead_code)]
mod page;

use page::{Sculptor, Tool};
use std::collections::HashMap;
use three_rs::math::Ray;
use three_rs::{geometries::icosahedron_geometry, loaders::GltfLoader, Vector3};

fn sculptor() -> Sculptor {
    Sculptor::new(&icosahedron_geometry(1., 50))
}
fn ray() -> Ray {
    Ray::new(Vector3::new(0., 0., 4.), Vector3::new(0., 0., -1.))
}

#[test]
fn single_stamp_matches_the_js_tool_positions() {
    let mut s = sculptor();
    assert_eq!(s.positions.len(), 26012);
    assert_eq!(s.faces.len(), 52020);
    // Disable topology to compare identical vertex indices after a single
    // strokeFromRay of radius .25 on a fresh mesh.
    s.detail = 0.;
    let start = s.positions.clone();
    for (tool, expected) in [
        (Tool::Clay, [0.12201681, -0.06284212, 0.99629152]),
        (Tool::Brush, [0.12198086, -0.06284212, 0.99814361]),
        (Tool::Inflate, [0.12257440, -0.06312877, 0.99505758]),
        (Tool::Smooth, [0.12204353, -0.06281371, 0.99030334]),
        (Tool::Flatten, [0.12201681, -0.06284212, 0.98775840]),
        (Tool::Pinch, [0.11923224, -0.06140799, 0.99075091]),
        (Tool::Crease, [0.11812360, -0.06083434, 0.98974109]),
    ] {
        s.set_tool(tool);
        let hit = s.pick(&ray(), 0.25).unwrap();
        s.stamp(hit, Vector3::ZERO, 0.);
        let p = s.positions[20652];
        assert!(
            p.distance_to(&Vector3::new(expected[0], expected[1], expected[2])) < 1e-5,
            "{tool:?}: {p:?}"
        );
        s = sculptor();
        s.detail = 0.;
        assert_eq!(s.positions, start);
    }
}

fn closed(s: &Sculptor) {
    let mut edges = HashMap::new();
    for &[a, b, c] in &s.faces {
        for (i, j) in [(a, b), (b, c), (c, a)] {
            assert!(i != j && i < s.positions.len() && j < s.positions.len());
            *edges.entry((i, j)).or_insert(0) += 1;
        }
    }
    for (&(a, b), &count) in &edges {
        assert_eq!(count, 1);
        assert_eq!(edges.get(&(b, a)), Some(&1));
    }
    assert_eq!(s.positions.len() + s.faces.len(), edges.len() / 2 + 2);
}

#[test]
fn adaptive_detail_refines_and_coarsens_without_cracks() {
    let mut s = sculptor();
    let before = s.positions.len();
    s.detail = 1.;
    let hit = s.pick(&ray(), 0.08).unwrap();
    s.stamp(hit, Vector3::ZERO, 0.);
    let refined = s.positions.len();
    assert!(refined > before);
    closed(&s);
    s.detail = 0.2;
    let hit = s.pick(&ray(), 0.38).unwrap();
    s.stamp(hit, Vector3::ZERO, 0.);
    assert!(s.positions.len() < refined);
    closed(&s);
}

#[test]
fn pointer_stroke_changes_the_display_and_exported_mesh() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    let first = app.renderer.read_canvas_pixels().unwrap().2;
    assert!(!page::pointer_down(&mut app, 0., 0.));
    assert!(app.controls.enabled);
    page::pointer_move(&mut app, 400., 250., false);
    assert!(app.cursor.borrow().visible);
    app.sculptor.detail = 0.;
    assert!(page::key(&mut app, "7"));
    assert_eq!(app.sculptor.tool, Tool::Crease);
    assert!(app.sculptor.negative);
    assert!(page::key(&mut app, "N"));
    assert!(!app.sculptor.negative);
    assert!(page::key(&mut app, "["));
    assert_eq!(app.sculptor.size, 20.);
    assert!(page::key(&mut app, "]"));
    assert_eq!(app.sculptor.size, 25.);
    assert!(!page::key(&mut app, "q"));
    let geometry = app.mesh.borrow().mesh().unwrap().geometry.clone();
    let mut pos = app.sculptor.positions[20652];
    for tool in [Tool::Drag, Tool::Scale, Tool::Clay] {
        app.sculptor.set_tool(tool);
        assert!(page::pointer_down(&mut app, 400., 250.));
        assert!(!app.controls.enabled);
        page::pointer_move(&mut app, 415., 250., true);
        page::pointer_up(&mut app, 415., 250.);
        assert!(app.controls.enabled);
        let after = app.sculptor.positions[20652];
        assert_ne!(pos, after, "{tool:?}");
        pos = after;
    }
    assert!(std::rc::Rc::ptr_eq(
        &geometry,
        &app.mesh.borrow().mesh().unwrap().geometry
    ));
    page::pointer_leave(&mut app);
    assert!(!app.cursor.borrow().visible);
    page::animate(&mut app);
    let updated = app.renderer.read_canvas_pixels().unwrap().2;
    assert!(first.iter().zip(&updated).filter(|(a, b)| a != b).count() > 1000);
    let glb = app.export_glb();
    let loaded = GltfLoader::parse(&glb, Default::default()).unwrap();
    let mesh = loaded.scene.children()[0].clone();
    let model = mesh.borrow();
    let geometry = &model.mesh().unwrap().geometry;
    let attribute = geometry.get_attribute("position").unwrap();
    assert_eq!(attribute.count(), app.sculptor.positions.len());
    let p = Vector3::new(
        attribute.get_x(20652),
        attribute.get_y(20652),
        attribute.get_z(20652),
    );
    assert_eq!(p, pos);
    assert!(page::pointer_down(&mut app, 400., 250.));
    page::pointer_cancel(&mut app);
    assert!(!app.cursor.borrow().visible && app.controls.enabled);
    assert!(page::key(&mut app, "w"));
    page::animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 != updated);
    three_rs::testing::pin_time(None);
}
