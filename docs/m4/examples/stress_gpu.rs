#![allow(dead_code)]
mod stress_batch;
use std::io::{self, BufRead, Write};
use std::time::Instant;
use three_rs::testing::{pin_time, write_png};
macro_rules! run {
    ($scene:ident, $out:expr, $check:expr) => {{
        pin_time(Some(0.0));
        let mut app = $scene::init();
        let info = app.renderer.adapter_info();
        assert_eq!(info.backend, wgpu::Backend::Metal);
        eprintln!("{info:?}");
        let mut frame = 0usize;
        println!("ready");
        for command in io::stdin().lock().lines() {
            let command = command.unwrap();
            if command == "stop" {
                break;
            }
            let count: usize = command.parse().unwrap();
            let mut timings = Vec::new();
            for i in 0..count {
                let ms = frame as f64 * 1000. / 60.;
                frame += 1;
                pin_time(Some(ms));
                let start = Instant::now();
                $scene::animate(&mut app);
                app.renderer
                    .device()
                    .poll(wgpu::PollType::wait_indefinitely())
                    .unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                if $check && (film_all() || [0, 31, 63, 71, 95, 127, 159, 191].contains(&i)) {
                    let (w, h, p) = app.renderer.read_canvas_pixels().unwrap();
                    assert_eq!((w, h), (800, 500));
                    write_png(&format!("{}-{i}.png", $out), w, h, &p);
                } else {
                    timings.push(elapsed);
                }
            }
            println!("{}", serde_json::to_string(&timings).unwrap());
            io::stdout().flush().unwrap();
        }
    }};
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let check = a.len() > 3;
    match a[1].as_str() {
        "mesh_batch" => run!(stress_batch, a[2], check),
        _ => panic!(),
    }
}

fn film_all() -> bool {
    std::env::var_os("FILM").is_some()
}
