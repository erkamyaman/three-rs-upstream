#![allow(dead_code)]
mod webgpu_lights_physical;
mod webgpu_shadowmap;
mod webgpu_tsl_galaxy;
use three_rs::testing::{pin_time, write_png};
macro_rules! take {
    ($m:ident) => {{
        pin_time(Some(0.));
        let mut app = $m::init();
        for i in 0..72 {
            pin_time(Some(i as f64 * 1000. / 18.));
            $m::animate(&mut app);
            let (w, h, p) = app.renderer.read_canvas_pixels().unwrap();
            write_png(&format!("stress/hero/{}-{i}.png", stringify!($m)), w, h, &p);
        }
    }};
}
fn main() {
    take!(webgpu_tsl_galaxy);
    take!(webgpu_lights_physical);
    take!(webgpu_shadowmap);
}
