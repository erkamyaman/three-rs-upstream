//! CLI help and invalid input must work without a window, GPU or asset checkout.

#![cfg(not(target_arch = "wasm32"))]

use std::process::Command;

fn viewer(args: &[&str], expected: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_viewer"))
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(expected), "{args:?} {stderr}");
    assert!(!stderr.contains("panicked"), "{args:?} {stderr}");
    if expected == 0 {
        String::from_utf8(output.stdout).unwrap()
    } else {
        stderr.into_owned()
    }
}

#[test]
fn help_and_list_work_without_a_gpu() {
    let help = viewer(&["--help"], 0);
    assert_eq!(help, viewer(&["-h"], 0));
    assert!(help.contains("shadowmap --time 0 --screenshot"));
    assert!(viewer(&["--list"], 0).contains("webgpu_shadowmap"));
}

#[test]
fn missing_asset_points_to_the_checkout_before_starting_the_gpu() {
    for (scene, missing) in [
        ("materials_basic", "pisa"),
        ("water", "pool.glb"),
        ("postprocessing_sss", "nemetona.glb"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_viewer"))
            .env("THREE_JS_DIR", env!("CARGO_TARGET_TMPDIR"))
            .args([scene, "--headless"])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(!error.contains("panicked"), "{error}");
        assert!(error.contains("THREE_JS_DIR"), "{error}");
        assert!(error.contains(missing), "{error}");
    }
}

#[test]
fn no_home_or_checkout_gives_an_actionable_asset_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_viewer"))
        .env_remove("HOME")
        .env_remove("THREE_JS_DIR")
        .args(["water", "--headless"])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{error}");
    assert!(error.contains("pool.glb"), "{error}");
    assert!(error.contains("THREE_JS_DIR"), "{error}");
    assert!(!error.contains("panicked"), "{error}");
}

#[test]
fn invalid_arguments_name_the_problem_before_rendering() {
    for (args, message) in [
        (&["--frames"][..], "--frames"),
        (&["--headless", "--frames", "0"], "--frames"),
        (&["--width", "-1"], "--width"),
        (&["--height", "4294967295"], "--height"),
        (&["--orbit", "1"], "--orbit"),
        (&["--pan", "-1", "inf"], "--pan"),
        (&["--time", "NaN"], "--time"),
        (&["--time", "1e308"], "--time"),
        (&["--times", "0,,1"], "--times"),
        (&["--times", "0,0"], "duplicate"),
        (&["--time", "0", "--times", "1,2"], "either"),
        (&["--screenshot", "--headless"], "--screenshot"),
        (&["--screenshot", "."], "directory"),
        (&["--width", "2", "--width", "3"], "--width"),
        (&["--list", "--headless"], "--list"),
        (&["shadowmap", "7"], "one example"),
        (&["9999"], "--list"),
        (&["--mystery"], "--mystery"),
    ] {
        assert!(viewer(args, 2).contains(message), "{args:?}");
    }
}

#[test]
fn window_mode_does_not_discard_headless_options() {
    for args in [
        &["--frames", "4"][..],
        &["--time", "0"],
        &["--times", "0,1"],
        &["--orbit", "-1", "2"],
        &["--pan", "5", "-3"],
        &["--zoom", "-2"],
    ] {
        assert!(
            viewer(args, 2).contains("--headless or --screenshot"),
            "{args:?}"
        );
    }
}
