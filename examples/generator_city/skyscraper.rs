//! SkyscraperGenerator.js. All transforms are authored in the local frame
//! of each facade, then baked into a single unindexed mesh. Room attributes
//! group adjacent windows into one parallax interior.
use std::f64::consts::FRAC_PI_2;
use three_rs::core::BufferAttribute;
use three_rs::extras::{Path, Shape};
use three_rs::geometries::{
    box_geometry, extrude_geometry, lathe_geometry, plane_geometry, shape_geometry,
    ExtrudeGeometryOptions,
};
use three_rs::math::math_utils::SeededRandom;
use three_rs::{BufferGeometry, Matrix3, Matrix4, Vector2, Vector3};

pub const PALETTE: [u32; 17] = [
    0xa8553c, 0x9c4a34, 0x8a6a52, 0x7d6450, 0xc4a370, 0xb89a6f, 0xc2b183, 0xc6c0b2, 0xc6c0b2,
    0xbdb7a8, 0xd1ccbe, 0xb4afa1, 0x9a988f, 0x8b8983, 0xa5a39a, 0xdbd6cb, 0x7c868d,
];
const UP: Vector3 = Vector3::new(0., 1., 0.);
fn hash(n: f64) -> f64 {
    let s = n.sin() * 43758.5453;
    s - s.floor()
}
pub fn pick_color(seed: u32) -> u32 {
    let h = (f64::from(seed) * 12.9898).sin().abs() * 43758.5453;
    PALETTE[(h.fract() * PALETTE.len() as f64) as usize]
}

#[derive(Debug, Clone, Copy)]
pub struct Building {
    pub seed: u32,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub floor_height: f64,
    pub bay_width: f64,
    pub chamfer: f64,
    pub corner: [i32; 2],
    pub setback: f64,
    pub course_every: usize,
    pub pier: Option<[f64; 2]>,
}
impl Default for Building {
    fn default() -> Self {
        Self {
            seed: 7,
            width: 34.,
            depth: 28.,
            height: 100.,
            floor_height: 4.,
            bay_width: 2.6,
            chamfer: 5.,
            corner: [1, 1],
            setback: 1.5,
            course_every: 6,
            pier: None,
        }
    }
}

struct Style {
    width: f64,
    depth: f64,
    reveal: f64,
    course: f64,
    arch_ratio: f64,
    arch_rise: f64,
    arcade: bool,
    bay: f64,
    floor: f64,
    window: f64,
    shaft_floors: usize,
    base: f64,
    shaft: f64,
    crown: f64,
}

impl Style {
    fn new(b: Building) -> Self {
        let mut rng = SeededRandom::new(b.seed.max(1));
        let base_frac = 0.1 + rng.draw() * 0.07;
        let crown_frac = 0.08 + rng.draw() * 0.08;
        // randomStyle draws two footprint dimensions before the page overrides them.
        rng.draw();
        rng.draw();
        let [width, depth] = b
            .pier
            .unwrap_or([0.4 + rng.draw() * 0.4, 0.3 + rng.draw() * 0.3]);
        let reveal = 0.12 + rng.draw() * 0.1;
        let course = 0.5 + rng.draw() * 0.5;
        let arch_ratio = (1.5 + rng.draw() * 1.5).round();
        let arch_rise = 0.4 + rng.draw() * 0.5;
        let arcade = rng.draw() < 0.22;
        let snap = |x: f64| (x / 0.6).round() * 0.6;
        let floor = snap(b.floor_height).max(0.6 * 3.);
        let floors = (b.height / floor).round().max(3.);
        let base = (floors * base_frac).round().max(1.);
        let crown = (floors * crown_frac).round().max(1.);
        let shaft = (floors - base - crown).max(1.);
        Self {
            width: snap(width).max(0.6),
            depth,
            reveal,
            course,
            arch_ratio,
            arch_rise,
            arcade: arcade && base > 1.5,
            bay: snap(b.bay_width).max(0.6 * 3.),
            floor,
            window: snap(floor * 0.62),
            shaft_floors: shaft as usize,
            base: base * floor,
            crown: crown * floor,
            shaft: shaft * floor,
        }
    }
}

struct Face {
    origin: Vector3,
    u: Vector3,
    n: Vector3,
    len: f64,
}

fn footprint(b: Building, inset: f64, min_size: f64) -> Vec<Vector2> {
    let w = (b.width - inset * 2.).max(min_size) / 2.;
    let d = (b.depth - inset * 2.).max(min_size) / 2.;
    let cut = (b.chamfer - inset).min(w).min(d);
    let corners = [
        Vector2::new(w, d),
        Vector2::new(-w, d),
        Vector2::new(-w, -d),
        Vector2::new(w, -d),
    ];
    let mut points = Vec::new();
    for (i, v) in corners.iter().enumerate() {
        if cut > 0. && [v.x.signum() as i32, v.y.signum() as i32] == b.corner {
            for j in [(i + 3) % 4, (i + 1) % 4] {
                let mut p = *v;
                p.lerp(&corners[j], cut / v.distance_to(&corners[j]));
                points.push(p);
            }
        } else {
            points.push(*v);
        }
    }
    points
}

fn faces(points: &[Vector2]) -> Vec<Face> {
    points
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let b = points[(i + 1) % points.len()];
            let mut n = Vector3::new(b.y - a.y, 0., -(b.x - a.x)).normalized();
            if n.x * (a.x + b.x) + n.z * (a.y + b.y) < 0. {
                n.negate();
            }
            let u = UP.crossed(&n).normalized();
            let pa = Vector3::new(a.x, 0., a.y);
            let pb = Vector3::new(b.x, 0., b.y);
            let mut delta = pb;
            delta.sub(&pa);
            Face {
                origin: if delta.dot(&u) > 0. { pa } else { pb },
                u,
                n,
                len: pa.distance_to(&pb),
            }
        })
        .collect()
}

impl Face {
    fn point(&self, u: f64, v: f64, w: f64) -> Vector3 {
        let mut p = self.origin;
        p.add_scaled_vector(&self.u, u)
            .add_scaled_vector(&UP, v)
            .add_scaled_vector(&self.n, w);
        p
    }
    fn matrix(&self, u: f64, v: f64, w: f64) -> Matrix4 {
        let mut m = Matrix4::default();
        let p = self.point(u, v, w);
        m.make_basis(&self.u, &UP, &self.n)
            .set_position(p.x, p.y, p.z);
        m
    }
    fn rect(&self, u: f64, v: f64, w: f64, x: f64, y: f64, z: f64) -> Matrix4 {
        let mut m = self.matrix(u, v, w);
        m.scale(&Vector3::new(x, y, z));
        m
    }
    fn bays(&self, width: f64) -> (usize, f64) {
        let n = (self.len / width).floor().max(1.);
        (n as usize, (self.len - n * width) / 2.)
    }
    fn cornice(&self, parts: &mut Parts, bottom: f64, height: f64, depth: f64) {
        parts.trim.push(self.rect(
            self.len / 2.,
            bottom + height * 0.275,
            depth / 2.,
            self.len,
            height * 0.55,
            depth,
        ));
        parts.trim.push(self.rect(
            self.len / 2.,
            bottom + height * 0.775,
            depth * 0.85,
            self.len,
            height * 0.45,
            depth * 1.7,
        ));
    }
    fn wall(&self, parts: &mut Parts, bottom: f64, height: f64) {
        parts.walls.push(self.rect(
            self.len / 2.,
            bottom + height / 2.,
            -1.,
            self.len + 1.6,
            height,
            0.8,
        ));
    }
    fn tier(
        &self,
        p: &Style,
        parts: &mut Parts,
        bottom: f64,
        height: f64,
        pier_height: f64,
        ac: bool,
    ) {
        let (count, margin) = self.bays(p.bay);
        let floors = (height / p.floor).round().max(1.) as usize;
        let fh = height / floors as f64;
        let ac_w = ((p.bay - p.width) * 0.55).min(0.66);
        let ac_h = ac_w * 0.6;
        let ac_d = ac_w * 0.5;
        let ac_y = -p.window / 2. + ac_h / 2. + 0.1;
        for floor in 0..floors {
            let f = floor as f64;
            let cy = bottom + (f + 0.5) * fh;
            let seed = f * 12.9898 + self.origin.x * 0.07 + self.origin.z * 0.131;
            let span = if hash(seed) > 0.5 { 3 } else { 2 };
            let phase = (hash(seed + 1.) * span as f64).floor() as usize;
            for b in 0..count {
                let cx = margin + (b as f64 + 0.5) * p.bay;
                parts.windows.push(self.matrix(cx, cy, 0.));
                parts.glass.push(self.matrix(cx, cy, -p.reveal));
                let room = (b + phase) / span;
                let start = (room * span).saturating_sub(phase);
                let end = ((room + 1) * span - phase).min(count);
                let width = (end - start) as f64 * p.bay;
                let center =
                    self.point(margin + ((start + end) as f64 / 2.) * p.bay, cy, -p.reveal);
                parts.rooms.push((center, [width, fh - 1.]));
                if ac
                    && ac_w >= (p.bay - p.width) * 0.34
                    && hash(
                        f * 41.3 + b as f64 * 12.7 + self.origin.x * 0.13 + self.origin.z * 0.31,
                    ) < 0.12
                {
                    parts.ac.push(self.rect(
                        cx,
                        cy + ac_y,
                        ac_d / 2. - p.reveal + 0.04,
                        ac_w,
                        ac_h,
                        ac_d,
                    ));
                }
            }
        }
        self.wall(parts, bottom, height);
        let band = (p.floor - p.window) / 2.;
        for f in 0..=floors {
            let center = bottom + f as f64 * fh;
            let hi = (center + band).min(bottom + height);
            let lo = (center - band).max(bottom);
            if hi > lo {
                parts.bands.push(self.rect(
                    self.len / 2.,
                    (hi + lo) / 2.,
                    -0.3,
                    (self.len - 0.6).max(0.2),
                    hi - lo,
                    0.6,
                ));
            }
        }
        for i in 0..count {
            parts.pier(
                pier_height,
                self.matrix(margin + i as f64 * p.bay, bottom, 0.),
            );
        }
    }

    fn store(&self, p: &Style, parts: &mut Parts) {
        let h = p.floor;
        let fascia = 0.9_f64.min(h * 0.22);
        let gh = h - fascia - 0.5;
        let cy = 0.5 + gh / 2.;
        parts
            .store
            .push(self.rect(self.len / 2., 0.25, 0., self.len, 0.5, 0.55));
        parts
            .store
            .push(self.rect(self.len / 2., h - fascia / 2., 0.08, self.len, fascia, 0.72));
        self.wall(parts, 0., h);
        let width = (p.bay * 2.).max(4.);
        let (n, margin) = self.bays(width);
        for i in 0..n {
            let x = margin + i as f64 * width;
            let cx = x + width / 2.;
            let gw = width - p.width - 0.12;
            parts.pier(h, self.matrix(x, 0., 0.));
            parts.shop.push(self.rect(cx, cy, -0.18, gw, gh, 1.));
            parts.shop_rooms.push((self.point(cx, cy, -0.18), [gw, gh]));
            for u in [x + width / 3., x + width * 2. / 3.] {
                parts.mullions.push(self.rect(u, cy, 0., 0.08, gh, 0.16));
            }
            if hash(i as f64 * 23.7 + self.origin.x * 0.21 + self.origin.z * 0.11) < 0.5 {
                parts.awnings.push(self.rect(
                    cx,
                    h - fascia - 0.12,
                    1.3 / 2. + 0.05,
                    width - 0.3,
                    0.14,
                    1.3,
                ));
            }
        }
    }

    fn arcade(&self, p: &Style, parts: &mut Parts) {
        let width = p.bay * p.arch_ratio;
        let (count, margin) = self.bays(width);
        let sill = p.base * 0.04;
        let spring = p.base * 0.55;
        let apex = (p.base * 0.96).min(spring + width / 2. * (0.8 + p.arch_rise));
        let mut shape = Shape::new();
        shape
            .move_to(0., 0.)
            .line_to(self.len, 0.)
            .line_to(self.len, p.base)
            .line_to(0., p.base)
            .line_to(0., 0.);
        for i in 0..count {
            let cx = margin + (i as f64 + 0.5) * width;
            let hw = width * 0.34;
            let mut hole = Path::new();
            hole.move_to(cx - hw, sill)
                .line_to(cx - hw, spring)
                .quadratic_curve_to(cx - hw, apex, cx, apex)
                .quadratic_curve_to(cx + hw, apex, cx + hw, spring)
                .line_to(cx + hw, sill)
                .line_to(cx - hw, sill);
            shape.holes.push(hole);
        }
        let mut front = shape_geometry(&shape, 8).to_non_indexed();
        front.apply_matrix4(&self.matrix(0., 0., 0.));
        parts.extras.push(front);
        let mut reveals = Baked::default();
        for path in shape.get_points_holes(8) {
            for edge in path.windows(2) {
                let (a, b) = (edge[0], edge[1]);
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let len = dx.hypot(dy);
                let inv = if len > 0. { 1. / len } else { 1. };
                for (q, z) in [(a, 0.), (a, -1.1), (b, -1.1), (a, 0.), (b, -1.1), (b, 0.)] {
                    reveals.positions.extend([q.x as f32, q.y as f32, z]);
                    reveals
                        .normals
                        .extend([(dy * inv) as f32, (-dx * inv) as f32, 0.]);
                    reveals.uv.extend([0., 0.]);
                }
            }
        }
        let mut reveals = reveals.geometry();
        reveals.apply_matrix4(&self.matrix(0., 0., 0.));
        parts.extras.push(reveals);
        let mut back = plane_geometry(self.len, p.base, 1, 1);
        back.apply_matrix4(&self.matrix(self.len / 2., p.base / 2., -1.1 - 0.4));
        parts.extras.push(back.to_non_indexed());
    }
}

type Room = (Vector3, [f64; 2]);
#[derive(Default)]
struct Parts {
    windows: Vec<Matrix4>,
    glass: Vec<Matrix4>,
    rooms: Vec<Room>,
    walls: Vec<Matrix4>,
    bands: Vec<Matrix4>,
    shop: Vec<Matrix4>,
    shop_rooms: Vec<Room>,
    mullions: Vec<Matrix4>,
    store: Vec<Matrix4>,
    awnings: Vec<Matrix4>,
    piers: Vec<(i32, Vec<Matrix4>)>,
    trim: Vec<Matrix4>,
    ac: Vec<Matrix4>,
    finials: Vec<Matrix4>,
    extras: Vec<BufferGeometry>,
}
impl Parts {
    fn pier(&mut self, height: f64, matrix: Matrix4) {
        let key = (height * 1000.).round() as i32;
        if let Some((_, list)) = self.piers.iter_mut().find(|(k, _)| *k == key) {
            list.push(matrix);
        } else {
            self.piers.push((key, vec![matrix]));
        }
    }
}

#[derive(Default)]
struct Baked {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uv: Vec<f32>,
    part_id: Vec<f32>,
    center: Vec<f32>,
    size: Vec<f32>,
}

impl Baked {
    fn group(
        &mut self,
        pieces: &[BufferGeometry],
        transforms: &[Matrix4],
        part: f32,
        rigid: bool,
        rooms: &[Room],
    ) {
        for (i, matrix) in transforms.iter().enumerate() {
            let mut n = Matrix3::default();
            if rigid {
                n.set_from_matrix4(matrix);
            } else {
                n.get_normal_matrix(matrix);
            }
            let (center, size) = rooms.get(i).copied().unwrap_or_default();
            let center = center.to_array().map(|v| v as f32);
            let size = size.map(|v| v as f32);
            for piece in pieces {
                let pos = piece.position().unwrap().array();
                let normals = piece.normal().unwrap().array();
                let uv = piece.uv().unwrap().array();
                for (p, normal) in pos
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(normals.as_chunks::<3>().0)
                {
                    let read = |a: &[f32]| Vector3::new(a[0] as f64, a[1] as f64, a[2] as f64);
                    let point = read(p).apply_matrix4(matrix).to_array();
                    let normal = read(normal).apply_normal_matrix(&n).to_array();
                    self.positions.extend(point.map(|v| v as f32));
                    self.normals.extend(normal.map(|v| v as f32));
                    self.part_id.push(part);
                    self.center.extend(center);
                    self.size.extend(size);
                }
                self.uv.extend_from_slice(&uv);
            }
        }
    }
    fn geometry(self) -> BufferGeometry {
        let mut g = BufferGeometry::new();
        g.set_attribute("position", BufferAttribute::new(self.positions, 3));
        g.set_attribute("normal", BufferAttribute::new(self.normals, 3));
        g.set_attribute("uv", BufferAttribute::new(self.uv, 2));
        if !self.part_id.is_empty() {
            g.set_attribute("partId", BufferAttribute::new(self.part_id, 1));
            g.set_attribute("roomCenter", BufferAttribute::new(self.center, 3));
            g.set_attribute("roomSize", BufferAttribute::new(self.size, 2));
        }
        g
    }
}

fn slab(points: &[Vector2], y: f64) -> BufferGeometry {
    let mut center = Vector2::default();
    for p in points {
        center.add(p);
    }
    center.divide_scalar(points.len() as f64);
    let mut shape = Shape::new();
    for (i, p) in points.iter().enumerate() {
        let (dx, dz) = (center.x - p.x, center.y - p.y);
        let len = dx.hypot(dz);
        let x = p.x + dx / len * 0.8;
        let z = p.y + dz / len * 0.8;
        if i == 0 {
            shape.move_to(x, z);
        } else {
            shape.line_to(x, z);
        }
    }
    let mut opts = ExtrudeGeometryOptions::default();
    opts.depth = 0.6;
    opts.bevel_enabled = false;
    let mut g = extrude_geometry(&[shape], &opts);
    g.rotate_x(FRAC_PI_2).translate(0., y - 0.2, 0.);
    g
}

fn window(p: &Style) -> Vec<BufferGeometry> {
    let (w, h) = ((p.bay - p.width) / 2., p.window / 2.);
    let (iw, ih) = (w - 0.1, h - 0.1);
    let mut shape = Shape::new();
    shape
        .move_to(-w, -h)
        .line_to(w, -h)
        .line_to(w, h)
        .line_to(-w, h)
        .line_to(-w, -h);
    let mut hole = Path::new();
    hole.move_to(-iw, -ih)
        .line_to(-iw, ih)
        .line_to(iw, ih)
        .line_to(iw, -ih)
        .line_to(-iw, -ih);
    shape.holes.push(hole);
    let depth = p.reveal;
    let wall = |x, y, rx, ry, sw, sh| {
        let mut g = plane_geometry(sw, sh, 1, 1);
        g.rotate_x(rx).rotate_y(ry).translate(x, y, -depth / 2.);
        g.to_non_indexed()
    };
    let mut transom = plane_geometry(iw * 2., 0.05, 1, 1);
    transom.translate(0., p.window * 0.04, -depth + 0.02);
    vec![
        shape_geometry(&shape, 12).to_non_indexed(),
        wall(-iw, 0., 0., FRAC_PI_2, depth, ih * 2.),
        wall(iw, 0., 0., -FRAC_PI_2, depth, ih * 2.),
        wall(0., -ih, -FRAC_PI_2, 0., iw * 2., depth),
        wall(0., ih, FRAC_PI_2, 0., iw * 2., depth),
        transom.to_non_indexed(),
    ]
}

fn bake(p: &Style, parts: Parts) -> BufferGeometry {
    let mut baked = Baked::default();
    let cube = [box_geometry(1., 1., 1., 1, 1, 1).to_non_indexed()];
    let pane = [plane_geometry(p.bay - p.width - 0.2, p.window - 0.2, 1, 1).to_non_indexed()];
    let shop = [plane_geometry(1., 1., 1, 1).to_non_indexed()];
    baked.group(&window(p), &parts.windows, 2., true, &[]);
    baked.group(&pane, &parts.glass, 4., true, &parts.rooms);
    baked.group(&shop, &parts.shop, 6., false, &parts.shop_rooms);
    baked.group(&cube, &parts.mullions, 2., false, &[]);
    baked.group(&cube, &parts.store, 7., false, &[]);
    baked.group(&cube, &parts.awnings, 8., false, &[]);
    baked.group(&cube, &parts.bands, 0., false, &[]);
    for (key, matrices) in parts.piers {
        let h = key as f64 / 1000.;
        let mut back = box_geometry(p.width, h, p.depth * 0.6, 1, 1, 1);
        back.translate(0., h / 2., p.depth * 0.3);
        let sh = (h - 0.6).max(1.);
        let mut front = box_geometry(p.width * 0.55, sh, p.depth * 0.45, 1, 1, 1);
        front.translate(0., sh / 2., p.depth * 0.6 + p.depth * 0.225);
        baked.group(
            &[back.to_non_indexed(), front.to_non_indexed()],
            &matrices,
            1.,
            true,
            &[],
        );
    }
    baked.group(&cube, &parts.trim, 0., false, &[]);
    baked.group(&cube, &parts.ac, 5., false, &[]);
    let s = p.width;
    let finial = lathe_geometry(
        &[
            (0., 0.),
            (s * 0.9, 0.),
            (s * 0.9, s * 0.4),
            (s * 0.55, s),
            (0., s * 3.2),
        ],
        8,
    );
    baked.group(&[finial.to_non_indexed()], &parts.finials, 3., true, &[]);
    baked.group(&parts.extras, &[Matrix4::default()], 0., true, &[]);
    baked.group(&cube, &parts.walls, 0., false, &[]);
    baked.geometry()
}

impl Building {
    pub fn geometry(self) -> BufferGeometry {
        let p = Style::new(self);
        let shaft = footprint(self, 0., 0.);
        let crown = footprint(self, self.setback * p.bay, p.bay * 2.);
        let side = faces(&shaft);
        let upper = faces(&crown);
        let shoulder = p.base + p.shaft;
        let top = shoulder + p.crown;
        let cornice = p.course * 1.6;
        let mut parts = Parts::default();
        for f in &side {
            f.tier(&p, &mut parts, p.base, p.shaft, p.shaft, true);
        }
        for f in &upper {
            f.tier(&p, &mut parts, shoulder, p.crown, p.crown - cornice, false);
        }
        if !p.arcade && p.base > p.floor + 0.1 {
            for f in &side {
                f.tier(
                    &p,
                    &mut parts,
                    p.floor,
                    p.base - p.floor,
                    p.base - p.floor,
                    false,
                );
            }
        }
        for f in &side {
            if p.arcade {
                f.arcade(&p, &mut parts);
            } else {
                f.store(&p, &mut parts);
            }
            f.cornice(&mut parts, p.base - p.course, p.course, 0.5);
        }
        if self.course_every > 0 {
            for level in (self.course_every..p.shaft_floors).step_by(self.course_every) {
                for f in &side {
                    f.cornice(
                        &mut parts,
                        p.base + level as f64 * p.floor - p.course * 0.5,
                        p.course,
                        0.3,
                    );
                }
            }
        }
        for f in &upper {
            f.cornice(&mut parts, top - cornice, cornice, 0.9);
            parts.trim.push(f.rect(
                f.len / 2.,
                top + 0.7,
                p.depth * 0.4,
                f.len,
                1.4,
                p.depth * 0.8,
            ));
            let (n, margin) = f.bays(p.bay);
            for i in 0..n {
                let v = f.point(margin + i as f64 * p.bay, top, p.depth * 0.5);
                let mut m = Matrix4::default();
                m.set_position(v.x, v.y, v.z);
                parts.finials.push(m);
            }
        }
        parts.extras.push(slab(&shaft, shoulder));
        parts.extras.push(slab(&crown, top));
        bake(&p, parts)
    }
}
