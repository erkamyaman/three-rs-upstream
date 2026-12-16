//! Port of webgpu_geometry_loft.html. Every surface has a second view
//! showing the actual input rings with their original, pre-cap topology.
use std::{
    f64::consts::{FRAC_PI_2, PI, TAU},
    rc::Rc,
};
use three_rs::addons::controls::OrbitControls;
use three_rs::geometries::circle_geometry;
use three_rs::lights::ShadowMapType;
use three_rs::materials::Side;
use three_rs::nodes::materialx::{mx_fractal_noise_float, mx_noise_float, mx_worley_noise_float};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    bump_map_with, color, direction_to_face_direction, distance, float, mix, position_local,
    screen_uv, smoothstep, uv, vec3_join,
};
use three_rs::nodes::NodeRef;
use three_rs::{
    Background, Color, DirectionalLight, Group, LineBasicNodeMaterial, LineSegments, Mesh,
    MeshStandardNodeMaterial as Material, ObjectRef, PerspectiveCamera, Renderer,
    RendererParameters, RoomEnvironment, Scene, ToneMapping,
};
#[path = "geometry_loft/sections.rs"]
mod sections;
use sections::Loft;

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub scene: Scene,
    pub group: ObjectRef,
    pub environment: PmremEnvironment,
    pub skeleton: ObjectRef,
    pub lofts: Vec<ObjectRef>,
    pub liquid: ObjectRef,
    pub floor: ObjectRef,
}
impl App {
    pub fn set_sections(&mut self, show: bool) {
        self.skeleton.borrow_mut().visible = show;
        self.liquid.borrow_mut().visible = !show;
        for obj in &self.lofts {
            obj.borrow_mut().visible = !show;
        }
    }
    pub fn set_wireframe(&mut self, value: bool) {
        for obj in self.lofts.iter().chain([&self.liquid, &self.floor]) {
            let mut obj = obj.borrow_mut();
            let material = obj.mesh_mut().unwrap().material.as_mut().unwrap();
            material.wireframe = value;
            material.set_needs_update();
        }
    }
}

fn standard(roughness: f64) -> Material {
    Material::standard(Color::from_hex(0xffffff), roughness, 0.)
}
fn metal(hex: u32) -> Material {
    Material::standard(Color::from_hex(hex), 1., 1.)
}
fn noise(p: NodeRef) -> NodeRef {
    mx_noise_float(p, 1., 0.)
}
fn grain(scale: f64) -> NodeRef {
    noise(position_local().mul(scale))
}
fn procedural_bump(height: NodeRef) -> NodeRef {
    // BumpMapNode offsets texture taps only. The explicit UV and local
    // position expressions in the page are shared by all three evaluations.
    bump_map_with(|_| height.clone(), float(1.))
}
fn uv_noise(x: f64, y: f64) -> NodeRef {
    noise(vec3_join(vec![uv().y().mul(x), uv().x().mul(y), float(0.)]))
}
fn marble() -> Material {
    let p = position_local().mul(0.9);
    let fractal = |p, n| mx_fractal_noise_float(p, n, 2., 0.5, 1.);
    let vein = fractal(p.add(fractal(p.mul(0.4), 3).mul(2.)), 4)
        .abs()
        .one_minus();
    let fine = fractal(p.mul(3.).add(11.), 3).abs().one_minus();
    let veining = vein
        .pow(4.)
        .mul(0.3)
        .add(vein.pow(12.).mul(0.7))
        .add(fine.pow(14.).mul(0.2));
    let clouds = noise(p.mul(0.5)).mul(0.5).add(0.5);
    let mut m = standard(1.);
    m.color_node = Some(mix(
        mix(color(0xf4f4f7), color(0xeeeef2), clouds),
        color(0xd0d0d5),
        &veining,
    ));
    m.roughness_node = Some(veining.mul(0.14).add(0.07));
    m
}
fn disk(parent: &ObjectRef, r: f64, n: usize, height: f64, m: Material) -> ObjectRef {
    let mut g = circle_geometry(r, n);
    g.rotate_x(-FRAC_PI_2);
    let mesh = Mesh::new(Rc::new(g), m);
    mesh.borrow_mut().position.y = height;
    mesh.borrow_mut().receive_shadow = true;
    parent.add(&mesh);
    mesh
}

struct Display {
    group: ObjectRef,
    items: Vec<(ObjectRef, Rc<three_rs::BufferGeometry>)>,
    marble: Material,
}
impl Display {
    fn surface(
        &mut self,
        parent: &ObjectRef,
        loft: &Loft,
        m: Material,
        [x, y, z]: [f64; 3],
    ) -> ObjectRef {
        let mesh = Mesh::new(loft.surface.clone(), m);
        {
            let mut node = mesh.borrow_mut();
            node.position.set(x, y, z);
            node.cast_shadow = true;
            node.receive_shadow = true;
        }
        parent.add(&mesh);
        self.items.push((mesh.clone(), loft.lines.clone()));
        mesh
    }
    fn add(&mut self, loft: &Loft, m: Material, location: [f64; 3]) -> ObjectRef {
        self.surface(&self.group.clone(), loft, m, location)
    }
    fn pedestal(&mut self, x: f64, z: f64, r: f64, h: f64) -> f64 {
        let pedestal = self.add(&sections::pedestal(r, h), self.marble.clone(), [x, -5., z]);
        pedestal
            .borrow_mut()
            .set_rotation(0., x * 0.7 + z * 1.3, 0.);
        -5. + h
    }
    fn coffee(&mut self) -> ObjectRef {
        let mut porcelain = standard(1.);
        porcelain.roughness_node = Some(grain(6.).mul(0.08).add(0.2));
        porcelain.normal_node = Some(procedural_bump(grain(2.).mul(0.05)));
        let coffee = Group::new();
        coffee.borrow_mut().position.y = self.pedestal(0., 0., 3.6, 2.2);
        coffee.borrow_mut().scale.set_scalar(0.75);
        self.group.add(&coffee);
        self.surface(&coffee, &sections::saucer(), porcelain.clone(), [0.; 3]);
        self.surface(&coffee, &sections::cup(), porcelain.clone(), [0., 0.3, 0.]);
        self.surface(&coffee, &sections::handle(), porcelain, [0., 0.3, 0.])
            .borrow_mut()
            .set_rotation(0., 0.15, 0.);
        let mut liquid = standard(0.08);
        liquid.color_node = Some(mix(
            color(0x2b1a12),
            color(0x4a2c1a),
            grain(1.5).mul(0.5).add(0.5),
        ));
        disk(&coffee, 2., 48, 3.6, liquid)
    }
    fn corner_pieces(&mut self) {
        // Explicit bump nodes are built before material setup. Orient the
        // geometric normal on the inner faces of these open, two-sided lofts.
        let mut vase = standard(1.);
        vase.side = Side::Double;
        let rings = uv().x().mul(160.).sin();
        vase.color_node = Some(mix(
            color(0x2e6f9e),
            color(0x82b8d8),
            grain(1.2).mul(0.5).add(0.5),
        ));
        vase.roughness_node = Some(rings.mul(0.08).add(0.3));
        vase.normal_node = Some(direction_to_face_direction(
            procedural_bump(rings.mul(0.012)),
            vase.side,
        ));
        let y = self.pedestal(-10.5, -10.5, 3.6, 1.1);
        self.add(&sections::vase(), vase, [-10.5, y, -10.5]);
        let mut shell = standard(0.5);
        shell.side = Side::Double;
        let tint = noise(vec3_join(vec![uv().x().mul(24.), float(0.), float(0.)]))
            .mul(0.5)
            .add(0.5);
        shell.color_node = Some(mix(color(0xc9a87f), color(0xf2e6d8), tint));
        shell.normal_node = Some(direction_to_face_direction(
            procedural_bump(uv().x().mul(480.).sin().mul(0.02)),
            shell.side,
        ));
        let y = self.pedestal(10.5, -10.5, 3.6, 1.1);
        let shell = self.add(&sections::shell(), shell, [10.5, y + 1.92, -10.5]);
        shell.borrow_mut().set_rotation(0., -FRAC_PI_2, 0.);
        shell.borrow_mut().scale.set_scalar(0.8);
        let mut star = standard(0.6);
        star.color_node = Some(color(0xcc5544).mul(grain(3.).mul(0.12).add(0.94)));
        star.normal_node = Some(procedural_bump(grain(50.).mul(0.008)));
        let y = self.pedestal(-10.5, 10.5, 3.6, 1.1);
        self.add(&sections::star(), star, [-10.5, y, 10.5])
            .borrow_mut()
            .scale
            .set_scalar(0.8);
        let brush = noise(vec3_join(vec![
            uv().x().mul(6.),
            uv().y().mul(160.),
            float(0.),
        ]));
        let mut ribbon = metal(0xffcc44);
        ribbon.side = Side::Double;
        ribbon.roughness_node = Some(brush.mul(0.08).add(0.1));
        ribbon.normal_node = Some(direction_to_face_direction(
            procedural_bump(brush.mul(0.004)),
            ribbon.side,
        ));
        let y = self.pedestal(10.5, 10.5, 3.6, 1.1);
        self.add(&sections::ribbon(), ribbon, [10.5, y, 10.5]);
    }
    fn small_pieces(&mut self) {
        let mut tube = standard(0.25);
        let u = uv().x();
        let teal = smoothstep(0.48, 0.5, &u).sub(smoothstep(0.6, 0.62, &u));
        let red = smoothstep(0.66, 0.68, &u).sub(smoothstep(0.72, 0.74, &u));
        tube.color_node = Some(mix(
            mix(color(0xf2f2f2), color(0x2aa6b8), teal),
            color(0xd0543a),
            red,
        ));
        let y = self.pedestal(7.8, 0., 2., 1.6);
        self.add(&sections::toothpaste(), tube, [7.8, y, 0.])
            .borrow_mut()
            .set_rotation(0., 0.5, 0.);
        let mut pumpkin = standard(1.);
        let lobe = uv().y().mul(PI * 7.).cos().abs().pow(0.35);
        pumpkin.color_node = Some(mix(
            mix(color(0x9c4f16), color(0xe6913d), &lobe),
            color(0x8a7a2e),
            smoothstep(0.88, 1., &u).mul(0.6),
        ));
        pumpkin.roughness_node = Some(float(0.7).sub(lobe.mul(0.2)));
        pumpkin.normal_node = Some(procedural_bump(uv_noise(120., 5.).mul(0.01)));
        let y = self.pedestal(0., 7.8, 2., 1.6);
        self.add(&sections::pumpkin(), pumpkin, [0., y, 7.8]);
        let mut stem = Material::standard(Color::from_hex(0x667744), 1., 0.);
        stem.roughness_node = Some(grain(20.).mul(0.2).add(0.7));
        self.add(&sections::pumpkin_stem(), stem, [0., y, 7.8]);
        let mut cap = standard(1.);
        let dome = smoothstep(0.42, 0.58, &u);
        let worley = |s: f64| mx_worley_noise_float(position_local().mul(s), 1., 0.);
        let warts = smoothstep(0.18, 0.38, worley(2.4)).one_minus().mul(&dome);
        let gills = uv()
            .y()
            .mul(PI * 120.)
            .sin()
            .mul(0.5)
            .add(0.5)
            .mul(dome.one_minus());
        cap.color_node = Some(mix(
            mix(color(0xe8dcc4), color(0xbfae8e), &gills),
            mix(color(0xa32d20), color(0xf2e9d8), &warts),
            &dome,
        ));
        cap.roughness_node = Some(float(0.55).sub(dome.mul(0.2)).add(warts.mul(0.25)));
        cap.normal_node = Some(procedural_bump(warts.mul(0.08).sub(gills.mul(0.015))));
        let y = self.pedestal(-7.8, 0., 2., 1.6);
        self.add(&sections::mushroom_cap(), cap, [-7.8, y, 0.]);
        let mut stem = standard(1.);
        stem.color_node = Some(color(0xe5d5b5).mul(uv_noise(24., 2.).mul(0.1).add(0.94)));
        stem.roughness_node = Some(grain(12.).mul(0.15).add(0.55));
        self.add(&sections::mushroom_stem(), stem, [-7.8, y, 0.]);
        let mut goblet = metal(0xb87333);
        let dents = worley(5.);
        goblet.roughness_node = Some(dents.mul(0.18).add(0.12));
        goblet.normal_node = Some(procedural_bump(dents.mul(0.1)));
        let y = self.pedestal(0., -7.8, 2., 1.6);
        self.add(&sections::goblet(), goblet, [0., y, -7.8]);
    }

    fn barrier(&mut self) {
        let mut brass = metal(0xc9a86a);
        brass.roughness_node = Some(grain(10.).mul(0.06).add(0.16));
        let mut rope = Material::standard(Color::from_hex(0x8a2433), 0.65, 0.);
        rope.normal_node = Some(procedural_bump(
            uv().x().mul(200.).add(uv().y().mul(TAU)).sin().mul(0.015),
        ));
        let post = sections::stanchion();
        let line = sections::rope(40. * (PI / 14.).sin());
        for i in 0..14 {
            let angle = (i as f64 + 0.5) / 14. * TAU;
            self.add(
                &post,
                brass.clone(),
                [angle.sin() * 20., -5., angle.cos() * 20.],
            );
            let mid = angle + PI / 14.;
            let r = 20. * (PI / 14.).cos();
            self.add(
                &line,
                rope.clone(),
                [mid.sin() * r, -5. + 2.05, mid.cos() * r],
            )
            .borrow_mut()
            .set_rotation(0., mid, 0.);
        }
    }
    fn overlay(self) -> (ObjectRef, Vec<ObjectRef>) {
        let skeleton = Group::new();
        skeleton.borrow_mut().visible = false;
        self.group.add(&skeleton);
        self.group.update_matrix_world(true);
        let line_material = LineBasicNodeMaterial::line(Color::from_hex(0xaaccee));
        let mut lofts = Vec::new();
        for (mesh, geometry) in self.items {
            let lines = LineSegments::new(geometry, line_material.clone());
            lines.apply_matrix4(&mesh.borrow().matrix_world);
            skeleton.add(&lines);
            lofts.push(mesh);
        }
        (skeleton, lofts)
    }
}

pub fn init() -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.shadow_map_enabled = true;
    renderer.shadow_map_type = ShadowMapType::Pcf;
    let mut scene = Scene::new();
    let environment =
        PmremEnvironment::from_scene(&mut renderer, &mut RoomEnvironment::new(), 0.04).unwrap();
    scene.environment = Some(environment.handle());
    // No individual envMap is assigned. MaterialProperties.js uses this
    // scene-wide intensity for all pieces, including the polished metals.
    scene.environment_intensity = 0.4;
    scene.background = Some(Background::Node(
        distance(screen_uv(), float(0.5)).mix(color(0x5d5d84), color(0x2e2e44)),
    ));
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(0., 15., 40.);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 15.;
    controls.max_distance = 50.;
    controls.target.set(0., -3., 0.);
    controls.update(&mut camera, None);
    let group = Group::new();
    scene.add(&group);
    let mut display = Display {
        group: group.clone(),
        items: vec![],
        marble: marble(),
    };
    let mut floor = standard(1.);
    floor.color_node = Some(color(0x555577).mul(grain(0.4).mul(0.1).add(0.95)));
    let floor = disk(&group, 58., 64, -5.01, floor);
    let mut curtain = standard(0.9);
    curtain.side = Side::Double;
    curtain.color_node = Some(color(0x86222e).mul(uv_noise(300., 6.).mul(0.08).add(0.96)));
    display.add(&sections::curtain(), curtain, [0.; 3]);
    let light = DirectionalLight::new(Color::from_hex(0xffffff), 3.);
    {
        let mut object = light.borrow_mut();
        object.position.set(18., 30., 12.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.camera.set_bounds(-60., 60., 60., -60.);
        shadow.camera.set_far(110.);
        shadow.map_size.set(4096., 4096.);
        shadow.bias = -0.0005;
    }
    scene.add(&light);
    let liquid = display.coffee();
    display.corner_pieces();
    display.small_pieces();
    display.barrier();
    let (skeleton, lofts) = display.overlay();
    App {
        renderer,
        camera,
        controls,
        scene,
        group,
        environment,
        skeleton,
        lofts,
        liquid,
        floor,
    }
}
pub fn animate(app: &mut App) {
    let mut group = app.group.borrow_mut();
    let angle = group.rotation.y + 0.001;
    group.set_rotation(0., angle, 0.);
    drop(group);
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
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_geometry_loft.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
