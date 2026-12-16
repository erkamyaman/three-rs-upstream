//! A moving or resized light list must change the BRDF output without
//! recompiling the program of a previously visible object.
use std::rc::Rc;
use three_rs::addons::dynamic_lighting::DynamicPointLights;
use three_rs::{
    plane_geometry, Color, Mesh, MeshStandardNodeMaterial, OrthographicCamera, PointLight,
    Renderer, RendererParameters, Scene,
};

#[test]
fn point_light_batch_is_live_bounded_and_cache_stable() {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_size(16., 16.);
    renderer.dynamic_point_lights = Some(DynamicPointLights::new(2));
    let mut camera = OrthographicCamera::new(-1., 1., 1., -1., 0.1, 10.);
    camera.object.position.z = 4.;
    let scene = Scene::new();
    scene.add(&Mesh::new(
        Rc::new(plane_geometry(2., 2., 1, 1)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0.8, 0.),
    ));
    let [red, green, blue] = [0xff0000, 0x00ff00, 0x0000ff].map(|hex| {
        let light = PointLight::new(Color::from_hex(hex), 1., 0.);
        light.borrow_mut().position.z = 1.;
        light
    });
    let mut render = |renderer: &mut Renderer, n: usize, warm: bool| {
        renderer.render(&scene, &mut camera);
        if let Some(batch) = &renderer.dynamic_point_lights {
            assert_eq!(batch.count(), n);
        }
        if warm {
            assert_eq!(renderer.info().build.programs_compiled, 0);
            assert_eq!(renderer.info().build.pipelines_built, 0);
        }
        let (_, _, pixels) = renderer.read_canvas_pixels().unwrap();
        let offset = (8 * 16 + 8) * 4;
        [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
    };
    scene.add(&red);
    let one = render(&mut renderer, 1, false);
    assert!(one[0] > 100 && one[1] == 0 && one[2] == 0);
    scene.add(&green);
    let two = render(&mut renderer, 2, true);
    assert_eq!(two, [one[0], one[0], 0]);
    scene.add(&blue);
    assert_eq!(render(&mut renderer, 2, true), two);
    scene.remove(&red);
    assert_eq!(render(&mut renderer, 2, true), [0, one[0], one[0]]);
    green.borrow_mut().position.z = 2.;
    let moved = render(&mut renderer, 2, true);
    assert!(moved[1] > 0 && moved[1] < one[0]);
    assert_eq!(moved[2], one[0]);
    green.borrow_mut().light_mut().unwrap().distance = 1.;
    assert_eq!(render(&mut renderer, 2, true), [0, 0, one[0]]);
    scene.remove(&green);
    scene.remove(&blue);
    assert_eq!(render(&mut renderer, 0, true), [0; 3]);
    // Use the ordinary, unrolled point light shader as an independent control.
    scene.add(&red);
    renderer.dynamic_point_lights = None;
    assert_eq!(render(&mut renderer, 1, false), one);
}
