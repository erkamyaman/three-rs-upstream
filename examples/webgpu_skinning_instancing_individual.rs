//! Three's webgpu_skinning_instancing_individual.html. One skeleton drives
//! thirty independent clip times. Each frame a compute pass skins all the
//! vertices before the instanced mesh draws them in the shadow and main passes.
use std::cell::RefCell;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;
use three_rs::addons::controls::OrbitControls;
use three_rs::animation::AnimationMixer;
use three_rs::loaders::GltfLoader;
use three_rs::materials::ShadowNodeMaterial;
use three_rs::nodes::pmrem_node::PmremEnvironment;
use three_rs::nodes::tsl::{
    attribute_array, float, instance_index, screen_uv, storage_data, storage_f32, to_varying,
    transform_normal, transform_normal_to_view, uint, uniform_value, vec4_join, vertex_index,
    StorageArray,
};
use three_rs::nodes::{ComputeFlow, Type};
use three_rs::objects::Skeleton;
use three_rs::{
    plane_geometry, Background, BufferGeometry, Color, DirectionalLight, HemisphereLight, Matrix4,
    Mesh, ObjectRef, PerspectiveCamera, Renderer, RendererParameters, RoomEnvironment, Scene,
    Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;
pub const COUNT: usize = 30;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub scene: Scene,
    pub environment: PmremEnvironment,
    pub crowd: Crowd,
    timer: Timer,
}

struct Variation {
    width: f64,
    height: f64,
    depth: f64,
    belly: f32,
    head_scale: f64,
    belly_width: f64,
    chest_width: f64,
    arm_length: f64,
    leg_length: f64,
    size: f64,
    x: f64,
    y: f64,
}

impl Variation {
    fn new(i: usize) -> Self {
        let (
            width,
            height,
            depth,
            belly,
            head_scale,
            belly_width,
            chest_width,
            arm_length,
            leg_length,
        ) = match i % 5 {
            0 => (0.92, 1.09, 0.92, 0., 0.96, 0.98, 0.98, 1.03, 1.04),
            1 => (1., 1.05, 0.99, 0., 0.98, 1., 1.03, 1.02, 1.02),
            2 => (1., 1., 1., 0., 1., 1., 1., 1., 1.),
            3 => (1.08, 0.9, 1.1, 0.75, 1.06, 1.12, 1., 0.9, 0.9),
            _ => (1.2, 0.8, 1.22, 1.6, 1.12, 1.24, 1.04, 0.72, 0.7),
        };
        let size = match i % 4 {
            0 => 0.68,
            2 => 0.78,
            _ => 1.,
        };
        let (index, count, radius) = if i < 10 {
            (i, 10., 175.)
        } else {
            (i - 10, 20., 340.)
        };
        let angle = index as f64 / count * TAU;
        Self {
            width,
            height,
            depth,
            belly,
            head_scale,
            belly_width,
            chest_width,
            arm_length,
            leg_length,
            size,
            x: angle.sin() * radius,
            y: angle.cos() * radius,
        }
    }

    fn transform(&self, ground_foot: f64, foot: f64) -> Matrix4 {
        // The model's local Z axis points down. Use its lower foot as
        // the pivot so scaling the body does not move it off the floor.
        let height = self.height * self.size;
        let mut matrix = Matrix4::identity();
        matrix
            .make_scale(self.width * self.size, self.depth * self.size, height)
            .set_position(self.x, self.y, ground_foot - foot * height);
        matrix
    }
}

struct Rig {
    skeleton: Rc<RefCell<Skeleton>>,
    reference: ObjectRef,
    proportions: [(ObjectRef, Vector3); 11],
    feet: [ObjectRef; 2],
}

impl Rig {
    fn new(reference: ObjectRef) -> Self {
        let skeleton = reference
            .borrow()
            .payload
            .skinned_mesh()
            .unwrap()
            .skeleton
            .clone()
            .unwrap();
        let bone = |suffix: &str| {
            skeleton
                .borrow()
                .bones
                .iter()
                .find(|b| b.borrow().name.ends_with(suffix))
                .unwrap()
                .clone()
        };
        let proportions = [
            "Head",
            "Spine",
            "Spine2",
            "LeftArm",
            "RightArm",
            "LeftForeArm",
            "RightForeArm",
            "LeftUpLeg",
            "RightUpLeg",
            "LeftLeg",
            "RightLeg",
        ]
        .map(|suffix| {
            let node = bone(suffix);
            let scale = node.borrow().scale;
            (node, scale)
        });
        let feet = ["LeftFoot", "RightFoot"].map(bone);
        Self {
            skeleton,
            reference,
            proportions,
            feet,
        }
    }

    fn apply(&self, v: &Variation) {
        for (i, (node, base)) in self.proportions.iter().enumerate() {
            let mut scale = *base;
            match i {
                0 => {
                    scale.multiply_scalar(v.head_scale);
                }
                1 | 2 => {
                    let width = if i == 1 { v.belly_width } else { v.chest_width };
                    scale.x *= width;
                    scale.z *= width;
                }
                3..=6 => scale.y *= v.arm_length,
                _ => scale.y *= v.leg_length,
            }
            node.borrow_mut().scale = scale;
        }
    }

    fn foot_coordinate(&self) -> f64 {
        let [left, right] = self.feet.each_ref().map(|foot| {
            let mut p = foot.get_world_position();
            self.reference.world_to_local(&mut p);
            p.z
        });
        left.max(right)
    }
}

// Position, normal, and relative belly displacement occupy three vec4s.
fn source_vertices(geometry: &BufferGeometry) -> StorageArray {
    let position = geometry.get_attribute("position").unwrap();
    let normal = geometry.get_attribute("normal").unwrap();
    let mut data = Vec::with_capacity(position.count() * 12);
    for i in 0..position.count() {
        let x = position.get_x(i);
        let y = position.get_y(i);
        let z = position.get_z(i);
        let amount = (1. - (y - 0.94).abs() / 0.3).max(0.) * 0.8;
        data.extend(
            [
                x,
                y,
                z,
                0.,
                normal.get_x(i),
                normal.get_y(i),
                normal.get_z(i),
                0.,
                x * amount,
                0.,
                z * amount,
                0.,
            ]
            .map(|value| value as f32),
        );
    }
    storage_f32(&data, Type::Vec4).to_read_only()
}

pub struct Crowd {
    pub source: ObjectRef,
    pub mesh: ObjectRef,
    pub vertices: StorageArray,
    pub instance_matrices: StorageArray,
    pub bone_matrices: StorageArray,
    pub duration: f64,
    rig: Rig,
    root: ObjectRef,
    mixer: AnimationMixer,
    variations: [Variation; COUNT],
    ground_foot: f64,
    transforms: Vec<f32>,
    poses: Vec<f32>,
    skinning: ComputeFlow,
}

impl Crowd {
    fn load(scene: &Scene) -> Self {
        let gltf = GltfLoader::load(
            three_rs::testing::three_js_dir().join("examples/models/gltf/Michelle.glb"),
        )
        .unwrap();
        let mut mixer = AnimationMixer::new(Box::new(gltf.scene_resolver()));
        let clip = &gltf.animations[0];
        let action = mixer.clip_action(clip, None, None);
        mixer.play(action);
        let root = gltf.scene;
        // Michelle has one skinned primitive and one skeleton.
        let source = root
            .get_object_by_property(&|node| node.payload.skinned_mesh().is_some())
            .unwrap();
        let rig = Rig::new(source.clone());
        root.update_matrix_world(true);
        rig.skeleton.borrow_mut().update();
        let ground_foot = rig.foot_coordinate();
        let variations = std::array::from_fn(Variation::new);
        let bone_count = rig.skeleton.borrow().bones.len();
        let transforms = vec![0.; COUNT * 16];
        let poses = vec![0.; COUNT * bone_count * 16];
        let instance_matrices = storage_f32(&transforms, Type::Mat4).to_read_only();
        let bone_matrices = storage_f32(&poses, Type::Mat4).to_read_only();
        let bellies =
            storage_f32(&variations.each_ref().map(|v| v.belly), Type::F32).to_read_only();

        let skin = source.borrow().payload.skinned_mesh().unwrap().clone();
        let geometry = skin.mesh.geometry;
        let mut material = skin.mesh.material.unwrap();
        let count = geometry.get_attribute("position").unwrap().count();
        let source_vertices = source_vertices(&geometry);
        let indices = geometry.get_attribute("skinIndex").unwrap();
        let weights = geometry.get_attribute("skinWeight").unwrap();
        let mut joints = Vec::with_capacity(count * 4);
        let mut influences = Vec::with_capacity(count * 4);
        for i in 0..count {
            for c in 0..4 {
                joints.push(indices.get_component(i, c) as u32);
                influences.push(weights.get_component(i, c) as f32);
            }
        }
        let bind = uniform_value(Type::Mat4, skin.bind_matrix.elements.to_vec());
        let inverse = uniform_value(Type::Mat4, skin.bind_matrix_inverse.elements.to_vec());
        let vertices = attribute_array(COUNT * count * 2, Type::Vec4);
        let vertex = instance_index().modulo(uint(count as u32));
        let instance = instance_index().div(uint(count as u32));
        let base = vertex.mul(uint(3));
        let target = instance_index().mul(uint(2));
        let bone_offset = instance.mul(uint(bone_count as u32));
        let index = storage_data(&joints, Type::UVec4)
            .to_read_only()
            .element(vertex.clone());
        let weight = storage_f32(&influences, Type::Vec4)
            .to_read_only()
            .element(vertex);
        let displacement = source_vertices.element(base.add(uint(2))).xyz();
        let position = source_vertices
            .element(base.clone())
            .xyz()
            .add(displacement.mul(bellies.element(instance.clone())));
        let skin_vertex = bind.mul(vec4_join(vec![position, float(1.)]));
        let bones = [index.x(), index.y(), index.z(), index.w()]
            .map(|joint| bone_matrices.element(bone_offset.add(joint)));
        let weights = [weight.x(), weight.y(), weight.z(), weight.w()];
        let blended = (0..4)
            .map(|i| weights[i].mul(bones[i].clone()))
            .reduce(|a, b| a.add(b))
            .unwrap();
        let skinned = (0..4)
            .map(|i| bones[i].mul(weights[i].clone()).mul(skin_vertex.clone()))
            .reduce(|a, b| a.add(b))
            .unwrap();
        let position = inverse.mul(skinned).xyz();
        let normal = inverse
            .mul(blended)
            .mul(bind)
            .to_mat3()
            .mul(source_vertices.element(base.add(uint(1))).xyz());
        let transform = instance_matrices.element(instance);
        let world = transform.mul(vec4_join(vec![position, float(1.)])).xyz();
        let normal = transform_normal(normal, transform);
        let skinning = ComputeFlow::new(
            vec![
                vertices
                    .element(target.clone())
                    .assign(vec4_join(vec![world, float(1.)])),
                vertices
                    .element(target.add(uint(1)))
                    .assign(vec4_join(vec![normal, float(0.)])),
            ],
            COUNT * count,
        );
        let mesh_vertex = instance_index()
            .mul(uint(count as u32))
            .add(vertex_index())
            .mul(uint(2));
        material.position_node = Some(vertices.element(mesh_vertex.clone()).xyz());
        material.normal_node = Some(to_varying(
            None,
            transform_normal_to_view(vertices.element(mesh_vertex.add(uint(1))).xyz()),
        ));
        let mesh = Mesh::new(geometry, material);
        {
            let mut node = mesh.borrow_mut();
            node.mesh_mut().unwrap().count = Some(COUNT);
            node.cast_shadow = true;
            node.frustum_culled = false;
        }
        source.parent().unwrap().add(&mesh);
        source.borrow_mut().visible = false;
        scene.add(&root);
        Self {
            source,
            mesh,
            vertices,
            instance_matrices,
            bone_matrices,
            duration: clip.duration,
            rig,
            root,
            mixer,
            variations,
            ground_foot,
            transforms,
            poses,
            skinning,
        }
    }

    pub fn advance(&mut self, renderer: &mut Renderer, elapsed: f64) {
        let stride = self.poses.len() / COUNT;
        for (i, variation) in self.variations.iter().enumerate() {
            self.mixer
                .set_time(elapsed + self.duration * i as f64 / COUNT as f64);
            self.rig.apply(variation);
            self.root.update_matrix_world(true);
            let mut skeleton = self.rig.skeleton.borrow_mut();
            skeleton.update();
            self.poses[i * stride..(i + 1) * stride].copy_from_slice(&skeleton.bone_matrices);
            let matrix = variation.transform(self.ground_foot, self.rig.foot_coordinate());
            self.transforms[i * 16..(i + 1) * 16]
                .copy_from_slice(&matrix.elements.map(|v| v as f32));
        }
        renderer.write_storage_buffer(&self.bone_matrices, &self.poses);
        renderer.write_storage_buffer(&self.instance_matrices, &self.transforms);
        renderer.compute(&self.skinning).unwrap();
    }
}

pub fn init() -> App {
    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 0.01, 60.);
    camera.node.borrow_mut().position.set(4.6, 3.3, 6.2);
    let mut scene = Scene::new();
    scene.background = Some(Background::Node(
        screen_uv()
            .y()
            .mix(Color::from_hex(0x8f989c), Color::from_hex(0xe7eaeb)),
    ));
    let timer = Timer::new();
    scene.add(&HemisphereLight::new(
        Color::from_hex(0xffffff),
        Color::from_hex(0x939b9e),
        1.2,
    ));
    let key = DirectionalLight::new(Color::from_hex(0xfffbf4), 2.8);
    {
        let mut light = key.borrow_mut();
        light.position.set(-4., 10., 8.);
        light.cast_shadow = true;
        let shadow = light.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.map_size.set(2048., 2048.);
        shadow.camera.set_bounds(-5., 5., 5., -5.);
        shadow.camera.set_near(0.1);
        shadow.camera.set_far(30.);
    }
    scene.add(&key);
    let rim = DirectionalLight::new(Color::from_hex(0xe8f4ff), 0.85);
    rim.borrow_mut().position.set(7., 5., -5.);
    scene.add(&rim);
    let ground = Mesh::new(
        Rc::new(plane_geometry(400., 400., 1, 1)),
        ShadowNodeMaterial::shadow(Color::from_hex(0x5d6568), 0.3),
    );
    ground.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);
    let crowd = Crowd::load(&scene);
    let mut options = RendererParameters::default();
    options.antialias = true;
    let mut renderer = Renderer::new(options).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 0.96;
    let environment =
        PmremEnvironment::from_scene(&mut renderer, &mut RoomEnvironment::new(), 0.04).unwrap();
    scene.environment = Some(environment.handle());
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 0.75, 0.);
    controls.enable_damping = true;
    controls.min_distance = 3.;
    controls.max_distance = 25.;
    controls.max_polar_angle = FRAC_PI_2;
    controls.update(&mut camera, None);
    App {
        renderer,
        camera,
        controls,
        scene,
        environment,
        crowd,
        timer,
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    app.controls.update(&mut app.camera, None);
    app.crowd
        .advance(&mut app.renderer, app.timer.get_elapsed());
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
        .unwrap_or_else(|| "target/webgpu_skinning_instancing_individual.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
