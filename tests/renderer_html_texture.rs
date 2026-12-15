//! The JPEG compares the scene before the asynchronous page has painted.
//! Exercise live texture events separately, with a fixed camera and CSS time.
#[path = "../examples/webgpu_materials_texture_html.rs"]
#[allow(dead_code)]
mod page;

fn draw(app: &mut page::App, t: f64) -> Vec<u8> {
    page::render_at(app, t);
    app.renderer.read_canvas_pixels().unwrap().2
}

fn differences(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 8).count()
}

#[test]
#[ignore = "Needs the three.js checkout with Puppeteer and a Chrome installation"]
fn uv_ray_reaches_the_button_and_text_field() {
    let mut app = page::init();
    let before = draw(&mut app, 0.);
    // Project the centers of the two DOM elements on the front face,
    // rotated 0.5 radians about Y at time zero.
    let z = 500. - 100. * 0.5f64.cos();
    let scale = 250. / 25f64.to_radians().tan() / z;
    let x = 400. + 100. * 0.5f64.sin() * scale;
    let height = f64::from(app.dimensions.1);
    let y = |offset: f64| 250. + (100. - 200. * offset / height) * scale;
    page::pointer(&mut app, x, y(52.), false);
    let hover = draw(&mut app, 0.);
    assert!(differences(&before, &hover) > 300);
    page::pointer(&mut app, x, y(52.), true);
    let click = draw(&mut app, 0.);
    assert!(differences(&hover, &click) > 40);
    page::pointer(&mut app, x, y(108.), true);
    let focused = draw(&mut app, 0.);
    page::key(&mut app, "Hello");
    let typed = draw(&mut app, 0.);
    assert!(differences(&focused, &typed) > 40);
    page::key(&mut app, "\u{8}");
    let erased = draw(&mut app, 0.);
    assert!(differences(&typed, &erased) > 10);
    assert!(differences(&erased, &draw(&mut app, 1000.)) > 5000);
    page::resize(&mut app, 400., 250.);
    assert_eq!(draw(&mut app, 0.).len(), 4 * 400 * 250);
}
