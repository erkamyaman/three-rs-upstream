//! The pinned first frame does not yet draw any links. Read both storage
//! attributes after a real step, including alpha decay and changing spawn rates.

#[path = "../examples/webgpu_tsl_vfx_linkedparticles.rs"]
#[allow(dead_code)]
mod page;

#[test]
fn spawned_particles_move_link_and_expire() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = page::init();
    page::animate(&mut app);
    let lit = |app: &mut page::App| {
        let (_, _, rgba) = app.renderer.read_canvas_pixels().unwrap();
        rgba.as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3].iter().any(|v| *v > 100))
            .count()
    };
    let first_frame = lit(&mut app);
    let initial = app.renderer.read_storage_buffer(&app.positions).unwrap();
    for (i, p) in initial.as_chunks::<4>().0.iter().enumerate() {
        assert_eq!(p[3], if i < 5 { 1. } else { -1. });
    }
    // With turbulence disabled the first step is a known 1% velocity decay.
    app.amplitude.set(vec![0.]);
    let velocity = app.renderer.read_storage_buffer(&app.velocities).unwrap();
    page::set_spawn_count(&mut app, 1);
    three_rs::testing::pin_time(Some(100.));
    page::animate(&mut app);
    let moved = app.renderer.read_storage_buffer(&app.positions).unwrap();
    for i in 0..3 {
        let want = initial[i] + velocity[i] * 0.99 * 0.01;
        assert!((moved[i] - want).abs() < 1e-5);
    }
    assert!((moved[3] - 0.98).abs() < 1e-5);
    assert!(moved[20..23].iter().all(|v| v.is_finite()));
    assert_eq!(moved[23], 1.);
    assert_eq!(moved[27], -1.);
    let vertices = app
        .renderer
        .read_storage_buffer(&app.link_positions)
        .unwrap();
    let colors = app.renderer.read_storage_buffer(&app.link_colors).unwrap();
    assert_eq!(vertices[0], moved[0]);
    assert!((vertices[1] - moved[1] - 0.005).abs() < 1e-5);
    assert!((vertices[5] - moved[1] + 0.005).abs() < 1e-5);
    // The first link ends at the nearest other live particle after motion.
    let nearest = moved[4..20]
        .as_chunks::<4>()
        .0
        .iter()
        .min_by(|a, b| {
            let d = |p: &[f32; 4]| (0..3).map(|i| (p[i] - moved[i]).powi(2)).sum::<f32>();
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    assert_eq!(vertices[8], nearest[0]);
    assert_eq!(vertices[10], nearest[2]);
    assert!((colors[3] - 0.98f32.powf(0.8)).abs() < 1e-5);
    assert_eq!(colors[5 * 32 + 3], 0.);
    // The page spawns after the link pass. On frame one there are no
    // segments, and the age curve at full lifetime gives zero brightness.
    // Require visible output too, independently of the storage checks.
    page::set_spawn_count(&mut app, 100);
    three_rs::testing::pin_time(Some(125.));
    page::animate(&mut app);
    three_rs::testing::pin_time(Some(180.));
    page::animate(&mut app);
    assert!(lit(&mut app) > first_frame, "no visible particles or links");
    app.particle_lifetime.set(vec![0.01]);
    three_rs::testing::pin_time(Some(300.));
    page::animate(&mut app);
    let colors = app.renderer.read_storage_buffer(&app.link_colors).unwrap();
    assert!(colors[..5 * 32]
        .as_chunks::<4>()
        .0
        .iter()
        .all(|c| c[3] == 0.));
}
