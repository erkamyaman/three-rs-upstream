//! webgpu_volume_lighting.html. The opaque scene supplies the depth cutoff
//! for jittered in-scattering in a quarter-resolution layer.
mod volume {
    include!("shared/volume.rs");
}
mod blur {
    include!("shared/volume_blur.rs");
}
pub use blur::*;
use three_rs::{Renderer, Scene};
pub const DPR: f64 = volume::DPR;
pub const INNER_HEIGHT: f64 = volume::INNER_HEIGHT;
pub const INNER_WIDTH: f64 = volume::INNER_WIDTH;

mod teapot {
    include!("shared/volume_teapot.rs");
}
pub use teapot::Teapot as Objects;
const RECT: bool = false;
fn objects(_: &Renderer, scene: &Scene) -> Objects {
    Objects::new(scene, Some(VOLUME_LAYER))
}

pub fn animate(app: &mut App) {
    app.objects.update(three_rs::utils::now_ms() * 0.001);
    blur::render(app);
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_volume_lighting.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
