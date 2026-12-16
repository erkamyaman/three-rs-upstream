//! webgpu_lightprobes_sponza.html. Run node tools/prepare-sponza.mjs first.
//! Camera-relative cascades illuminate the main view. The progressive bake
//! uses a single, static directional shadow fitted to all shadow casters.
use std::f64::consts::FRAC_PI_2;
use three_rs::addons::controls::{FirstPersonControls, OrbitControls};
use three_rs::addons::light_probe_grid::LightProbeGrid;
use three_rs::addons::objects::SkyMesh;
use three_rs::addons::sun_shadow::SunShadowNode;
use three_rs::{
    Color, DirectionalLight, ObjectRef, PerspectiveCamera, Renderer, Scene, Timer, Vector3,
};
#[path = "shared/sponza.rs"]
mod sponza;

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: FirstPersonControls,
    pub sky: SkyMesh,
    pub model: ObjectRef,
    pub sun: ObjectRef,
    pub probes: LightProbeGrid,
    pub next_probe: u32,
    pub pass: u32,
    pub bounces: u32,
    pub probe_far: f64,
    pub helper: ObjectRef,
    shadow: SunShadowNode,
    bake_light: ObjectRef,
    center: Vector3,
    radius: f64,
    previous: Option<LightProbeGrid>,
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
    } = sponza::load(INNER_WIDTH, INNER_HEIGHT, true);
    renderer.set_pixel_ratio(DPR);
    sky.cloud_speed.set(vec![0.]);
    sky.show_sun_disc.set(vec![0.]);
    let size = bounds.get_size();
    let probe_far = 2. * size.x.max(size.y).max(size.z);
    let sun = DirectionalLight::new(Color::from_hex(0xfff2dc), 100.);
    let shadow = {
        let mut object = sun.borrow_mut();
        object.cast_shadow = true;
        let source = object.light_mut().unwrap().shadow.as_mut().unwrap();
        source.camera.set_far(50.);
        let shadow = SunShadowNode::new(0, source, 2048);
        source.shadow_node = Some(shadow.node());
        shadow
    };
    scene.add(&sun);
    // LightProbeGridUtils.replaceSunLights: the camera changes for every
    // probe face. Freeze the caster sphere instead of the view-dependent fit.
    let sphere = bounds.get_bounding_sphere();
    let radius = sphere.radius.max(1.);
    let center = sphere.center;
    let bake_light = DirectionalLight::new(Color::from_hex(0xfff2dc), 100.);
    {
        let mut object = bake_light.borrow_mut();
        object.cast_shadow = true;
        object.visible = false;
        let light = object.light_mut().unwrap();
        let target = light.target.as_ref().unwrap();
        target.borrow_mut().position = center;
        scene.add(target);
        let source = light.shadow.as_mut().unwrap();
        source.map_size.set(2048., 2048.);
        source.camera.set_bounds(-radius, radius, radius, -radius);
        source.camera.set_near(radius * 0.5);
        source.camera.set_far(radius * 3.5);
        source.camera.update_projection_matrix();
    }
    scene.add(&bake_light);
    let probes = LightProbeGrid::new(
        Vector3::new(-0.5, 6., -0.3),
        Vector3::new(21., 11., 9.),
        [10, 7, 7],
        0.,
    );
    scene.add(&probes.light);
    let helper = probes.helper(0.2);
    helper.borrow_mut().visible = false;
    scene.add(&helper);
    let mut app = App {
        renderer,
        scene,
        camera,
        controls,
        sky,
        model,
        sun,
        shadow,
        bake_light,
        center,
        radius,
        probe_far,
        probes,
        helper,
        next_probe: 0,
        pass: 0,
        bounces: 1,
        previous: None,
        timer: Timer::new(),
    };
    app.set_sun(-75., 60., 100.);
    app
}

impl App {
    pub fn reset(&mut self) {
        self.next_probe = 0;
        self.pass = 0;
        self.previous = None;
    }
    pub fn set_sun(&mut self, azimuth: f64, elevation: f64, intensity: f64) {
        let mut direction = Vector3::default();
        direction.set_from_spherical_coords(
            1.,
            FRAC_PI_2 - elevation.to_radians(),
            azimuth.to_radians(),
        );
        self.sun.borrow_mut().position = direction;
        self.sky.sun_position.set(direction.to_array().to_vec());
        self.bake_light.borrow_mut().position = self.center;
        self.bake_light
            .borrow_mut()
            .position
            .add_scaled_vector(&direction, self.radius * 2.);
        for obj in [&self.sun, &self.bake_light] {
            obj.borrow_mut().light_mut().unwrap().light.intensity = intensity;
        }
        self.reset();
    }
    pub fn set_shadows(&mut self, enabled: bool) {
        self.renderer.shadow_map_enabled = enabled;
        self.sun.borrow_mut().cast_shadow = enabled;
        self.reset();
    }
    pub fn set_probe_size(&mut self, radius: f64) {
        let visible = self.helper.borrow().visible;
        self.scene.remove(&self.helper);
        self.helper = self.probes.helper(radius);
        self.helper.borrow_mut().visible = visible;
        self.scene.add(&self.helper);
    }
    pub fn set_grid(
        &mut self,
        center: Vector3,
        size: Vector3,
        resolution: [u32; 3],
        helper_radius: f64,
    ) {
        let visible = self.probes.light.borrow().visible;
        self.scene.remove(&self.probes.light);
        self.probes = LightProbeGrid::new(center, size, resolution, 0.);
        self.probes.light.borrow_mut().visible = visible;
        self.scene.add(&self.probes.light);
        self.set_probe_size(helper_radius);
        self.reset();
    }
    fn update_probes(&mut self) {
        if self.pass > self.bounces {
            return;
        }
        let count = self.probes.resolution().iter().product::<u32>();
        let end = (self.next_probe + 4).min(count);
        if self.pass > 0 && self.next_probe == 0 {
            self.previous = Some(self.probes.snapshot(&mut self.renderer).unwrap());
        }
        if let Some(previous) = &self.previous {
            self.scene.add(&previous.light);
        }
        let show = self.helper.borrow().visible;
        self.helper.borrow_mut().visible = false;
        let replace = self.sun.borrow().cast_shadow;
        self.sun.borrow_mut().visible = !replace;
        self.bake_light.borrow_mut().visible = replace;
        let result = self.probes.bake_range(
            &mut self.renderer,
            &mut self.scene,
            32,
            0.05,
            self.probe_far,
            self.next_probe..end,
        );
        self.sun.borrow_mut().visible = true;
        self.bake_light.borrow_mut().visible = false;
        self.helper.borrow_mut().visible = show;
        if let Some(previous) = &self.previous {
            self.scene.remove(&previous.light);
        }
        result.unwrap();
        self.next_probe = end;
        if end == count {
            self.next_probe = 0;
            self.pass += 1;
        }
    }
}

pub fn animate(app: &mut App) {
    let delta = app.timer.update().get_delta();
    app.controls.update(&app.camera.node, delta);
    app.update_probes();
    app.camera.update_matrix_world();
    if app.renderer.shadow_map_enabled && app.sun.borrow().cast_shadow {
        {
            let light = app.sun.borrow();
            app.shadow.update(
                &app.camera,
                light.light().unwrap().shadow.as_ref().unwrap(),
                light.position,
            );
        }
        app.shadow.render_maps(&mut app.renderer, &mut app.scene);
    }
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(_: &mut App) -> Option<&mut OrbitControls> {
    None
}
pub fn controls_and_camera(_: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    None
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_lightprobes_sponza.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
