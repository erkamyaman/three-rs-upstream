//! Hardware and visibility-buffer paths use the same PBR inputs and normal
//! mapping. A software pixel must reconstruct its gradients from its own
//! triangle since a neighbor might belong to a different helmet.
use super::{scan, Buffers, Output, Settings, INST_MASK, MAX_HARDWARE, TRI_BITS, TRI_MASK};
use std::rc::Rc;
use three_rs::core::{BufferAttribute, IndirectStorageBufferAttribute};
use three_rs::nodes::tsl::*;
use three_rs::nodes::NodeRef;
use three_rs::{BufferGeometry, Color, Mesh, MeshStandardNodeMaterial, ObjectRef, Texture};

type Triple = [NodeRef; 3];

struct Triangle {
    position: Triple,
    normal: Triple,
    uv: Triple,
}

impl Triangle {
    fn new(buffers: &Buffers, instance: NodeRef, triangle: NodeRef) -> Self {
        let g = &buffers.geometry;
        let world = buffers.world.element(instance);
        let ids = [0, 1, 2].map(|k| g.indices.element(triangle.mul(uint(3)).add(uint(k))));
        Self {
            position: ids
                .clone()
                .map(|i| to_var(None, world.mul(g.vertices.element(i)).xyz())),
            normal: ids.clone().map(|i| world.mul(g.normals.element(i)).xyz()),
            uv: ids.map(|i| g.uv.element(i)),
        }
    }

    fn tangent(&self, normal: &NodeRef) -> NodeRef {
        let [a, b, c] = &self.position;
        let [uv0, uv1, uv2] = &self.uv;
        let ab = uv1.sub(uv0);
        let ac = uv2.sub(uv0);
        let det = ab.x().mul(ac.y()).sub(ab.y().mul(ac.x()));
        let tangent = to_var(
            None,
            b.sub(a)
                .mul(ac.y())
                .sub(c.sub(a).mul(ab.y()))
                .mul(sign(det)),
        );
        tangent.sub(normal.mul(normal.dot(&tangent))).normalize()
    }
}

struct Surface {
    normal: NodeRef,
    tangent: NodeRef,
    uv: NodeRef,
    derivatives: [NodeRef; 2],
    id: NodeRef,
}

fn meshlet_color(id: NodeRef) -> NodeRef {
    let id = id.mul(uint(747796405)).add(uint(289559509));
    let id = id.shift_right(uint(16)).bit_xor(&id).mul(uint(277803737));
    let id = id.shift_right(uint(16)).bit_xor(&id);
    vec3_join(
        [0, 8, 16]
            .map(|shift| {
                id.shift_right(uint(shift))
                    .bit_and(uint(255))
                    .to_float()
                    .div(255.)
                    .mul(0.8)
                    .add(0.2)
            })
            .to_vec(),
    )
}

impl Surface {
    fn shade(
        &self,
        buffers: &Buffers,
        output: Output,
        sample: impl Fn(&Texture) -> NodeRef,
        depth: Option<NodeRef>,
    ) -> MeshStandardNodeMaterial {
        let source = &buffers.geometry.material;
        let n = &self.normal;
        let t = &self.tangent;
        let tex = |map: &Option<Texture>| sample(map.as_ref().expect("DamagedHelmet PBR texture"));
        let mapped = to_var(None, tex(&source.normal_map).xyz().mul(2.).sub(1.));
        let normal = t
            .mul(mapped.x())
            .add(n.cross(t).mul(mapped.y()))
            .add(n.mul(mapped.z()))
            .normalize();
        let mr = to_var(None, tex(&source.roughness_map));
        let ao = tex(&source.ao_map).x();
        let emissive = tex(&source.emissive_map).xyz();
        let mut material = MeshStandardNodeMaterial::standard(Color::from_hex(0xffffff), 1., 0.);
        let covered = |v: NodeRef| match &depth {
            Some(d) => block(vec![if_then(d.equal(uint(0)), vec![discard()])], v),
            None => v,
        };
        if output == Output::Default {
            let [dx, dy] = &self.derivatives;
            let kernel = dx.dot(dx).add(dy.dot(dy)).mul(2.).min(0.2);
            material.color_node = Some(covered(tex(&source.map)));
            material.normal_node = Some(
                camera_view_matrix()
                    .mul(vec4_join(vec![normal, float(0.)]))
                    .xyz()
                    .normalize(),
            );
            material.roughness_node = Some(mr.y().mul(mr.y()).add(kernel).sqrt());
            material.metalness_node = Some(mr.z());
            material.ao_node = Some(ao);
            material.emissive_node = Some(emissive);
        } else {
            let color = match output {
                Output::Default => unreachable!(),
                Output::Meshlet => meshlet_color(self.id.clone()),
                Output::GeometryNormal => n.mul(0.5).add(0.5),
                Output::NormalMap => normal.mul(0.5).add(0.5),
                Output::Uv => vec3_join(vec![self.uv.clone(), float(0.)]),
                Output::Roughness => mr.y().to(three_rs::nodes::Type::Vec3),
                Output::Metalness => mr.z().to(three_rs::nodes::Type::Vec3),
                Output::Ao => ao.to(three_rs::nodes::Type::Vec3),
                Output::Emissive => emissive,
            };
            material.fragment_node = Some(covered(vec4_join(vec![color, float(1.)])));
        }
        material
    }
}

fn id(instance: NodeRef, triangle: NodeRef) -> NodeRef {
    triangle
        .div(uint(64))
        .add(uint(1))
        .add(instance.mul(uint(1000)))
}

pub fn hardware(
    buffers: &Buffers,
    draw: &IndirectStorageBufferAttribute,
    output: Output,
) -> ObjectRef {
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute(
        "position",
        BufferAttribute::new(vec![0.; MAX_HARDWARE as usize * 9], 3),
    );
    geometry.set_indirect(draw.clone());
    let index = vertex_index().div(uint(3)).mul(uint(2)).add(uint(1));
    let instance = buffers.hardware.element(index.clone());
    let triangle = buffers.hardware.element(index.add(uint(1)));
    let tri = Triangle::new(buffers, instance.clone(), triangle.clone());
    let local = vertex_index().modulo(uint(3));
    let select = |[a, b, c]: Triple| {
        local
            .equal(uint(1))
            .select(b, local.equal(uint(2)).select(c, a))
    };
    let n = to_var(None, select(tri.normal.clone()).normalize());
    let normal = to_var(None, to_varying(None, n.clone()).normalize());
    let surface = Surface {
        uv: to_varying(None, select(tri.uv.clone())),
        tangent: to_varying(None, tri.tangent(&n)).normalize(),
        derivatives: [dpdx(&normal), dpdy(&normal)],
        normal,
        id: to_varying_with_interpolation(None, id(instance, triangle), Interpolation::FlatFirst),
    };
    let mut material = surface.shade(
        buffers,
        output,
        |map| texture_uv(map, surface.uv.clone()),
        None,
    );
    material.position_node = Some(select(tri.position));
    let mesh = Mesh::new(Rc::new(geometry), material);
    mesh.borrow_mut().frustum_culled = false;
    mesh.borrow_mut().render_order = 2.;
    mesh
}

fn safe(v: NodeRef) -> NodeRef {
    to_var(None, v.equal(0.).select(float(1.), v))
}

pub fn resolve(
    buffers: &Buffers,
    settings: &Settings,
    projection: &NodeRef,
    triangles: &StorageArray,
    instances: &StorageArray,
    output: Output,
) -> ObjectRef {
    let size = &settings.size;
    let at = vec2_join(vec![
        screen_coordinate().x(),
        size.y().sub(screen_coordinate().y()),
    ]);
    let pixel = at
        .y()
        .to_uint()
        .mul(size.x().to_uint())
        .add(at.x().to_uint());
    let packed = triangles.element(pixel.clone());
    let depth = packed.shift_right(uint(TRI_BITS));
    let d = depth.to_float().div(f64::from(u32::MAX >> TRI_BITS));
    let d2 = d.mul(&d);
    let triangle = packed.bit_and(uint(TRI_MASK));
    let instance = instances.element(pixel).bit_and(uint(INST_MASK));
    let tri = Triangle::new(buffers, instance.clone(), triangle.clone());
    let clip = tri
        .position
        .clone()
        .map(|pos| to_var(None, projection.mul(vec4_join(vec![pos, float(1.)]))));
    let screen = clip
        .clone()
        .map(|p| to_var(None, p.xy().div(p.w()).add(1.).mul(0.5).mul(size)));
    let area = safe(scan::edge(&screen[0], &screen[1], &screen[2]));
    let weights = scan::barycentric(&screen, &at).map(|w| to_var(None, w));
    let sum = |[a, b, c]: Triple| a.add(b).add(c);
    let q = [0, 1, 2].map(|i| to_var(None, weights[i].div(&area).div(clip[i].w())));
    let z = safe(sum(q.clone()));
    let interpolate =
        |values: &Triple| to_var(None, sum([0, 1, 2].map(|i| values[i].mul(q[i].div(&z)))));
    let inv_w = clip.map(|p| float(1.).div(p.w()));
    let denom = safe(sum([0, 1, 2].map(|i| weights[i].mul(&inv_w[i]))));
    let (dx, dy) = scan::increments(&screen);
    let gradient = |values: &Triple, center: &NodeRef| {
        [&dx, &dy].map(|delta| {
            to_var(
                None,
                sum([0, 1, 2].map(|i| delta[i].negate().mul(&inv_w[i]).mul(values[i].sub(center))))
                    .div(&denom),
            )
        })
    };
    let normal = to_var(None, interpolate(&tri.normal).normalize());
    let surface = Surface {
        uv: interpolate(&tri.uv),
        tangent: tri.tangent(&normal),
        derivatives: gradient(&tri.normal, &normal),
        normal,
        id: id(instance, triangle),
    };
    let [duvdx, duvdy] = gradient(&tri.uv, &surface.uv);
    let mut material = surface.shade(
        buffers,
        output,
        |map| texture_grad(map, surface.uv.clone(), duvdx.clone(), duvdy.clone()),
        Some(depth),
    );
    let view = to_var(
        None,
        camera_view_matrix()
            .mul(vec4_join(vec![interpolate(&tri.position), float(1.)]))
            .xyz(),
    );
    let mut overrides = OverrideNodes::default();
    overrides.position_view_direction = Some(view.negate().normalize());
    overrides.position_view = Some(view);
    material.context_overrides = Some(overrides);
    material.vertex_node = Some(vec4_join(vec![position_geometry(), float(1.)]));
    material.depth_node = Some(d2.mul(&d2).one_minus());
    let mut geometry = BufferGeometry::new();
    geometry.set_attribute(
        "position",
        BufferAttribute::new(vec![-1., -1., 0., 3., -1., 0., -1., 3., 0.], 3),
    );
    let mesh = Mesh::new(Rc::new(geometry), material);
    mesh.borrow_mut().frustum_culled = false;
    mesh.borrow_mut().render_order = 1.;
    mesh
}
