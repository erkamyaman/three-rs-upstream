//! ForestGenerator.js. One indexed icosahedron and up to 500,000 matrices.
//! The camera distance test runs in the vertex stage in both shadow and colour passes.
use super::{
    bind, bump,
    terrain::{Terrain, SIZE},
};
use std::{f64::consts::TAU, rc::Rc};
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::core::BufferAttribute;
use three_rs::geometries::icosahedron_geometry;
use three_rs::math::math_utils::SeededRandom;
use three_rs::nodes::materialx::mx_noise_float;
use three_rs::nodes::tsl::{
    attribute, block, color, distance, float, if_then, mix, position_local, position_world,
    smoothstep, step, to_var,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::{
    BufferGeometry, Color, InstancedMesh, MeshStandardNodeMaterial, Object3D, ObjectRef,
};
const COUNT: usize = 500_000;

fn blend(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn geometry() -> BufferGeometry {
    // Merge the twelve coincident corners by their unmodified xyz values,
    // ignoring face normals and UV seams as the JS generator does.
    let sphere = icosahedron_geometry(1., 0);
    let attr = sphere.get_attribute("position").unwrap();
    let mut corners = Vec::new();
    let mut indices = Vec::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut ao = Vec::new();
    for i in 0..attr.count() {
        let (x, y, z) = (attr.get_x(i), attr.get_y(i), attr.get_z(i));
        if let Some(index) = corners.iter().position(|p| *p == (x, y, z)) {
            indices.push(index as u32);
            continue;
        }
        indices.push(corners.len() as u32);
        corners.push((x, y, z));
        let h = (y + 1.) / 2.;
        let lump = 1. + 0.5 * ((x * 3.1).sin() * (y * 2.7 + 1.3).sin() * (z * 3.5 + 2.1).sin());
        let r = (1. - 0.62 * h) * lump;
        let inv = 1. / (x * x + 0.55 * 0.55 + z * z).sqrt();
        positions.extend([(x * r * 1.3) as f32, (h * 4.) as f32, (z * r * 1.3) as f32]);
        normals.extend([(x * inv) as f32, (0.55 * inv) as f32, (z * inv) as f32]);
        ao.push(h as f32);
    }
    let mut g = BufferGeometry::new();
    g.set_attribute("position", BufferAttribute::new(positions, 3));
    g.set_attribute("normal", BufferAttribute::new(normals, 3));
    g.set_attribute("ao", BufferAttribute::new(ao, 1));
    g.set_index(&indices);
    g
}

pub fn mesh(terrain: &Terrain, material: MeshStandardNodeMaterial) -> ObjectRef {
    let mesh = InstancedMesh::new(Rc::new(geometry()), material, COUNT);
    let mut object = mesh.borrow_mut();
    object.cast_shadow = true;
    object.receive_shadow = true;
    let instances = object.payload.instanced_mesh_mut().unwrap();
    let mut rng = SeededRandom::new(1);
    let mut cull_rng = SeededRandom::new(1 ^ 0x9e37_79b9);
    let (dx, dz, ds) = (rng.draw() * 256., rng.draw() * 256., rng.draw() * 256.);
    let (rx, rz, rs) = (
        cull_rng.draw() * 256.,
        cull_rng.draw() * 256.,
        cull_rng.draw() * 256.,
    );
    let noise = ImprovedNoise::new();
    let mut cull = Vec::with_capacity(COUNT * 4);
    let mut regions = Vec::with_capacity(COUNT);
    let mut dummy = Object3D::default();
    let mut placed = 0;
    for _ in 0..COUNT * 14 {
        if placed == COUNT {
            break;
        }
        let (x, z) = ((rng.draw() - 0.5) * SIZE, (rng.draw() - 0.5) * SIZE);
        let y = terrain.height(x, z);
        let altitude = (y - terrain.min) / (terrain.max - terrain.min);
        if !(0.12..=0.46).contains(&altitude) || terrain.slope(x, z) < 0.55 {
            continue;
        }
        let density = blend(-0.12, 0.22, noise.noise(x * 0.012 + dx, z * 0.012 + dz, ds))
            * blend(0.46, 0.46 - 0.14, altitude);
        if rng.draw() >= density {
            continue;
        }
        dummy.position.set(x, y - 0.4, z);
        dummy.set_rotation(
            (rng.draw() - 0.5) * 0.12,
            rng.draw() * TAU,
            (rng.draw() - 0.5) * 0.12,
        );
        let scale = 0.7 + rng.draw() * rng.draw() * (1.8 - 0.7);
        dummy.scale.set(
            scale * (0.85 + rng.draw() * 0.3),
            scale,
            scale * (0.85 + rng.draw() * 0.3),
        );
        dummy.update_matrix();
        instances.set_matrix_at(placed, &dummy.matrix);
        cull.extend([
            x as f32,
            dummy.position.y as f32,
            z as f32,
            cull_rng.draw() as f32,
        ]);
        regions
            .push((noise.noise(x * 0.02 + rx, z * 0.02 + rz, rs) * 0.6 + 0.5).clamp(0., 1.) as f32);
        placed += 1;
    }
    instances.count = placed;
    let geometry = Rc::get_mut(&mut instances.mesh.geometry).unwrap();
    geometry.set_attribute("cull", BufferAttribute::new_instanced(cull, 4));
    geometry.set_attribute("region", BufferAttribute::new_instanced(regions, 1));
    drop(object);
    mesh
}

pub fn material(from: NodeRef, to: NodeRef, camera: NodeRef) -> MeshStandardNodeMaterial {
    let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 0.88, 0.);
    let cull = attribute("cull", Type::Vec4);
    let d = distance(cull.xyz(), &camera);
    let t = d.sub(&from).div(to.sub(from));
    material.position_node = Some(position_local().mul(step(t, cull.w())));
    let ao = attribute("ao", Type::F32);
    let region = attribute("region", Type::F32);
    let deep = mix(color(0x1d3318), color(0x2e4420), &region);
    let bright = mix(color(0x4c6a2e), color(0x6e8a40), region);
    let fade = bind(smoothstep(280., 25., distance(position_world(), camera)));
    let noise = |scale| mx_noise_float(position_world().mul(scale), 1., 0.);
    let c = to_var(None, float(0.));
    let compute = c.assign(noise(0.9).add(noise(3.1).mul(0.5)).mul(&fade));
    let clump = bind(block(
        vec![c.clone(), if_then(fade.greater_than(0.01), vec![compute])],
        c,
    ));
    let lit = ao.mul(0.5).add(0.32).add(clump.mul(0.18)).clamp(0., 1.);
    material.color_node = Some(mix(deep, bright, lit));
    material.normal_node = Some(bump(bind(clump.mul(0.22)), float(1.)));
    material
}
