//! Port of webgpu_lights_spotlight.html with the default disturb.jpg map.

mod lights {
    include!("shared/lucy_lights.rs");
}
pub use lights::*;

use three_rs::materials::phong::SpotProjection;
use three_rs::{ColorSpace, MinFilter, TextureFilter, TextureLoader};

pub fn init() -> App {
    let path = three_rs::testing::three_js_dir().join("examples/textures/disturb.jpg");
    let map = TextureLoader::new().load(path).unwrap();
    map.set_min_filter(MinFilter::Linear);
    map.set_mag_filter(TextureFilter::Linear);
    map.set_generate_mipmaps(false);
    map.set_color_space(ColorSpace::Srgb);
    lights::setup(SpotProjection::Map(map))
}

fn main() {
    lights::run(init, "webgpu_lights_spotlight");
}
