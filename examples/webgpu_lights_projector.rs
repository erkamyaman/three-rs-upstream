//! Port of webgpu_lights_projector.html with the default procedural caustic.

mod lights {
    include!("shared/lucy_lights.rs");
}
pub use lights::*;

use three_rs::materials::phong::SpotProjection;
use three_rs::nodes::materialx::mx_worley_noise_float;
use three_rs::nodes::tsl::{color, int, time};
use three_rs::nodes::NodeRef;

pub fn caustic_effect(projector_uv: NodeRef) -> NodeRef {
    mx_worley_noise_float(projector_uv.mul(10.).add(time()), 1., int(0))
        .pow(2.)
        .mul(color(0x5abcd8))
        .mul(2.)
}

pub fn init() -> App {
    lights::setup(SpotProjection::Projector(caustic_effect))
}

fn main() {
    lights::run(init, "webgpu_lights_projector");
}
