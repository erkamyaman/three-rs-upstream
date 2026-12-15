//! Resolve software samples from their triangle and instance payload.
//! The two paths share meshlet colors and a repeating UV grid texture.
use super::{scan, Buffers, Settings, INST_MASK, MAX_HARDWARE, TRI_BITS, TRI_MASK};
use std::rc::Rc;
use three_rs::core::{BufferAttribute, IndirectStorageBufferAttribute};
use three_rs::nodes::tsl::{
    block, float, if_then, position_geometry, screen_coordinate, texture_grad, texture_uv, to_var,
    to_varying, to_varying_with_interpolation, uint, vec2_join, vec4, vec4_join, vertex_index,
    Interpolation, StorageArray,
};
use three_rs::nodes::NodeRef;
use three_rs::{plane_geometry, BufferGeometry, Mesh, MeshBasicNodeMaterial, Scene};

fn debug_color(buffers: &Buffers, instance: NodeRef, triangle: NodeRef) -> NodeRef {
    let id = buffers
        .geometry
        .ids
        .element(triangle)
        .add(instance.mul(uint(1000)));
    let id = id.mul(uint(747796405)).add(uint(289559509));
    let id = id
        .shift_right(uint(16))
        .bit_xor(id.clone())
        .mul(uint(277803737));
    let id = id.shift_right(uint(16)).bit_xor(id.clone());
    let [r, g, b] = [0, 8, 16].map(|i| {
        id.shift_right(uint(i))
            .bit_and(uint(255))
            .to_float()
            .div(255.)
            .mul(0.8)
            .add(0.2)
    });
    vec4_join(vec![r, g, b, float(1.)])
}

pub fn hardware(
    buffers: &Buffers,
    settings: &Settings,
    draw: &IndirectStorageBufferAttribute,
) -> Scene {
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute(
        "position",
        BufferAttribute::new(vec![0.; MAX_HARDWARE as usize * 9], 3),
    );
    geometry.set_indirect(draw.clone());
    let queue = buffers
        .hardware
        .element(vertex_index().div(uint(3)).add(uint(1)));
    let instance = queue.shift_right(uint(TRI_BITS));
    let triangle = queue.bit_and(uint(TRI_MASK));
    let vertex = buffers
        .geometry
        .indices
        .element(triangle.mul(uint(3)).add(vertex_index().modulo(uint(3))));
    let uv = to_varying(None, buffers.geometry.uv.element(vertex.clone()));
    let v = buffers.geometry.vertices.element(vertex);
    let mut mat = MeshBasicNodeMaterial::new();
    mat.position_node = Some(buffers.world.element(instance).mul(v).xyz());
    let payload = to_varying_with_interpolation(None, queue, Interpolation::FlatFirst);
    let hash = debug_color(
        buffers,
        payload.shift_right(uint(TRI_BITS)),
        payload.bit_and(uint(TRI_MASK)),
    );
    mat.fragment_node = Some(
        settings
            .textured
            .equal(0.)
            .select(hash, texture_uv(&settings.texture, uv)),
    );
    let mesh = Mesh::new(Rc::new(geometry), mat);
    mesh.borrow_mut().frustum_culled = false;
    let scene = Scene::new();
    scene.add(&mesh);
    scene
}

// Perspective-correct interpolation and explicit UV derivatives. Neighboring
// fragments may belong to completely different triangles or instances.
fn sample(
    buffers: &Buffers,
    settings: &Settings,
    instance: NodeRef,
    triangle: NodeRef,
    at: NodeRef,
) -> NodeRef {
    let p = scan::project(buffers, instance, triangle.clone());
    let s = p.clone().map(|v| {
        to_var(
            None,
            v.xy()
                .div(v.w())
                .add(1.)
                .mul(0.5)
                .mul(settings.size.clone()),
        )
    });
    let weights = scan::barycentric(&s, &at);
    let q = p.clone().map(|v| float(1.).div(v.w()));
    let numerators = [0, 1, 2].map(|i| weights[i].mul(q[i].clone()));
    let denom = numerators[0]
        .add(numerators[1].clone())
        .add(numerators[2].clone());
    let divisor = to_var(None, denom.equal(0.).select(float(1.), denom));
    let tex = [0, 1, 2].map(|i| {
        let k = buffers
            .geometry
            .indices
            .element(triangle.mul(uint(3)).add(uint(i)));
        buffers.geometry.uv.element(k)
    });
    let [a, b, c] = [0, 1, 2].map(|i| tex[i].mul(numerators[i].div(divisor.clone())));
    let uv = to_var(None, a.add(b).add(c));
    let derivative = |delta: [NodeRef; 3]| {
        let [a, b, c] = [0, 1, 2].map(|i| {
            delta[i]
                .negate()
                .mul(q[i].clone())
                .mul(tex[i].sub(uv.clone()))
        });
        a.add(b).add(c).div(divisor.clone())
    };
    let (dx, dy) = scan::increments(&s);
    let color = texture_grad(
        &settings.texture,
        uv.clone(),
        derivative(dx),
        derivative(dy),
    );
    let mut body = p.to_vec();
    body.extend(s);
    body.extend([divisor, uv]);
    block(body, color)
}

pub fn resolve(
    buffers: &Buffers,
    settings: &Settings,
    triangles: &StorageArray,
    instances: &StorageArray,
) -> Scene {
    let size = &settings.size;
    let at = vec2_join(vec![
        screen_coordinate().x(),
        size.y().sub(screen_coordinate().y()),
    ]);
    let pixel = at
        .y()
        .floor()
        .to_uint()
        .mul(size.x().to_uint())
        .add(at.x().floor().to_uint());
    let packed = triangles.element(pixel.clone());
    let depth = packed.shift_right(uint(TRI_BITS));
    let d = depth.to_float().div(INST_MASK as f64);
    let d2 = d.mul(d.clone());
    let triangle = packed.bit_and(uint(TRI_MASK));
    let instance = instances.element(pixel).bit_and(uint(INST_MASK));
    let hash = debug_color(buffers, instance.clone(), triangle.clone());
    let grid = sample(buffers, settings, instance, triangle, at);
    let out = to_var(None, vec4(0.1, 0.1, 0.1, 1.));
    let shade = if_then(
        depth.greater_than(uint(0)),
        vec![out.assign(settings.textured.equal(0.).select(hash, grid))],
    );
    let mut mat = MeshBasicNodeMaterial::new();
    mat.vertex_node = Some(vec4_join(vec![position_geometry(), float(1.)]));
    mat.fragment_node = Some(block(vec![out.clone(), shade], out));
    mat.depth_node = Some(d2.mul(d2.clone()).one_minus());
    let plane = Mesh::new(Rc::new(plane_geometry(2., 2., 1, 1)), mat);
    plane.borrow_mut().frustum_culled = false;
    let scene = Scene::new();
    scene.add(&plane);
    scene
}
