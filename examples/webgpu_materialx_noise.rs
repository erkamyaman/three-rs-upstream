//! Port of `webgpu_materialx_noise.html`. Twenty animated MaterialX noise
//! samples plus a checkerboard with the add-on's three-cell hexagonal blend.
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::text_geometry::{text_geometry, TextGeometryOptions};
use three_rs::geometries::sphere_geometry;
use three_rs::loaders::{FontLoader, HdrCubeTextureLoader};
use three_rs::nodes::materialx::{
    mx_cell_noise_float, mx_fractal_noise_vec3, mx_modulo, mx_noise_vec3, mx_unifiednoise2d,
    mx_unifiednoise3d, mx_worley_noise_float_2d, mx_worley_noise_float_3d, UnifiedNoise,
};
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    float, int, mix, normal_world, step, time, to_const, uv, vec2, vec2_join, vec3, vec3_join,
};
use three_rs::nodes::NodeRef;
use three_rs::{
    Background, Color, Group, Mesh, MeshBasicNodeMaterial, MeshPhysicalNodeMaterial, ObjectRef,
    PerspectiveCamera, PointLight, Renderer, RendererParameters, Scene, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub scene: Scene,
    pub controls: OrbitControls,
    pub environment: PmremEnvironment,
    pub spheres: Vec<ObjectRef>,
    pub particle_light: ObjectRef,
}

fn bind(value: NodeRef) -> NodeRef {
    to_const(None, value)
}

// MaterialXHextile.js. Each cell has a stable pair of random numbers that
// independently determine rotation and scale and jointly determine offset.
fn tile(coord: &NodeRef, id: NodeRef, spacing: f64) -> NodeRef {
    let index = bind(id);
    let scaled = bind(index.div(spacing));
    let center = bind(vec2_join(vec![
        scaled.x().add(scaled.y().mul(0.5)),
        scaled.y().mul(0.8660254),
    ]));
    let p = bind(
        index
            .add(0.12345)
            .swizzle("xyx")
            .mul(vec3(0.1031, 0.103, 0.0973))
            .fract(),
    );
    let p = bind(p.add(p.dot(p.swizzle("yzx").add(33.33))));
    let rand = bind(
        p.swizzle("xx")
            .add(p.swizzle("yz"))
            .mul(p.swizzle("zy"))
            .fract(),
    );
    let angle = bind(mix(
        0.,
        360. * (std::f64::consts::PI / 180.),
        rand.x().mul(0.25),
    ));
    let scale = mix(1., mix(0.5, 2., rand.y()), 0.1).max(1e-6);
    let delta = bind(coord.sub(&center));
    let rotated = vec2_join(vec![
        angle.cos().mul(delta.x()).sub(angle.sin().mul(delta.y())),
        angle.sin().mul(delta.x()).add(angle.cos().mul(delta.y())),
    ]);
    let sample = rotated.div(scale).add(center).add(rand.mul(0.2));
    let checker = mx_modulo(sample.mul(8.).floor().dot(vec2(1., 1.)), 2.);
    bind(mix(vec3(0., 0., 0.), vec3(1., 1., 1.), checker))
}

fn checkerboard() -> NodeRef {
    let offset = vec2_join(vec![time().mul(0.08), time().mul(0.04)]);
    let coord = bind(uv().mul(3.).add(offset).mul(2.2));
    let spacing = 3_f64.sqrt() * 2.;
    let st = bind(coord.mul(spacing));
    let skew = bind(vec2_join(vec![
        st.x().add(st.y().mul(-0.57735027)),
        st.y().mul(1.15470054),
    ]));
    let frac = bind(skew.fract());
    let tz = bind(float(1.).sub(frac.x()).sub(frac.y()));
    let s = bind(step(0., tz.negate()));
    let sign = bind(s.mul(2.).sub(1.));
    let weights = vec3_join(vec![
        tz.negate().mul(&sign),
        s.sub(frac.y().mul(&sign)),
        s.sub(frac.x().mul(sign)),
    ]);
    let base = bind(skew.floor());
    let c0 = tile(&coord, base.add(&s), spacing);
    let c1 = tile(
        &coord,
        base.add(vec2_join(vec![s.clone(), s.one_minus()])),
        spacing,
    );
    let c2 = tile(&coord, base.add(vec2_join(vec![s.one_minus(), s])), spacing);
    let coefficients = vec3(0.2722287, 0.6740818, 0.0536895);
    let luma = vec3_join(vec![
        c0.dot(&coefficients),
        c1.dot(&coefficients),
        c2.dot(coefficients),
    ]);
    let contrast = mix(vec3(1., 1., 1.), luma, 0.25);
    let normalize = |w: NodeRef| {
        let w = bind(w);
        bind(w.div(w.x().add(w.y()).add(w.z())))
    };
    let w = normalize(contrast.mul(weights.pow(vec3(7., 7., 7.))));
    // Schlick gain at the example's fixed 0.35 falloff.
    let gain = |x: NodeRef| {
        let a = bind(float(1.).div(0.35).sub(2.).mul(float(1.).sub(x.mul(2.))));
        mix(x.div(a.add(1.)), a.sub(&x).div(a.sub(1.)), step(0.5, x))
    };
    let weights = normalize(vec3_join(vec![gain(w.x()), gain(w.y()), gain(w.z())]));
    weights
        .x()
        .mul(c0)
        .add(weights.y().mul(c1))
        .add(weights.z().mul(c2))
}

fn samples() -> Vec<([&'static str; 2], NodeRef)> {
    let offset2 = vec2_join(vec![time().mul(0.35), time().mul(0.19)]);
    let offset3 = vec3_join(vec![time().mul(0.35), time().mul(0.19), time().mul(0.27)]);
    let p2 = uv().mul(12.).add(&offset2);
    let p3 = normal_world().mul(4.).add(&offset3);
    let mut out = vec![
        (["Noise", "2D"], mx_noise_vec3(p2.clone(), 1., 0.)),
        (["Noise", "3D"], mx_noise_vec3(p3.clone(), 1., 0.)),
        (["Cellnoise", "2D"], mx_cell_noise_float(p2.clone())),
        (["Cellnoise", "3D"], mx_cell_noise_float(p3.clone())),
        (
            ["Worley", "2D style 0"],
            mx_worley_noise_float_2d(p2.clone(), 1., 0),
        ),
        (
            ["Worley", "3D style 0"],
            mx_worley_noise_float_3d(p3.clone(), 1., 0),
        ),
        (
            ["Worley", "2D style 1"],
            mx_worley_noise_float_2d(p2.clone(), 1., 1),
        ),
        (
            ["Worley", "3D style 1"],
            mx_worley_noise_float_3d(p3.clone(), 1., 1),
        ),
        (
            ["Fractal", "2D"],
            mx_fractal_noise_vec3(
                vec3_join(vec![p2.clone(), float(0.)]).mul(0.35),
                3,
                2.,
                0.5,
                1.,
            ),
        ),
        (
            ["Fractal", "3D"],
            mx_fractal_noise_vec3(p3.mul(0.35), 3, 2., 0.5, 1.),
        ),
    ];
    for (name, kind, style, suffix) in [
        ("Unified Perlin", 0, 0, ["2D", "3D"]),
        ("Unified Cell", 1, 0, ["2D", "3D"]),
        ("Unified Worley", 2, 0, ["2D style 0", "3D style 0"]),
        ("Unified Worley", 2, 1, ["2D style 1", "3D style 1"]),
        ("Unified Fractal", 3, 0, ["2D", "3D"]),
    ] {
        let unified = |mut params: UnifiedNoise, offset: NodeRef| {
            params.offset = offset;
            params.style = int(style);
            params.octaves = int(if kind == 3 { 3 } else { 1 });
            params
        };
        let a = unified(UnifiedNoise::new_2d(int(kind), p2.clone()), offset2.clone());
        let b = unified(UnifiedNoise::new_3d(int(kind), p3.clone()), offset3.clone());
        out.push(([name, suffix[0]], mx_unifiednoise2d(a)));
        out.push(([name, suffix[1]], mx_unifiednoise3d(b)));
    }
    out.push((["Hex Tiled", "checkerboard"], checkerboard()));
    out
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(27., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.z = 190.;
    let mut scene = Scene::new();
    let group = Group::new();
    scene.add(&group);
    let dir = three_rs::testing::three_js_dir().join("examples");
    let texture = HdrCubeTextureLoader::new()
        .set_path(dir.join("textures/cube/pisaHDR/"))
        .load(["px.hdr", "nx.hdr", "py.hdr", "ny.hdr", "pz.hdr", "nz.hdr"])
        .unwrap();
    let font = FontLoader::new()
        .load(dir.join("fonts/helvetiker_regular.typeface.json"))
        .unwrap();
    let mut opts = TextGeometryOptions::new();
    opts.size = 1.15;
    opts.extrude.depth = 0.02;
    opts.extrude.curve_segments = 2;
    let geometry = Rc::new(sphere_geometry(5., 64, 32));
    let mut spheres = vec![];
    let label_material = MeshBasicNodeMaterial::new();
    for (i, (lines, node)) in samples().into_iter().enumerate() {
        let x = (i % 7) as f64 * 15.5 - 46.5;
        let y = 18. - (i / 7) as f64 * 18.;
        let mut material = MeshPhysicalNodeMaterial::physical(Color::from_hex(0xffffff), 1., 0.);
        material.color_node = Some(node);
        let sphere = Mesh::new(geometry.clone(), material);
        sphere.borrow_mut().position.set(x, y, 0.);
        group.add(&sphere);
        spheres.push(sphere);

        let label = Group::new();
        label.borrow_mut().position.set(x, y - 7.5, 0.);
        group.add(&label);
        for (line, text) in lines.iter().enumerate() {
            let mut geo = text_geometry(text, &font, &opts);
            let b = geo.compute_bounding_box().unwrap();
            geo.translate(-0.5 * (b.max.x - b.min.x), -0.5 * (b.max.y - b.min.y), 0.);
            let mesh = Mesh::new(Rc::new(geo), label_material.clone());
            mesh.borrow_mut().position.y = 0.775 - line as f64 * 1.55;
            label.add(&mesh);
        }
    }
    scene.background = Some(Background::CubeTexture(texture.clone()));
    let environment = PmremEnvironment::new(&texture);
    scene.environment = Some(environment.handle());
    let particle_light = Mesh::new(
        Rc::new(sphere_geometry(0.4, 8, 8)),
        MeshBasicNodeMaterial::new(),
    );
    particle_light.add(&PointLight::new(Color::from_hex(0xffffff), 1000., 0.));
    scene.add(&particle_light);
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 1.25;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    App {
        renderer,
        camera,
        scene,
        controls,
        environment,
        spheres,
        particle_light,
    }
}

pub fn animate(app: &mut App) {
    let time = three_rs::utils::date_now_ms() * 0.00025;
    app.particle_light.borrow_mut().position.set(
        (time * 7.).sin() * 30.,
        (time * 5.).cos() * 40.,
        (time * 3.).cos() * 30.,
    );
    for sphere in &app.spheres {
        let mut object = sphere.borrow_mut();
        let rot = object.rotation;
        object.set_rotation(rot.x, rot.y + 0.005, rot.z);
    }
    app.environment.update(&mut app.renderer).unwrap();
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
        .unwrap_or_else(|| "target/webgpu_materialx_noise.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
