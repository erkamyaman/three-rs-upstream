use std::rc::Rc;
use three_rs::materials::phong::SpotProjection;
use three_rs::materials::Side;
use three_rs::{
    plane_geometry, teapot_geometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef, PointLight,
    Scene, SpotLight, TextureLoader, Vector3,
};

pub struct Teapot {
    pub teapot: ObjectRef,
    pub point: ObjectRef,
    pub spot: ObjectRef,
}

impl Teapot {
    pub fn new(scene: &Scene, volume_layer: Option<u32>) -> Self {
        let white = || MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
        let mut porcelain = white();
        porcelain.side = Side::Double;
        let teapot = Mesh::new(Rc::new(teapot_geometry(0.8, 18)), porcelain);
        teapot.borrow_mut().cast_shadow = true;
        scene.add(&teapot);
        let floor = Mesh::new(Rc::new(plane_geometry(100., 100., 1, 1)), white());
        {
            let mut o = floor.borrow_mut();
            o.set_rotation(-std::f64::consts::FRAC_PI_2, 0., 0.);
            o.position.y = -3.;
            o.receive_shadow = true;
        }
        scene.add(&floor);

        let point = PointLight::new(Color::from_hex(0xf9bb50), 3., 100.);
        {
            let mut o = point.borrow_mut();
            o.position.set(0., 1.4, 0.);
            o.cast_shadow = true;
            if let Some(layer) = volume_layer {
                o.layers.enable(layer);
            }
        }
        scene.add(&point);
        let spot = SpotLight::new(Color::from_hex(0xffffff), 100.);
        let path = three_rs::testing::three_js_dir().join("examples/textures/colors.png");
        let map = TextureLoader::new().load(path).unwrap();
        {
            let mut o = spot.borrow_mut();
            o.position.set(2.5, 5., 2.5);
            o.cast_shadow = true;
            if let Some(layer) = volume_layer {
                o.layers.enable(layer);
            }
            let light = o.light_mut().unwrap();
            light.projection = Some(SpotProjection::Map(map));
            light.angle = std::f64::consts::FRAC_PI_6;
            light.penumbra = 1.;
            light.decay = 2.;
            light.distance = 0.;
            let shadow = light.shadow.as_mut().unwrap();
            shadow.map_size.set(1024., 1024.);
            shadow.camera.set_near(1.);
            shadow.camera.set_far(15.);
            shadow.focus = 1.;
            shadow.intensity = 0.98;
        }
        scene.add(&spot);
        Self {
            teapot,
            point,
            spot,
        }
    }

    pub fn update(&self, t: f64) {
        self.point.borrow_mut().position.set(
            (t * 0.7).sin() * 2.4,
            (t * 0.5).cos() * 2.4,
            (t * 0.3).cos() * 2.4,
        );
        self.spot.borrow_mut().position.x = (t * 0.3).cos() * 2.4;
        self.spot.look_at(&Vector3::new(0., 0., 0.));
        self.teapot.borrow_mut().set_rotation(0., t * 0.2, 0.);
    }
}
