//! Port of webgpu_volume_caustics.html with HDR transmission through the duck.
mod scene {
    include!("shared/caustics.rs");
}
pub use scene::*;
pub fn init() -> App {
    scene::setup(true)
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_volume_caustics.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
