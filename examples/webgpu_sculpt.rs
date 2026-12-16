//! webgpu_sculpt.html. Paint on a welded icosahedron with adaptive topology,
//! or orbit when the primary pointer misses the surface.
#[path = "shared/sculptor.rs"]
mod sculptor;
use sculptor::Hit;
pub use sculptor::{Sculptor, Tool};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::{circle_geometry, icosahedron_geometry, ring_geometry};
use three_rs::materials::Side;
use three_rs::math::Ray;
use three_rs::{
    AmbientLight, Background, Color, DirectionalLight, Group, Mesh, MeshBasicNodeMaterial,
    MeshStandardNodeMaterial, ObjectRef, PerspectiveCamera, Quaternion, Renderer,
    RendererParameters, Scene, Vector2, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub sculptor: Sculptor,
    pub mesh: ObjectRef,
    pub cursor: ObjectRef,
    ring: ObjectRef,
    dot: ObjectRef,
    stroke: Option<Hit>,
    last: Vector2,
    hover: Option<Vector2>,
    topology: u64,
}

pub fn init() -> App {
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    let mut scene = Scene::new();
    scene.background = Some(Background::Color(Color::from_hex(0x222222)));
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.1, 100.);
    camera.node.borrow_mut().position.set(0., 0., 4.);
    scene.add(&AmbientLight::new(Color::from_hex(0x404040), 1.));
    let key = DirectionalLight::new(Color::from_hex(0xffffff), 2.);
    key.borrow_mut().position.set(1., 1.5, 2.);
    scene.add(&key);
    let fill = DirectionalLight::new(Color::from_hex(0x88aaff), 0.5);
    fill.borrow_mut().position.set(-1., -0.5, -1.);
    scene.add(&fill);
    let sculptor = Sculptor::new(&icosahedron_geometry(1., 50));
    let mesh = Mesh::new(
        Rc::new(sculptor.geometry()),
        MeshStandardNodeMaterial::standard(Color::from_hex(0xcc6644), 0.4, 0.1),
    );
    scene.add(&mesh);
    let mut controls = OrbitControls::new(&mut camera);
    controls.enable_damping = true;
    controls.damping_factor = 0.1;
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    let mut marker = MeshBasicNodeMaterial::new();
    marker.color = Color::from_hex(0xcc0000);
    marker.side = Side::Double;
    marker.depth_test = false;
    marker.depth_write = false;
    let ring = Mesh::new(Rc::new(ring_geometry(0.95, 1., 48, 1)), marker.clone());
    let dot = Mesh::new(Rc::new(circle_geometry(1., 16)), marker);
    let cursor = Group::new();
    cursor.add(&ring).add(&dot);
    for obj in [&cursor, &ring, &dot] {
        obj.borrow_mut().render_order = 1.;
    }
    cursor.borrow_mut().visible = false;
    scene.add(&cursor);
    App {
        renderer,
        scene,
        camera,
        controls,
        topology: sculptor.topology,
        sculptor,
        mesh,
        cursor,
        ring,
        dot,
        stroke: None,
        last: Vector2::default(),
        hover: None,
    }
}

impl App {
    pub fn set_wireframe(&mut self, enabled: bool) {
        let mut object = self.mesh.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        material.wireframe = enabled;
        material.set_needs_update();
    }
    pub fn export_glb(&self) -> Vec<u8> {
        self.sculptor.export_glb(
            self.mesh
                .borrow()
                .mesh()
                .unwrap()
                .material
                .as_ref()
                .unwrap(),
        )
    }
    pub fn is_sculpting(&self) -> bool {
        self.stroke.is_some()
    }
    fn unproject(&self, p: Vector2, z: f64) -> Vector3 {
        let (width, height) = self.renderer.size();
        let mut v = Vector3::new(2. * p.x / width - 1., 1. - 2. * p.y / height, z);
        v.unproject(&self.camera);
        v
    }
    fn ray(&self, p: Vector2) -> Ray {
        let near = self.unproject(p, 0.);
        let mut direction = self.unproject(p, 0.1);
        direction.sub(&near).normalize();
        Ray::new(near, direction)
    }
    fn radius(&self, point: Vector3) -> f64 {
        let mut offset = point;
        offset.project(&self.camera);
        offset.x += 2. * self.sculptor.size / self.renderer.size().0;
        offset.unproject(&self.camera);
        point.distance_to(&offset)
    }
    fn sample(&self, p: Vector2) -> Option<Hit> {
        let mut hit = self.sculptor.pick(&self.ray(p), 0.)?;
        hit.radius = self.radius(hit.point);
        Some(hit)
    }
    fn cursor_at(&self, p: Vector2) {
        let hovering = !self.is_sculpting();
        let hit = self.stroke.or_else(|| self.sample(p));
        let (position, rotation, radius) = if let Some(hit) = hit {
            let mut q = Quaternion::default();
            q.set_from_unit_vectors(&Vector3::new(0., 0., 1.), &hit.normal);
            (hit.point, q, hit.radius)
        } else {
            let point = self.unproject(p, 0.5);
            (
                point,
                self.camera.node.get_world_quaternion(),
                self.radius(point),
            )
        };
        let mut group = self.cursor.borrow_mut();
        group.position = position;
        group.set_rotation_from_quaternion(&rotation);
        group.scale.set_scalar(radius);
        group.visible = true;
        self.ring.borrow_mut().visible = hovering;
        self.dot
            .borrow_mut()
            .scale
            .set_scalar(2.5 / self.sculptor.size);
        let color = Color::from_hex(if hit.is_some() && hovering {
            0xcc0000
        } else {
            0xcc6600
        });
        for mesh in [&self.ring, &self.dot] {
            mesh.borrow_mut()
                .mesh_mut()
                .unwrap()
                .material
                .as_mut()
                .unwrap()
                .color = color;
        }
    }
    fn sync(&mut self) {
        let mut object = self.mesh.borrow_mut();
        let mesh = object.mesh_mut().unwrap();
        if self.topology != self.sculptor.topology {
            mesh.geometry = Rc::new(self.sculptor.geometry());
            self.topology = self.sculptor.topology;
            return;
        }
        // Reuse GPU buffers when the stroke only moves existing vertices.
        for (name, values) in [
            ("position", &self.sculptor.positions),
            ("normal", &self.sculptor.normals),
        ] {
            let attribute = mesh.geometry.get_attribute(name).unwrap();
            let mut array = attribute.array_mut();
            for (output, &v) in array.as_chunks_mut::<3>().0.iter_mut().zip(values) {
                let v = if name == "normal" { v.normalized() } else { v };
                *output = v.to_array().map(|x| x as f32);
            }
            attribute.set_needs_update();
        }
    }
}

pub fn pointer_down(app: &mut App, x: f64, y: f64) -> bool {
    if app.is_sculpting() {
        return false;
    }
    app.camera.update_matrix_world();
    app.last.set(x, y);
    app.stroke = app.sample(app.last);
    app.controls.enabled = app.stroke.is_none();
    if app.stroke.is_some() {
        app.hover = Some(app.last);
        app.cursor_at(app.last);
    } else {
        pointer_leave(app);
    }
    app.is_sculpting()
}

fn stroke(app: &mut App, p: Vector2) {
    let mut hit = app.stroke.unwrap();
    if app.sculptor.tool == Tool::Scale {
        let delta = p.x - app.last.x;
        app.last = p;
        if delta != 0. {
            app.sculptor.stamp(hit, Vector3::ZERO, delta);
            app.sync();
        }
        return;
    }
    let drag = app.sculptor.tool == Tool::Drag;
    let distance = p.distance_to(&app.last);
    let spacing = app.sculptor.size.clamp(5., 500.) * 0.15;
    if distance == 0. || (!drag && distance <= spacing) {
        return;
    }
    let count = ((distance / spacing).floor() as usize).clamp(1, 512);
    let mut changed = false;
    for i in 1..=count {
        let mut current = app.last;
        current.lerp(&p, i as f64 / count as f64);
        let mut displacement = Vector3::ZERO;
        if drag {
            let ray = app.ray(current);
            let next = ray.closest_point_to_point(&hit.point);
            displacement.sub_vectors(&next, &hit.point);
            hit.point = next;
            hit.radius = app.radius(next);
            hit.direction = ray.direction;
        } else if let Some(next) = app.sample(current) {
            hit = next;
        } else {
            break;
        }
        app.sculptor.stamp(hit, displacement, 0.);
        changed = true;
    }
    app.stroke = Some(hit);
    app.last = p;
    if changed {
        app.sync();
    }
}

pub fn pointer_move(app: &mut App, x: f64, y: f64, buttons: bool) {
    app.camera.update_matrix_world();
    let p = Vector2::new(x, y);
    if app.is_sculpting() {
        stroke(app, p);
    } else if buttons {
        pointer_leave(app);
        return;
    }
    app.hover = Some(p);
    app.cursor_at(p);
}
pub fn pointer_up(app: &mut App, x: f64, y: f64) {
    app.stroke = None;
    app.controls.enabled = true;
    pointer_move(app, x, y, false);
}
pub fn pointer_leave(app: &mut App) {
    if !app.is_sculpting() {
        app.cursor.borrow_mut().visible = false;
        app.hover = None;
    }
}
pub fn pointer_cancel(app: &mut App) {
    app.stroke = None;
    app.controls.enabled = true;
    pointer_leave(app);
}
pub fn animate(app: &mut App) {
    if app.controls.update(&mut app.camera, None) && !app.is_sculpting() {
        if let Some(p) = app.hover {
            app.camera.update_matrix_world();
            app.cursor_at(p);
        }
    }
    app.renderer.render(&app.scene, &mut app.camera);
}
pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
    app.controls.set_element_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.));
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_sculpt.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}

/// Logical keyboard shortcuts shared by the native and browser viewers.
pub fn key(app: &mut App, key: &str) -> bool {
    match key {
        "1" => app.sculptor.set_tool(Tool::Clay),
        "2" => app.sculptor.set_tool(Tool::Brush),
        "3" => app.sculptor.set_tool(Tool::Inflate),
        "4" => app.sculptor.set_tool(Tool::Smooth),
        "5" => app.sculptor.set_tool(Tool::Flatten),
        "6" => app.sculptor.set_tool(Tool::Pinch),
        "7" => app.sculptor.set_tool(Tool::Crease),
        "8" => app.sculptor.set_tool(Tool::Drag),
        "9" => app.sculptor.set_tool(Tool::Scale),
        "w" | "W" => {
            let enabled = app
                .mesh
                .borrow()
                .mesh()
                .unwrap()
                .material
                .as_ref()
                .unwrap()
                .wireframe;
            app.set_wireframe(!enabled);
        }
        "n" | "N" => app.sculptor.negative = !app.sculptor.negative,
        "[" => app.sculptor.size = (app.sculptor.size - 5.).max(5.),
        "]" => app.sculptor.size = (app.sculptor.size + 5.).min(500.),
        _ => return false,
    }
    if let Some(point) = app.hover {
        app.cursor_at(point);
    }
    true
}
