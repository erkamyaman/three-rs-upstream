//! webgpu_vxgi_sponza.html. Prepare the pinned glTF before running with
//! node tools/prepare-sponza.mjs. The procedural sky is outside the volume.
use std::cell::{RefCell, RefMut};
use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::addons::objects::SkyMesh;
use three_rs::{
    AmbientLight, Color, DirectionalLight, ObjectRef, PerspectiveCamera, Renderer, Scene, Timer,
    Vector3,
};
mod sponza {
    include!("shared/sponza.rs");
}
pub mod vxgi {
    include!("shared/vxgi.rs");
}
use vxgi::Pipeline;
/// Inspect the lighting components without rebuilding scene resources.
pub fn key(app: &mut App, key: &str) {
    use vxgi::Output;
    app.pipeline.output = match key {
        "1" => Output::Combined,
        "2" => Output::Direct,
        "3" => Output::Indirect,
        "4" => Output::Occlusion,
        "5" => {
            let mut settings = app.pipeline.gi.settings();
            settings.directional_radiance = !settings.directional_radiance;
            app.pipeline.gi.set_settings(settings);
            return;
        }
        _ => return,
    };
}

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: Rc<RefCell<PerspectiveCamera>>,
    pub scene: Rc<RefCell<Scene>>,
    pub controls: FirstPersonControls,
    pub sky: SkyMesh,
    pub model: ObjectRef,
    pub light: ObjectRef,
    pub pipeline: Pipeline,
    target: Vector3,
    distance: f64,
    timer: Timer,
}

pub fn init() -> App {
    let sponza::Atrium {
        mut renderer,
        scene,
        camera,
        controls,
        sky,
        model,
        bounds,
    } = sponza::load(INNER_WIDTH, INNER_HEIGHT, false);
    renderer.start_animation_clock();
    let extent = bounds.get_size();
    let mut target = bounds.get_center();
    target.y += extent.y * 0.2;
    let distance = extent.x.max(extent.z);
    let light = DirectionalLight::new(Color::from_hex(0xfff2dc), 100.);
    {
        let mut o = light.borrow_mut();
        o.cast_shadow = true;
        let l = o.light_mut().unwrap();
        scene.add(l.target.as_ref().unwrap());
        let shadow = l.shadow.as_mut().unwrap();
        shadow.map_size.set(2048., 2048.);
        let h = distance * 0.7;
        shadow.camera.set_bounds(-h, h, h, -h);
        shadow.camera.set_near(0.1);
        shadow.camera.set_far(extent.y * 4.);
        shadow.camera.update_projection_matrix();
    }
    scene.add(&light);
    scene.add(&AmbientLight::new(Color::from_hex(0xffffff), 0.5));
    let scene = Rc::new(RefCell::new(scene));
    let camera = Rc::new(RefCell::new(camera));
    let pipeline = Pipeline::new(
        scene.clone(),
        camera.clone(),
        model.clone(),
        light.clone(),
        128,
    );
    let mut settings = pipeline.gi.settings();
    settings.gi_intensity = 1.5;
    pipeline.gi.set_settings(settings);
    let mut app = App {
        renderer,
        camera,
        scene,
        controls,
        sky,
        model,
        light,
        pipeline,
        target,
        distance,
        timer: Timer::new(),
    };
    app.set_sun(135., 55., 100.);
    app
}

impl App {
    pub fn set_sun(&mut self, azimuth: f64, elevation: f64, intensity: f64) {
        let mut sun = Vector3::default();
        sun.set_from_spherical_coords(1., FRAC_PI_2 - elevation.to_radians(), azimuth.to_radians());
        self.sky.sun_position.set(sun.to_array().to_vec());
        let mut o = self.light.borrow_mut();
        o.position = self.target;
        o.position.add_scaled_vector(&sun, self.distance);
        let l = o.light_mut().unwrap();
        l.light.intensity = intensity;
        let target = l.target.as_ref().unwrap();
        target.borrow_mut().position = self.target;
        target.update_matrix_world(true);
    }
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.borrow().node, delta);
    app.pipeline.render(&mut app.renderer);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    let mut camera = app.camera.borrow_mut();
    camera.aspect = width / height;
    camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}
pub fn controls(_: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(
    _: &mut App,
) -> Option<(&mut OrbitControls, RefMut<'_, PerspectiveCamera>)> {
    None
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, data) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_vxgi_sponza.png".into());
    three_rs::testing::write_png(&path, width, height, &data);
}
