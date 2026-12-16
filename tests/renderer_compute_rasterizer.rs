//! Check the two real indirect queues and visibility buffer, independently
//! of the stored JPEG. A disabled draw path must change the rendered image.
#[path = "../examples/webgpu_compute_rasterizer.rs"]
#[allow(dead_code)]
mod page;
use three_rs::testing::pin_time;

fn frame(app: &mut page::App) -> Vec<u8> {
    page::animate(app);
    app.renderer.read_canvas_pixels().unwrap().2
}

fn changed(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .filter(|(a, b)| a.abs_diff(**b) > 32)
        .count()
}

#[test]
fn visible_chunks_feed_compute_and_large_boxes_feed_hardware() {
    pin_time(Some(0.));
    let mut app = page::init();
    let first = frame(&mut app);
    let n = app
        .renderer
        .read_storage_buffer_u32(&app.buffers.work_count)
        .unwrap()[0];
    let dispatch = app.renderer.read_indirect_buffer(&app.dispatch).unwrap();
    println!("{n} visible meshlets, dispatch {dispatch:?}");
    assert!((65536..2_820_000).contains(&n));
    assert_eq!(dispatch, [65535, n.div_ceil(65535), 1]);
    let hardware = app
        .renderer
        .read_storage_buffer_u32(&app.buffers.hardware)
        .unwrap();
    let draw = app.renderer.read_indirect_buffer(&app.draw).unwrap();
    println!("hardware {draw:?}");
    assert!((1..100_000).contains(&hardware[0]));
    assert_eq!(draw, [hardware[0] * 3, 1, 0, 0]);
    assert!(hardware[1..=hardware[0] as usize]
        .iter()
        .all(|payload| payload >> 14 < 160_000));
    let (t, i) = page::visibility(&app);
    let (t, i) = (t.clone(), i.clone());
    let triangles = app.renderer.read_storage_buffer_u32(&t).unwrap();
    let instances = app.renderer.read_storage_buffer_u32(&i).unwrap();
    let covered = triangles.iter().filter(|word| **word >> 14 != 0).count();
    println!("covered {covered}");
    assert!((30_000..340_000).contains(&covered));
    assert!(instances.iter().all(|word| (word & 0x3ffff) < 160_000));
    assert!(instances.iter().any(|word| word >> 18 != 0));
    let combined = frame(&mut app);
    app.mode = page::Mode::Software;
    let software = frame(&mut app);
    app.mode = page::Mode::Hardware;
    let hw = frame(&mut app);
    println!(
        "sw {} hw {}",
        changed(&combined, &software),
        changed(&combined, &hw)
    );
    assert!(changed(&combined, &software) > 1000);
    assert!(changed(&combined, &hw) > 30000);
    app.mode = page::Mode::Both;
    app.texture_mode.set(vec![1.]);
    let texture = frame(&mut app);
    assert!(changed(&first, &texture) > 30000);
    page::resize(&mut app, 360., 240.);
    assert_eq!(frame(&mut app).len(), 360 * 240 * 4);
    assert_eq!(page::visibility(&app).0.count(), 360 * 240);
    pin_time(None);
}
