// A dispatched workgroup processes one 64-triangle chunk. Small projected
// triangles walk their bounding boxes in screen space with incremental edge
// functions. Large boxes are deferred to the ordinary triangle pipeline.
use super::{Buffers, Settings, INST_BITS, MAX_HARDWARE, MAX_WORK, TRI_BITS};
use three_rs::core::IndirectStorageBufferAttribute;
use three_rs::nodes::tsl::{
    atomic_add, atomic_load, atomic_max, atomic_store, float, if_else, if_then, instance_index,
    loop_options, storage_struct, struct_type, to_const, to_var, uint, StorageArray, StructMember,
};
use three_rs::nodes::{ComputeFlow, NodeRef, Type};

pub fn edge(a: &NodeRef, b: &NodeRef, p: &NodeRef) -> NodeRef {
    p.y()
        .sub(a.y())
        .mul(b.x().sub(a.x()))
        .sub(p.x().sub(a.x()).mul(b.y().sub(a.y())))
}

pub fn project(buffers: &Buffers, instance: NodeRef, triangle: NodeRef) -> [NodeRef; 3] {
    let mvp = buffers.mvp.element(instance);
    [0, 1, 2].map(|corner| {
        let v = buffers
            .geometry
            .indices
            .element(triangle.mul(uint(3)).add(uint(corner)));
        to_const(None, mvp.mul(buffers.geometry.vertices.element(v)))
    })
}

pub fn barycentric(s: &[NodeRef; 3], p: &NodeRef) -> [NodeRef; 3] {
    [0, 1, 2].map(|i| edge(&s[(i + 1) % 3], &s[(i + 2) % 3], p))
}

pub fn increments(s: &[NodeRef; 3]) -> ([NodeRef; 3], [NodeRef; 3]) {
    let dx = [0, 1, 2].map(|i| s[(i + 1) % 3].y().sub(s[(i + 2) % 3].y()));
    let dy = [0, 1, 2].map(|i| s[(i + 2) % 3].x().sub(s[(i + 1) % 3].x()));
    (dx, dy)
}

struct Triangle<'a> {
    id: NodeRef,
    instance: NodeRef,
    ndc: [NodeRef; 3],
    lo: NodeRef,
    hi: NodeRef,
    screen: [NodeRef; 3],
    width: NodeRef,
    tri: &'a StorageArray,
    inst: &'a StorageArray,
}

impl Triangle<'_> {
    // Same two packed depth words as Three. Higher four-root reversed depth
    // wins. Integer ties within one depth bin select the larger index.
    fn write(&self, pixel: NodeRef, z: &NodeRef) -> NodeRef {
        let value = z.one_minus().sqrt().sqrt();
        let td = value.mul(f64::from(u32::MAX >> TRI_BITS)).to_uint();
        let id = value.mul(f64::from(u32::MAX >> INST_BITS)).to_uint();
        let packed_t = td.shift_left(uint(TRI_BITS)).bit_or(self.id.clone());
        let packed_i = id.shift_left(uint(INST_BITS)).bit_or(self.instance.clone());
        let t = self.tri.element(pixel.clone());
        let i = self.inst.element(pixel);
        let nearest = atomic_load(t.clone()).shift_right(uint(TRI_BITS));
        if_then(
            td.greater_than_equal(nearest),
            vec![atomic_max(t, packed_t), atomic_max(i, packed_i)],
        )
    }

    fn draw(&self) -> Vec<NodeRef> {
        let s = &self.screen;
        let area = to_const(None, edge(&s[0], &s[1], &s[2]));
        let at = self.lo.add(0.5);
        let (dx, dy) = increments(s);
        let start = barycentric(s, &at);
        // Bias the already rounded edge value. Combining the operations
        // changes depth tie-breaking for subpixel triangles on Metal.
        let rows = start.map(|v| to_var(None, v));
        let biases = [0, 1, 2].map(|k| {
            let top_left = dx[k]
                .less_than(0.)
                .or(dx[k].equal(0.).and(dy[k].greater_than(0.)));
            rows[k].add_assign(top_left.select(float(0.), float(-1e-5)))
        });
        let depth = |weights: &[NodeRef; 3]| {
            let [a, b, c] = [0, 1, 2].map(|k| weights[k].div(area.clone()).mul(self.ndc[k].z()));
            a.add(b).add(c)
        };
        let first_depth = to_var(None, depth(&rows));
        let mut draw = vec![area.clone()];
        draw.extend(rows.clone());
        draw.extend(biases);
        draw.push(first_depth.clone());
        draw.push(loop_options(
            "row",
            Type::U32,
            self.lo.y().to_uint(),
            self.hi.y().to_uint(),
            "<=",
            |y| {
                let weights = rows.clone().map(|w| to_var(None, w));
                let z = to_var(None, first_depth.clone());
                let mut line = weights.to_vec();
                line.push(z.clone());
                line.push(loop_options(
                    "col",
                    Type::U32,
                    self.lo.x().to_uint(),
                    self.hi.x().to_uint(),
                    "<=",
                    |x| {
                        let coverage = weights.iter().fold(
                            z.greater_than_equal(0.).and(z.less_than_equal(1.)),
                            |inside, w| inside.and(w.greater_than_equal(0.)),
                        );
                        let pixel = y.mul(self.width.clone()).add(x);
                        let mut fragment = vec![if_then(coverage, vec![self.write(pixel, &z)])];
                        fragment.extend((0..3).map(|k| weights[k].add_assign(dx[k].clone())));
                        fragment.push(z.add_assign(depth(&dx)));
                        fragment
                    },
                ));
                line.extend((0..3).map(|k| rows[k].add_assign(dy[k].clone())));
                line.push(first_depth.add_assign(depth(&dy)));
                line
            },
        ));
        draw
    }

    fn defer(&self, hardware: &StorageArray) -> Vec<NodeRef> {
        let queue = hardware.to_atomic();
        let n = to_var(None, atomic_add(queue.element(uint(0)), uint(1)));
        let send = if TRI_BITS + INST_BITS > 32 {
            // Helmet LODs reserve independent 16-bit triangle and 17-bit
            // instance indices, so this queue stores two words per item.
            let slot = n.mul(uint(2)).add(uint(1));
            vec![
                atomic_store(queue.element(slot.clone()), self.instance.clone()),
                atomic_store(queue.element(slot.add(uint(1))), self.id.clone()),
            ]
        } else {
            let payload = self
                .instance
                .shift_left(uint(TRI_BITS))
                .bit_or(self.id.clone());
            vec![atomic_store(queue.element(n.add(uint(1))), payload)]
        };
        vec![n.clone(), if_then(n.less_than(uint(MAX_HARDWARE)), send)]
    }
}

pub fn kernel(
    buffers: &Buffers,
    settings: &Settings,
    triangles: &StorageArray,
    instances: &StorageArray,
) -> ComputeFlow {
    let i = instance_index();
    let item = to_var(None, buffers.work.element(i.div(uint(64))));
    let local = item.w().mul(uint(64)).add(i.modulo(uint(64)));
    let id = to_var(None, item.y().add(local.clone()));
    let p = project(buffers, item.x(), id.clone());
    let [a, b, c] = &p;
    let in_front = a
        .w()
        .greater_than(0.)
        .and(b.w().greater_than(0.))
        .and(c.w().greater_than(0.));
    let ndc = p.clone().map(|p| to_const(None, p.xyz().div(p.w())));
    let [a, b, c] = &ndc;
    let front = edge(a, b, c).greater_than(0.);
    let min = a.xy().min(b.xy().min(c.xy()));
    let max = a.xy().max(b.xy().max(c.xy()));
    let in_view = max
        .x()
        .greater_than(-1.)
        .and(min.x().less_than(1.))
        .and(max.y().greater_than(-1.))
        .and(min.y().less_than(1.));
    let size = &settings.size;
    let scale = |v: NodeRef| v.add(1.).mul(0.5).mul(size.clone());
    let screen = ndc.clone().map(|v| to_const(None, scale(v.xy())));
    let [a, b, c] = &screen;
    let lo = to_const(None, a.min(b.min(c.clone())).max(0.).floor());
    let hi = to_const(None, a.max(b.max(c.clone())).min(size.sub(1.)).floor());
    let span = hi.sub(lo.clone());
    let small = span
        .x()
        .max(span.y())
        .less_than_equal(settings.max_size.clone());

    let tri = &triangles.to_atomic();
    let inst = &instances.to_atomic();
    let t = Triangle {
        id: id.clone(),
        instance: item.x(),
        ndc: ndc.clone(),
        lo: lo.clone(),
        hi: hi.clone(),
        screen: screen.clone(),
        width: size.x().to_uint(),
        tri,
        inst,
    };
    let mut project = screen.to_vec();
    project.extend([lo, hi]);
    project.push(if_else(small, t.draw(), t.defer(&buffers.hardware)));
    let mut clipped = ndc.to_vec();
    clipped.push(if_then(front.and(in_view), project));
    let mut check = vec![id];
    check.extend(p);
    check.push(if_then(in_front, clipped));
    let chunk = vec![item.clone(), if_then(local.less_than(item.z()), check)];
    let count = buffers.work_count.element(uint(0)).min(uint(MAX_WORK));
    ComputeFlow::new(
        vec![if_then(i.less_than(count.mul(uint(64))), chunk)],
        MAX_WORK as usize * 64,
    )
}

pub fn arguments(
    name: &'static str,
    fields: &[(&'static str, NodeRef)],
) -> (IndirectStorageBufferAttribute, ComputeFlow) {
    let attr = IndirectStorageBufferAttribute::new(vec![0; fields.len()], fields.len());
    let layout = struct_type(
        name,
        fields
            .iter()
            .map(|(n, _)| StructMember::new(n, Type::U32))
            .collect(),
    );
    let args = storage_struct(&attr, layout);
    let body = fields
        .iter()
        .map(|(k, v)| args.get(k).assign(v.clone()))
        .collect();
    (attr, ComputeFlow::new(body, 1))
}

pub fn clear(buffers: &Buffers, triangles: &StorageArray, instances: &StorageArray) -> ComputeFlow {
    let count = triangles.count();
    let mut clear = ComputeFlow::new(
        vec![
            atomic_store(triangles.to_atomic().element(instance_index()), uint(0)),
            atomic_store(instances.to_atomic().element(instance_index()), uint(0)),
            if_then(
                instance_index().equal(uint(0)),
                vec![
                    atomic_store(buffers.work_count.to_atomic().element(uint(0)), uint(0)),
                    atomic_store(buffers.hardware.to_atomic().element(uint(0)), uint(0)),
                ],
            ),
        ],
        count,
    );
    clear.workgroup_size = [256, 1, 1];
    clear
}
