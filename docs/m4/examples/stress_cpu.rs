use std::{io::Write, time::Instant};
use three_rs::{
    core::Object3D,
    loaders::ObjLoader,
    math::{CoordinateSystem, Frustum, Matrix4, Sphere, Vector3 as V},
    objects::Payload,
};
fn tick(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn ready() {
    println!("ready");
    std::io::stdout().flush().unwrap();
}
fn hash(h: u32, x: u32) -> u32 {
    (h ^ x).wrapping_mul(16777619)
}
fn main() {
    let mode = std::env::args().nth(1).unwrap();
    let film = std::env::var_os("FILM").is_some();
    let mut times = vec![];
    let mut checks = vec![];
    match mode.as_str() {
        "graph" | "start" => {
            let root = Object3D::new_node();
            for i in 0..100 {
                let g = Object3D::new_node();
                g.borrow_mut().position.set(
                    (i % 10) as f64 * 40. - 180.,
                    0.,
                    -((i / 10) * 32 + 20) as f64,
                );
                root.add(&g);
                for j in 0..500 {
                    let n = Object3D::new_node();
                    n.borrow_mut().position.set(
                        (j % 25) as f64 - 12.,
                        ((i * 31 + j * 17) % 43) as f64 - 21.,
                        (j / 25) as f64 - 10.,
                    );
                    g.add(&n);
                }
            }
            let mut mat = Matrix4::default();
            mat.make_perspective(-0.6, 0.6, 0.4, -0.4, 1., 280., CoordinateSystem::WebGl);
            let mut fr = Frustum::default();
            fr.set_from_projection_matrix(&mat, CoordinateSystem::WebGl, false);
            for f in 0..(if mode == "start" { 1 } else { 100 }) {
                let t = Instant::now();
                root.borrow_mut().position.x = (f as f64 * 0.063).sin() * 110.;
                root.update_matrix_world(true);
                let mut count = 0;
                let mut h = 2166136261;
                let mut sphere = Sphere::new(V::default(), 0.5);
                root.traverse(&mut |node| {
                    let n = node.borrow();
                    if !n.children.is_empty() {
                        return;
                    }
                    sphere.center.set_from_matrix_position(&n.matrix_world);
                    let visible = fr.intersects_sphere(&sphere) as u32;
                    h = hash(h, visible);
                    count += visible;
                });
                times.push(tick(t));
                checks.push((h, count));
                if f == 0 {
                    ready()
                }
            }
        }
        "cloth" => {
            let mut p: Vec<_> = (0..16384)
                .map(|i| V::new((i % 128) as f64 - 63.5, 75. - (i / 128) as f64, 0.))
                .collect();
            let mut prev = p.clone();
            let mut filmdata = vec![];
            for f in 0..(if film { 192 } else { 100 }) {
                let t = Instant::now();
                let wind = V::new(
                    0.004,
                    -0.035,
                    (0.023 * (f as f64 * 0.065).cos()) as f32 as f64,
                );
                for i in 128..p.len() {
                    let old = p[i];
                    let mut v = old;
                    v.sub(&prev[i]);
                    p[i].add_scaled_vector(&v, 0.992).add(&wind);
                    prev[i] = old;
                }
                let ball = V::new((24. * (f as f64 * 0.04).sin()) as f32 as f64, 4., -12.);
                for _ in 0..6 {
                    for i in 128..p.len() {
                        for j in [i - 128, i - 1] {
                            if j == i - 1 && i % 128 == 0 {
                                continue;
                            }
                            let mut d = p[i];
                            d.sub(&p[j]);
                            let k = 1. - 1. / d.length();
                            if j < 128 {
                                p[i].add_scaled_vector(&d, -k);
                            } else {
                                p[i].add_scaled_vector(&d, -k * 0.5);
                                p[j].add_scaled_vector(&d, k * 0.5);
                            }
                        }
                        let mut d = p[i];
                        d.sub(&ball);
                        let l = d.length();
                        if l < 32. {
                            p[i].add_scaled_vector(&d, 32. / l - 1.);
                        }
                    }
                }
                times.push(tick(t));
                if f == 0 {
                    ready()
                }
                let mut h = 2166136261;
                for v in &p {
                    for x in [v.x, v.y, v.z] {
                        assert!(x.is_finite());
                        h = hash(h, (x as f32).to_bits());
                        if film {
                            filmdata.extend((x as f32).to_le_bytes());
                        }
                    }
                }
                checks.push((h, p.len() as u32));
            }
            if film {
                std::fs::write("cloth.bin", filmdata).unwrap();
            }
        }
        "parse" | "load" => {
            let file = std::env::args().nth(2).unwrap();
            let src = if mode == "parse" {
                std::fs::read_to_string(&file).unwrap()
            } else {
                String::new()
            };
            let loader = ObjLoader::new();
            for i in 0..(if mode == "load" { 1 } else { 4 }) {
                let t = Instant::now();
                let obj = if mode == "load" {
                    loader.load(&file)
                } else {
                    loader.parse(&src)
                }
                .unwrap();
                times.push(tick(t));
                if i == 0 {
                    ready()
                }
                let mut h = 2166136261;
                let mut n = 0;
                for child in obj.group.children() {
                    let b = child.borrow();
                    let Payload::Mesh(m) = &b.payload else {
                        panic!()
                    };
                    for a in ["position", "normal", "uv"] {
                        let attr = m.geometry.get_attribute(a).unwrap();
                        for x in attr.array().iter() {
                            assert!(x.is_finite());
                            h = hash(h, x.to_bits());
                            n += 1;
                        }
                    }
                }
                checks.push((h, n));
            }
        }
        _ => panic!(),
    }
    println!("{}", serde_json::json!([times, checks]));
}
