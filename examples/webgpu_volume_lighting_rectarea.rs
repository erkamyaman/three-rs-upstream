//! webgpu_volume_lighting_rectarea.html. Three rotating emitters light both
//! the solid scene and a depth-limited, jittered volume via LTC.
mod volume {
    include!("shared/volume.rs");
}
mod blur {
    include!("shared/volume_blur.rs");
}
pub use blur::*;
use three_rs::{Renderer, Scene};
pub const DPR: f64 = volume::DPR;
pub const INNER_HEIGHT: f64 = volume::INNER_HEIGHT;
pub const INNER_WIDTH: f64 = volume::INNER_WIDTH;

pub mod rect_area {
    include!("shared/rect_area.rs");
}
use std::rc::Rc;
use three_rs::materials::Side;
use three_rs::nodes::tsl::{checker, uv};
use three_rs::{
    box_geometry, plane_geometry, torus_knot_geometry, Color, Mesh, MeshBasicNodeMaterial,
    MeshStandardNodeMaterial, ObjectRef, RectAreaLight, Timer,
};

const RECT: bool = true;
pub struct Objects {
    pub lights: [ObjectRef; 3],
    timer: Timer,
}
fn objects(renderer: &Renderer, scene: &Scene) -> Objects {
    let tables = rect_area::textures(renderer);
    let lights = [(-5., 0xff0000), (0., 0x00ff00), (5., 0x0000ff)].map(|(x, hex)| {
        let color = Color::from_hex(hex);
        let light = RectAreaLight::new(color, 5., 4., 10., &tables);
        light.borrow_mut().position.set(x, 6., 5.);
        light.borrow_mut().layers.enable(VOLUME_LAYER);
        scene.add(&light);
        let panel = Rc::new(plane_geometry(4., 10., 1, 1));
        let mut front = MeshBasicNodeMaterial::new();
        front.color = color;
        front.side = Side::Back;
        let back = MeshStandardNodeMaterial::standard(Color::from_hex(0x111111), 1., 0.);
        let backside = Mesh::new(panel.clone(), back);
        backside.borrow_mut().position.z = 0.08;
        let frontside = Mesh::new(panel, front);
        frontside.borrow_mut().position.z = 0.01;
        light.add(&backside);
        light.add(&frontside);
        light
    });
    let mut floor = MeshStandardNodeMaterial::standard(Color::from_hex(0x444444), 1., 0.);
    floor.roughness_node = Some(checker(uv().mul(400.)));
    scene.add(&Mesh::new(
        Rc::new(box_geometry(2000., 0.1, 2000., 1, 1, 1)),
        floor,
    ));
    let knot = Mesh::new(
        Rc::new(torus_knot_geometry(1.5, 0.5, 200, 16, 2., 3.)),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0., 0.),
    );
    knot.borrow_mut().position.set(0., 5.5, 0.);
    scene.add(&knot);
    Objects {
        lights,
        timer: Timer::new(),
    }
}

pub fn animate(app: &mut App) {
    let dt = app.objects.timer.update().get_delta();
    for (light, speed) in app.objects.lights.iter().zip([-1., 0.5, 1.]) {
        let mut object = light.borrow_mut();
        let r = object.rotation;
        object.set_rotation(r.x, r.y + speed * dt, r.z);
    }
    blur::render(app);
}
fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_volume_lighting_rectarea.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
}
