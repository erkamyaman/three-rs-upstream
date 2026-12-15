use three_rs::{core::Clock, testing::pin_time};

#[test]
fn read_consumes_the_interval_and_stop_requires_restart() {
    pin_time(Some(20.));
    let mut clock = Clock::default();
    assert_eq!(clock.get_delta(), 0.);
    assert_eq!(clock.start_time, 20.);
    pin_time(Some(270.));
    assert_eq!(clock.get_elapsed_time(), 0.25);
    assert_eq!(clock.get_delta(), 0.);
    pin_time(Some(520.));
    clock.stop();
    pin_time(Some(820.));
    assert_eq!(clock.get_elapsed_time(), 0.5);
    assert!(!clock.auto_start && !clock.running);
    clock.start();
    assert_eq!(clock.get_elapsed_time(), 0.);
    assert_eq!(clock.old_time, 820.);
    let mut manual = Clock::new(false);
    assert_eq!(manual.get_delta(), 0.);
    assert!(!manual.running);
    pin_time(None);
}
