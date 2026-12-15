// Scan-convert a label using the pinned three.js font outlines. A callback
// supplies clipping and blending for the destination image.
use three_rs::loaders::{Font, TextDirection};
pub fn label(
    font: &Font,
    s: &str,
    (x, baseline): (f64, i32),
    advance: f64,
    weight: f64,
    width: usize,
    mut paint: impl FnMut(usize, i32, f64),
) {
    let scale = advance * font.data["resolution"].as_f64().unwrap()
        / font.data["glyphs"]["A"]["ha"].as_f64().unwrap();
    for shape in font.generate_shapes(s, scale, TextDirection::Ltr) {
        let pts = shape.extract_points(5);
        let mut crossings = Vec::new();
        for row in baseline - (advance * 2.0).ceil() as i32..baseline + 5 {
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
                    let b = pair[1] + weight;
                    for col in a.floor() as usize..(b.ceil() as usize).min(width) {
                        let fill = (b.min(col as f64 + 1.) - a.max(col as f64)).max(0.);
                        paint(col, row, fill / 4.);
                    }
                }
            }
        }
    }
}
