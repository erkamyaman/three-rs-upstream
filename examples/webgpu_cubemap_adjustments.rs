//! Port of three.js examples/webgpu_cubemap_adjustments.html. The environment
//! and sky share two filtered HDR maps and the same inspector controls. The
//! helmet and spheres blend by world height, the sky by local height.

use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::loaders::{GltfLoader, HdrLoader};
use three_rs::materials::environment::EnvironmentNode;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    hue, mix, normal_world, position_local, position_world, position_world_direction,
    reflect_vector, saturation, uniform_settable,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::textures::MinFilter;
use three_rs::{
    sphere_geometry, Background, Color, Matrix4, Mesh, MeshStandardNodeMaterial, PerspectiveCamera,
    Renderer, RendererParameters, Scene, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.0;
pub const INNER_HEIGHT: f64 = 500.0;
pub const DPR: f64 = 1.0;

pub struct App {
    pub renderer: Renderer,
    pub scene: Scene,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    maps: [PmremEnvironment; 2],
    pub adjustments: Adjustments,
}

/// The inspector parameters change shader uniforms without rebuilding the
/// filtered maps. Each HDR can rotate independently around the vertical axis.
pub struct Adjustments {
    pub mix: SettableValue,
    pub procedural: SettableValue,
    pub intensity: SettableValue,
    pub hue: SettableValue,
    pub saturation: SettableValue,
    pub blur_background: SettableValue,
    rotations: [SettableValue; 2],
}

impl Adjustments {
    fn rotation_y(angle: f64) -> Vec<f64> {
        Matrix4::identity()
            .make_rotation_y(angle)
            .to_array()
            .to_vec()
    }

    pub fn set_offset_hdr1(&self, angle: f64) {
        self.rotations[0].set(Self::rotation_y(angle));
    }

    pub fn set_offset_hdr2(&self, angle: f64) {
        self.rotations[1].set(Self::rotation_y(angle));
    }
}

fn environment(scene: &mut Scene, maps: &[PmremEnvironment; 2]) -> Adjustments {
    let scalar = |v| uniform_settable(Type::F32, vec![v]);
    let rotation = || uniform_settable(Type::Mat4, Matrix4::identity().to_array().to_vec());
    let (mix_node, mix_value) = scalar(0.);
    let (procedural_node, procedural) = scalar(0.);
    let (intensity_node, intensity) = scalar(1.);
    let (hue_node, hue_value) = scalar(0.);
    let (saturation_node, saturation_value) = scalar(1.);
    let (blur_node, blur_background) = scalar(0.);
    let (rotation1, offset1) = rotation();
    let (rotation2, offset2) = rotation();
    let (first, second) = (maps[0].handle(), maps[1].handle());

    let sample = move |direction: NodeRef, position: NodeRef, level: NodeRef| {
        let uv1 = direction.xyz().mul(rotation1.clone());
        let uv2 = direction.xyz().mul(rotation2.clone());
        let blend = mix(
            first.sample(uv1, level.clone()),
            second.sample(uv2, level),
            position.y().add(mix_node.clone()).saturate(),
        );
        let color = mix(blend, normal_world(), procedural_node.clone()).mul(intensity_node.clone());
        saturation(hue(color, hue_node.clone()), saturation_node.clone())
    };

    scene.background = Some(Background::Node(sample(
        position_world_direction(),
        position_local(),
        blur_node,
    )));
    // The page supplies reflectVector explicitly. The lighting context
    // contributes only the texture level, even on the diffuse sample.
    scene.environment_node = Some(EnvironmentNode::new(move |_, level| {
        sample(reflect_vector(), position_world(), level)
    }));
    Adjustments {
        mix: mix_value,
        procedural,
        intensity,
        hue: hue_value,
        saturation: saturation_value,
        blur_background,
        rotations: [offset1, offset2],
    }
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(45.0, INNER_WIDTH / INNER_HEIGHT, 0.25, 20.0);
    camera.node.borrow_mut().position.set(-3.6, 1.2, 5.4);
    let mut scene = Scene::new();
    let examples = three_rs::testing::three_js_dir().join("examples");
    let maps = ["pedestrian_overpass_1k.hdr", "752-hdri-skies-com_1k.hdr"].map(|name| {
        let texture = HdrLoader::new()
            .load(examples.join("textures/equirectangular").join(name))
            .unwrap();
        texture.set_generate_mipmaps(true);
        texture.set_min_filter(MinFilter::LinearMipmapLinear);
        PmremEnvironment::from_equirectangular(&texture)
    });
    let adjustments = environment(&mut scene, &maps);
    let gltf = GltfLoader::load(examples.join("models/gltf/DamagedHelmet/glTF/DamagedHelmet.gltf"))
        .expect("DamagedHelmet.gltf");
    scene.add(&gltf.scene);

    let sphere = Rc::new(sphere_geometry(0.5, 64, 32));
    for (x, roughness) in [(-2., 1.), (2., 0.)] {
        let material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), roughness, 1.);
        let mesh = Mesh::new(sphere.clone(), material);
        mesh.borrow_mut().position.x = x;
        scene.add(&mesh);
    }

    let mut parameters = RendererParameters::default();
    parameters.antialias = true;
    let mut renderer = Renderer::new(parameters).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.tone_mapping = ToneMapping::Linear;
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.min_distance = 2.;
    controls.max_distance = 10.;
    App {
        renderer,
        scene,
        camera,
        controls,
        maps,
        adjustments,
    }
}

pub fn animate(app: &mut App) {
    for map in &mut app.maps {
        map.update(&mut app.renderer).unwrap();
    }
    app.renderer.render(&app.scene, &mut app.camera);
}

pub fn resize(app: &mut App, width: f64, height: f64) {
    app.camera.aspect = width / height;
    app.camera.update_projection_matrix();
    app.renderer.set_size(width, height);
}

pub fn controls(app: &mut App) -> Option<&mut OrbitControls> {
    Some(&mut app.controls)
}

pub fn controls_and_camera(app: &mut App) -> Option<(&mut OrbitControls, &mut PerspectiveCamera)> {
    Some((&mut app.controls, &mut app.camera))
}

fn main() {
    three_rs::testing::pin_time(Some(0.0));
    let mut app = init();
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "target/webgpu_cubemap_adjustments.png".to_owned());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
