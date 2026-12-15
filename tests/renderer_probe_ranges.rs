//! Progressive SH bake, including the read-only input to a second bounce.
use three_rs::addons::light_probe_grid::LightProbeGrid;
use three_rs::{Background, Color, OrthographicCamera, Renderer, Scene, Vector3};

#[test]
fn probe_bake_advances_x_then_z_then_y_and_freezes_previous_pass() {
    let mut renderer = Renderer::new(Default::default()).unwrap();
    renderer.set_size(64., 64.);
    let mut scene = Scene::new();
    let grid = LightProbeGrid::new(Vector3::default(), Vector3::new(2., 2., 2.), [2; 3], 0.);
    scene.add(&grid.light);
    scene.background = Some(Background::Color(Color::from_hex(0xff0000)));
    assert!(grid
        .bake_range(&mut renderer, &mut scene, 4, 0.1, 10., 7..9)
        .is_err());
    grid.bake_range(&mut renderer, &mut scene, 4, 0.1, 10., 2..3)
        .unwrap();
    let previous = grid.snapshot(&mut renderer).unwrap();
    scene.background = Some(Background::Color(Color::from_hex(0x0000ff)));
    grid.bake_range(&mut renderer, &mut scene, 4, 0.1, 10., 3..4)
        .unwrap();
    assert!(grid.light.borrow().visible);
    let mut camera = OrthographicCamera::new(-2., 2., 2., -2., 0.1, 10.);
    camera.object.position.z = 5.;
    let mut render = |volume: &LightProbeGrid| {
        let display = Scene::new();
        display.add(&volume.helper(0.35));
        renderer.render(&display, &mut camera);
        let pixels = renderer.read_canvas_pixels().unwrap().2;
        let pixel = |x: usize, y: usize| {
            let offset = 4 * (64 * y + x);
            [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
        };
        [pixel(16, 48), pixel(48, 48), pixel(16, 16), pixel(48, 16)]
    };
    // The front, bottom row is Z=1,Y=0. Back probes are occluded.
    let old = render(&previous);
    let new = render(&grid);
    assert_eq!(old, [[255, 0, 0], [0; 3], [0; 3], [0; 3]]);
    assert_eq!(new, [[255, 0, 0], [0, 0, 255], [0; 3], [0; 3]]);
}
