//! Native version of the page's HTML subgroup demonstration. Rasterize the
//! pinned Droid Sans Mono outlines only when the panel's state changes.
use three_rs::loaders::{Font, FontLoader, TextDirection};
use three_rs::nodes::tsl::texture;
use three_rs::testing::{three_js_dir, DeterministicRandom};
use three_rs::{MeshBasicNodeMaterial, QuadMesh, Renderer, Texture};

const WIDTH: usize = 800;
const HEIGHT: usize = 270;
const THREADS: usize = 16;
const SUBGROUP: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Adding,
    Showing,
    Done,
}
pub struct Panel {
    font: Font,
    map: Texture,
    quad: QuadMesh,
    inputs: [u8; THREADS],
    hover: Option<f64>,
    phase: Phase,
}

impl Panel {
    pub fn new() -> Self {
        let font = FontLoader::new()
            .load(three_js_dir().join("examples/fonts/droid/droid_sans_mono_regular.typeface.json"))
            .unwrap();
        let mut rng = DeterministicRandom::new();
        let inputs = std::array::from_fn(|_| (rng.next() * 9.) as u8 + 1);
        let map = Texture::data_rgba8(
            WIDTH as u32,
            HEIGHT as u32,
            paint(&font, &inputs, Phase::Idle),
        );
        map.set_color_space(three_rs::ColorSpace::Srgb);
        let mut material = MeshBasicNodeMaterial::new();
        material.color_node = Some(texture(&map).rgb());
        Self {
            font,
            map,
            quad: QuadMesh::new(material),
            inputs,
            hover: None,
            phase: Phase::Idle,
        }
    }

    fn size(w: f64, h: f64) -> (f64, f64) {
        let scale = (w / WIDTH as f64).min(h / HEIGHT as f64).min(1.);
        (
            (WIDTH as f64 * scale).floor(),
            (HEIGHT as f64 * scale).floor(),
        )
    }

    pub fn pointer(&mut self, w: f64, h: f64, x: f64, y: f64, now: f64) {
        let (width, height) = Self::size(w, h);
        let hovered =
            (x - w / 2.).abs() < width / 2. && (h - height * 0.8..h - height * 0.07).contains(&y);
        if hovered {
            self.hover.get_or_insert(now);
        } else {
            self.hover = None;
        }
    }

    pub fn draw(&mut self, renderer: &mut Renderer, w: f64, h: f64, now: f64) {
        let phase = match self.hover {
            None => Phase::Idle,
            Some(t) if now - t < 1000. => Phase::Adding,
            Some(t) if now - t < 1500. => Phase::Showing,
            _ => Phase::Done,
        };
        if phase != self.phase {
            self.map.set_data(paint(&self.font, &self.inputs, phase));
            self.phase = phase;
        }
        let (width, height) = Self::size(w, h);
        let x = ((w - width) / 2.).floor();
        if width >= 1. && height >= 1. {
            renderer.set_viewport(x, h - height, width, height);
            renderer.set_scissor(x, h - height, width, height);
            renderer.render_quad(&self.quad);
        }
    }
}

struct Drawing<'a> {
    font: &'a Font,
    pixels: Vec<u8>,
}

impl Drawing<'_> {
    // Fill the even-odd contours on four sub-scanlines per pixel. The
    // monospaced font's advance is used for centering, including spaces.
    fn line(&mut self, s: &str, center: f64, baseline: i32, advance: f64, tone: u8) {
        let x = center - advance * (s.len() as f64) / 2.;
        let scale = advance * self.font.data["resolution"].as_f64().unwrap()
            / self.font.data["glyphs"]["A"]["ha"].as_f64().unwrap();
        for shape in self.font.generate_shapes(s, scale, TextDirection::Ltr) {
            let pts = shape.extract_points(5);
            let mut crossings = Vec::new();
            for row in baseline - 14..baseline + 5 {
                for dy in 0..4 {
                    let y = (baseline - row) as f64 - (dy as f64 + 0.5) / 4.;
                    crossings.clear();
                    for contour in std::iter::once(&pts.shape).chain(&pts.holes) {
                        for (a, b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
                            if (a.y > y) != (b.y > y) {
                                crossings.push(x + a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
                            }
                        }
                    }
                    crossings.sort_by(f64::total_cmp);
                    for pair in crossings.as_chunks::<2>().0 {
                        let a = pair[0];
                        let b = pair[1] + if tone == 255 { 0.8 } else { 0.35 };
                        for col in a.floor() as usize..(b.ceil() as usize).min(WIDTH) {
                            let fill = (b.min(col as f64 + 1.) - a.max(col as f64)).max(0.);
                            let p = &mut self.pixels[row as usize * WIDTH + col];
                            *p = p
                                .saturating_add((fill * (tone - 17) as f64 / 4.) as u8)
                                .min(tone);
                        }
                    }
                }
            }
        }
    }

    fn thread(&mut self, left: usize, top: usize, value: u8) {
        for y in 0..42 {
            for x in 0..42 {
                let d = x.min(41 - x).min(y.min(41 - y));
                let corner = x.min(41 - x) + y.min(41 - y);
                let pixel = if corner < 2 {
                    17
                } else if d == 0 || corner == 2 {
                    71
                } else {
                    30 - y as u8 * 4 / 10
                };
                self.pixels[(top + y) * WIDTH + left + x] = pixel;
            }
        }
        self.line(
            &value.to_string(),
            left as f64 + 21.,
            top as i32 + 26,
            8.4,
            255,
        );
    }
}

fn paint(font: &Font, inputs: &[u8; THREADS], phase: Phase) -> Vec<u8> {
    let mut g = Drawing {
        font,
        pixels: vec![17; WIDTH * HEIGHT],
    };
    for row in g.pixels.as_chunks_mut::<WIDTH>().0 {
        row[..2].fill(34);
    }
    let mid = WIDTH as f64 / 2. + 2.;
    g.line(
        &format!(
            "Subgroup Reduction Explanation (Subgroup Size: {SUBGROUP}, Workgroup Size: {THREADS})"
        ),
        mid,
        32,
        9.15,
        255,
    );
    g.line(
        "Use subgroupAdd() to capture reduction of each workgroup's subgroups (Hover for",
        mid,
        77,
        9.4,
        170,
    );
    g.line("animation)", mid, 101, 9.4, 170);
    let reduced = matches!(phase, Phase::Showing | Phase::Done);
    for (group, values) in inputs.as_chunks::<SUBGROUP>().0.iter().enumerate() {
        let x = 6 + group * (46 * SUBGROUP + 20);
        let center = x as f64 + 90.;
        let first = group * SUBGROUP;
        let sum = values.iter().sum();
        if matches!(phase, Phase::Adding | Phase::Showing) {
            g.line("subgroupAdd()", center, 125, 7.8, 255);
        }
        for (lane, &input) in values.iter().enumerate() {
            g.thread(x + 46 * lane, 130, if reduced { sum } else { input });
        }
        g.line(
            &format!("Threads {first}-{}", first + SUBGROUP - 1),
            center,
            186,
            7.8,
            128,
        );
        g.thread(
            mid as usize - 90 + 46 * group,
            196,
            if reduced { sum } else { 0 },
        );
    }
    g.pixels.into_iter().flat_map(|v| [v, v, v, 255]).collect()
}
