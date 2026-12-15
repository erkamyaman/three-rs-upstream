//! Check the results of both GPU inversions independently of any screenshot.
//! The outermost bars expose off-by-one errors and out-of-range lane writes.

use three_rs::nodes::tsl::{instance_index, instanced_array};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::testing::pin_time;

#[path = "../examples/webgpu_storage_buffer.rs"]
#[allow(dead_code)]
mod example;

use example::SIZE;

fn assert_order(app: &mut example::App, reversed: bool) {
    for (side, canvas) in app.canvases.iter().enumerate() {
        // Pack into vec4 for readback. In particular, WGSL pads a vec3
        // array to a 16-byte stride. Check only actual components.
        let packed = instanced_array(SIZE * 4, Type::Vec4);
        let mut writes = Vec::new();
        for (band, buffer) in canvas.buffers.iter().enumerate() {
            let slot = instance_index().add((band * SIZE) as u32);
            writes.push(
                packed
                    .element(slot)
                    .assign(buffer.element(instance_index())),
            );
        }
        app.renderer
            .compute(&ComputeFlow::new(writes, SIZE))
            .unwrap();
        let values = app.renderer.read_storage_buffer(&packed).unwrap();
        for band in 0..4 {
            for i in 0..SIZE {
                let expected = if reversed { SIZE - 1 - i } else { i } as f32;
                let start = (band * SIZE + i) * 4;
                for got in &values[start..=start + band] {
                    assert_eq!(*got, expected, "canvas {side}, band {band}, slot {i}");
                }
            }
        }
    }
}

#[test]
fn both_canvases_invert_every_storage_component_once_per_second() {
    pin_time(Some(0.));
    let mut app = example::init();
    assert_order(&mut app, false);
    for (time, reversed) in [(0., true), (999., true), (1000., false), (2000., true)] {
        pin_time(Some(time));
        example::animate(&mut app);
        assert_order(&mut app, reversed);
        let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
        assert_eq!((width, height), (800, 500));
        for offset in [0, 400] {
            for (y, mask) in [(156, 7), (219, 4), (281, 2), (344, 1)] {
                for (x, bright) in [(79, reversed), (321, !reversed)] {
                    let start = 4 * (800 * y + offset + x);
                    for (i, channel) in pixels[start..start + 3].iter().enumerate() {
                        let lit = bright && mask & (1 << i) != 0;
                        assert!(
                            if lit { *channel > 245 } else { *channel <= 1 },
                            "time {time}, x {}, y {y}, channel {i}: {channel}",
                            x + offset
                        );
                    }
                }
            }
        }
    }
}
