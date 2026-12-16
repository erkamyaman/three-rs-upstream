//! `webgpu_shadowmap_array`. A moving sun casts four orthographic shadow
//! tiles into a single GPU depth array. Each tile is 4096 by 4096.
use std::f64::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use three_rs::addons::controls::OrbitControls;
use three_rs::addons::tile_shadow::TileShadowNode;
use three_rs::geometries::{
    box_geometry, cone_geometry, cylinder_geometry, plane_geometry, sphere_geometry,
    torus_geometry, torus_knot_geometry,
};
use three_rs::lights::{ShadowCamera, ShadowMapType};
use three_rs::nodes::materialx::mx_fractal_noise_vec3;
use three_rs::nodes::tsl::{
    float, mix, position_local, position_world, screen_size, shadow_map_compare_layer, uv, vec3,
    vec4_join,
};
use three_rs::objects::BatchedMesh;
use three_rs::testing::DeterministicRandom;
use three_rs::utils::now_ms;
use three_rs::{
    AmbientLight, Background, BufferGeometry, CameraHelper, Color, DirectionalLight, Fog, Group,
    InstancedMesh, Matrix4, Mesh, MeshBasicNodeMaterial, MeshPhongNodeMaterial, ObjectRef,
    PerspectiveCamera, Renderer, RendererParameters, Scene, Timer, ToneMapping, Vector3,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub struct App {
    pub renderer: Renderer,
    pub camera: PerspectiveCamera,
    pub controls: OrbitControls,
    pub scene: Scene,
    pub light: ObjectRef,
    pub tiles: TileShadowNode,
    pub torus_knot: ObjectRef,
    pub helper: ObjectRef,
    camera_helpers: Vec<(CameraHelper, Matrix4)>,
    timer: Timer,
}

fn phong(color: u32, shininess: f64) -> MeshPhongNodeMaterial {
    let mut material = MeshPhongNodeMaterial::phong(Color::from_hex(color));
    material.shininess = shininess;
    material
}

fn instances(
    scene: &mut Scene,
    geometry: Rc<BufferGeometry>,
    material: MeshPhongNodeMaterial,
    matrices: &[Matrix4],
) {
    let mesh = InstancedMesh::new(geometry, material, matrices.len());
    {
        let mut object = mesh.borrow_mut();
        for (i, transform) in matrices.iter().enumerate() {
            object.set_matrix_at(i, transform);
        }
        object.cast_shadow = true;
        object.receive_shadow = true;
    }
    scene.add(&mesh);
}

fn scenery(scene: &mut Scene) -> ObjectRef {
    let mut random = DeterministicRandom::new();
    random.skip(5); // Inspector list IDs before createScenery().
    let mut matrix = Matrix4::identity();
    let mut columns = Vec::new();
    for x in (-100..=100).step_by(40) {
        for z in (-100..=100).step_by(40) {
            if random.next() > 0.3 {
                let h = 5. + random.next() * 10.;
                matrix.make_scale(1., h, 1.).set_position(
                    x as f64 + random.next() * 10. - 5.,
                    h / 2.,
                    z as f64 + random.next() * 10. - 5.,
                );
                columns.push(matrix);
            }
        }
    }
    instances(
        scene,
        Rc::new(cylinder_geometry(0.8, 1., 1., 16)),
        phong(0xdddddd, 20.),
        &columns,
    );

    let knot = Mesh::new(
        Rc::new(torus_knot_geometry(25., 8., 100, 30, 2., 3.)),
        phong(0xff6347, 30.),
    );
    {
        let mut object = knot.borrow_mut();
        object.position.set(5., 5., 0.);
        object.scale.multiply_scalar(1. / 18.);
        object.cast_shadow = true;
        object.receive_shadow = true;
    }
    scene.add(&knot);

    let cube = Rc::new(box_geometry(3., 3., 3., 1, 1, 1));
    let mut cubes = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..30 {
        let x = random.next() * 300. - 150.;
        let z = random.next() * 300. - 150.;
        matrix
            .make_rotation_y(random.next() * TAU)
            .set_position(x, 1.5, z);
        cubes[i % 3].push(matrix);
    }
    for (group, color) in cubes.into_iter().zip([0x6699cc, 0xcc6666, 0xcccc66]) {
        instances(scene, cube.clone(), phong(color, 20.), &group);
    }

    let mut spheres = Vec::new();
    for _ in 0..25 {
        matrix.make_translation(random.next() * 180. - 90., 2., random.next() * 180. - 90.);
        spheres.push(matrix);
    }
    instances(
        scene,
        Rc::new(sphere_geometry(2., 32, 32)),
        phong(0x88ccaa, 40.),
        &spheres,
    );

    let trunk = cylinder_geometry(0.5, 0.5, 2., 8);
    let top = cone_geometry(2., 8., 8, 1);
    let geometry = [&trunk, &top];
    let vertices = geometry
        .iter()
        .map(|g| g.get_attribute("position").unwrap().count())
        .sum::<usize>();
    let indices = geometry
        .iter()
        .map(|g| g.index.as_ref().unwrap().count())
        .sum::<usize>();
    let mut material = phong(0xffffff, 5.);
    material.vertex_colors = true;
    let trees = BatchedMesh::new(80, vertices * 2, indices * 2, material);
    {
        let mut object = trees.borrow_mut();
        object.cast_shadow = true;
        let batch = object.payload.batched_mesh_mut().unwrap();
        batch.per_object_frustum_culled = false;
        // Opaque, depth-tested trees share the same draw list in every tile.
        // Sorting per camera would rewrite the indirect texture five times.
        batch.sort_objects = false;
        let ids = geometry.map(|g| batch.add_geometry(g));
        for _ in 0..40 {
            let x = random.next() * 300. - 150.;
            let z = random.next() * 300. - 150.;
            for (id, height, color) in [(ids[0], 1., 0x8b4513), (ids[1], 6., 0x336633)] {
                let instance = batch.add_instance(id);
                matrix.make_translation(x, height, z);
                batch.set_matrix_at(instance, &matrix);
                batch.set_color_at(instance, &Color::from_hex(color));
            }
        }
    }
    scene.add(&trees);

    let mut rings = Vec::new();
    for _ in 0..15 {
        let x = random.next() * 320. - 160.;
        let z = random.next() * 320. - 160.;
        let mut spin = Matrix4::identity();
        spin.make_rotation_z(random.next() * TAU);
        matrix
            .make_rotation_x(FRAC_PI_2)
            .multiply(&spin)
            .set_position(x, 2., z);
        rings.push(matrix);
    }
    instances(
        scene,
        Rc::new(torus_geometry(3., 1., 16, 50)),
        phong(0xff99cc, 30.),
        &rings,
    );
    knot
}

pub fn init() -> App {
    let mut params = RendererParameters::default();
    params.antialias = true;
    let mut renderer = Renderer::new(params).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.shadow_map_enabled = true;
    renderer.shadow_map_type = ShadowMapType::Basic;
    renderer.tone_mapping = ToneMapping::AcesFilmic;
    renderer.tone_mapping_exposure = 1.2;

    let mut camera = PerspectiveCamera::new(45., INNER_WIDTH / INNER_HEIGHT, 1., 1000.);
    camera.node.borrow_mut().position.set(45., 60., 100.);
    let mut scene = Scene::new();
    let sky = Color::from_hex(0xccccff);
    scene.background = Some(Background::Node(sky.into()));
    scene.fog = Some(Fog::new(sky, 700., 1000.).into());
    scene.add(&AmbientLight::new(sky, 3.));

    let light = DirectionalLight::new(Color::from_hex(0xffffaa), 5.);
    let tiles = {
        let mut object = light.borrow_mut();
        object.position.set(0., 80., 30.);
        object.cast_shadow = true;
        let shadow = object.light_mut().unwrap().shadow.as_mut().unwrap();
        shadow.camera.set_near(1.);
        shadow.camera.set_far(200.);
        shadow.camera.set_bounds(-180., 180., 180., -160.);
        shadow.map_size.set(4096., 4096.);
        shadow.radius = 1.;
        let tiles = TileShadowNode::new(1, shadow, 2, 2);
        shadow.shadow_node = Some(tiles.node());
        tiles
    };
    let helper = Group::new();
    scene.add(&helper);
    let group = Group::new();
    group.add(&light);
    scene.add(&group);

    let mut material = phong(0x88aa44, 5.);
    material.specular = Color::from_hex(0x222222);
    let noise = mx_fractal_noise_vec3(position_world().mul(0.05), 3, 2., 0.5, 1.).saturate();
    material.color_node = Some(mix(vec3(0.4, 0.7, 0.3), vec3(0.6, 0.5, 0.3), noise.x()));
    let ground = Mesh::new(Rc::new(plane_geometry(1500., 1500., 2, 2)), material);
    ground.borrow_mut().set_rotation(-FRAC_PI_2, 0., 0.);
    ground.borrow_mut().receive_shadow = true;
    scene.add(&ground);

    let torus_knot = scenery(&mut scene);
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    controls.target.set(0., 5., 0.);
    controls.min_distance = 0.01;
    controls.max_distance = 400.;
    controls.max_polar_angle = FRAC_PI_2 - 0.1;
    controls.update(&mut camera, None);
    App {
        renderer,
        scene,
        camera,
        controls,
        light,
        tiles,
        torus_knot,
        helper,
        camera_helpers: Vec::new(),
        timer: Timer::new(),
    }
}

// TileShadowNodeHelper initializes its quads and wireframes after the first render.
fn update_helper(app: &mut App) {
    let depth = app.tiles.depth();
    for (i, shadow) in app.tiles.shadows().enumerate() {
        let ShadowCamera::Orthographic(camera) = &shadow.camera else {
            unreachable!()
        };
        if i == app.camera_helpers.len() {
            let mut material = MeshBasicNodeMaterial::new();
            material.transparent = true;
            material.depth_test = false;
            material.depth_write = false;
            let aspect = screen_size().x().div(screen_size().y());
            let width = float(0.4).div(aspect);
            let x = position_local()
                .x()
                .add(0.5)
                .mul(width.clone())
                .sub(0.95)
                .add(width.add(0.01).mul((i % 2) as f64));
            let y = position_local()
                .y()
                .mul(0.4)
                .add(0.75 - (i / 2) as f64 * 0.41);
            material.vertex_node = Some(vec4_join(vec![x, y, float(0.), float(1.)]));
            let tint = vec3(
                0.5 + (i % 3) as f64 * 0.16,
                0.5 + (i % 2) as f64 * 0.25,
                0.7 + (i % 4) as f64 * 0.075,
            );
            let sample = shadow_map_compare_layer(&depth, uv().flip_y(), i as u32, float(0.9));
            material.output_node = Some(vec4_join(vec![tint.mul(sample), float(1.)]));
            let display = Mesh::new(Rc::new(plane_geometry(1., 1., 1, 1)), material);
            display.borrow_mut().render_order = 9999999.;
            display.borrow_mut().frustum_culled = false;
            app.helper.add(&display);
            let helper = CameraHelper::new(camera);
            app.helper.add(&helper.node);
            app.camera_helpers.push((helper, camera.projection_matrix));
        } else {
            // Orthographic cameras have no node to alias. Track the moving
            // light by copying its transform, leaving the local frustum
            // vertices alone unless the projection itself changed.
            let (helper, projection) = &mut app.camera_helpers[i];
            if *projection != camera.projection_matrix {
                helper.update(camera);
                *projection = camera.projection_matrix;
            }
            let mut node = helper.node.borrow_mut();
            if node.matrix != camera.object.matrix_world {
                node.matrix = camera.object.matrix_world;
                node.matrix_world_needs_update = true;
            }
        }
    }
}

pub fn animate(app: &mut App) {
    app.timer.update();
    let delta = app.timer.get_delta();
    {
        let mut object = app.torus_knot.borrow_mut();
        let r = object.rotation;
        object.set_rotation(r.x + 0.25 * delta, r.y + 0.5 * delta, r.z + delta);
    }
    {
        let mut light = app.light.borrow_mut();
        let angle = now_ms() * 0.0001;
        light.position.x = angle.sin() * 30.;
        light.position.z = angle.cos() * 30.;
        let source = light.light().unwrap().shadow.as_ref().unwrap();
        app.tiles.update(source, light.position, Vector3::ZERO);
    }
    app.tiles.render_maps(&mut app.renderer, &mut app.scene);
    app.renderer.render(&app.scene, &mut app.camera);
    update_helper(app);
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
        .unwrap_or_else(|| "target/webgpu_shadowmap_array.png".into());
    three_rs::testing::write_png(&path, width, height, &pixels);
    println!("wrote {path} ({width}x{height})");
}
