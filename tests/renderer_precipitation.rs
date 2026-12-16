//! GPU checks for the snow and rain collisions that a first frame can miss.

#[path = "../examples/webgpu_compute_particles_rain.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_rain;
#[path = "../examples/webgpu_compute_particles_snow.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_snow;

fn gpu() -> std::sync::MutexGuard<'static, ()> {
    static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
    three_rs::testing::pin_time(Some(0.));
    GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

// The reference images do not show the hidden collision layer or the
// advancing ripple clock. Use two controlled particles and read their state.
fn precipitation_state(
    renderer: &mut three_rs::Renderer,
    first: &three_rs::nodes::tsl::StorageArray,
    second: &three_rs::nodes::tsl::StorageArray,
) -> Vec<f32> {
    use three_rs::nodes::tsl::{instance_index, instanced_array, vec4_join};
    use three_rs::nodes::{ComputeFlow, Type};
    let packed = instanced_array(2, Type::Vec4);
    let i = instance_index();
    let a = first.element(i.clone());
    let b = second.element(i.clone());
    let copy = ComputeFlow::new(
        vec![packed.element(i).assign(vec4_join(vec![a.y(), b.xyz()]))],
        2,
    );
    renderer.compute(&copy).unwrap();
    renderer.read_storage_buffer(&packed).unwrap()
}

#[test]
fn snow_lands_on_the_hidden_instances() {
    use three_rs::nodes::tsl::vec3;
    use three_rs::nodes::ComputeFlow;
    let _gpu = gpu();
    let mut app = webgpu_compute_particles_snow::init();
    // Place a resting flake at y=8 above the bare floor. Only the first
    // falling flake should land. Dropping positionNode from the override
    // would render every resting flake at the origin instead.
    let setup = ComputeFlow::new(
        vec![
            app.settled.element(6u32).assign(vec3(15., 8., 15.)),
            app.positions.element(0u32).assign(vec3(15., 7.5, 15.)),
            app.positions.element(1u32).assign(vec3(-15., 7.5, 15.)),
        ],
        1,
    );
    app.renderer.compute(&setup).unwrap();
    webgpu_compute_particles_snow::animate(&mut app);
    let state = precipitation_state(&mut app.renderer, &app.positions, &app.settled);
    assert_eq!(&state[..4], &[7.5, 15., 7.5, 15.]);
    assert!(state[4] < 7.5 && state[4] > 7.3, "free flake: {state:?}");
    assert_eq!(&state[5..], &[1000., 10000., 1000.]);
}

#[test]
fn rain_hits_the_box_and_ripples_age_until_the_box_moves() {
    use three_rs::nodes::tsl::vec3;
    use three_rs::nodes::ComputeFlow;
    let _gpu = gpu();
    let mut app = webgpu_compute_particles_rain::init();
    let setup = ComputeFlow::new(
        vec![
            app.positions.element(0u32).assign(vec3(20., 10., 0.)),
            app.positions.element(1u32).assign(vec3(20., 10., 25.)),
        ],
        1,
    );
    app.renderer.compute(&setup).unwrap();
    webgpu_compute_particles_rain::animate(&mut app);
    let state = precipitation_state(&mut app.renderer, &app.ripple_positions, &app.ripple_times);
    assert!((state[0] - 12.55).abs() < 0.01, "box hit: {state:?}");
    assert_eq!(state[1], 1.);
    assert_eq!((state[4], state[5]), (-1., 1000.));

    three_rs::testing::pin_time(Some(125.));
    webgpu_compute_particles_rain::animate(&mut app);
    let state = precipitation_state(&mut app.renderer, &app.ripple_positions, &app.ripple_times);
    assert_eq!(
        state[1], 1.5,
        "ripple age should increase by 4 times the frame delta"
    );
    app.box_position.z = 30.;
    three_rs::testing::pin_time(Some(225.));
    webgpu_compute_particles_rain::animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    let state = precipitation_state(&mut app.renderer, &app.ripple_positions, &app.ripple_times);
    assert_eq!(state[1], 1000., "unsupported ripple should disappear");
}
