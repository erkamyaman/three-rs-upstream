// Native side-by-side canvases and the pages' HTML captions. Each panel
// renders to its own color and depth attachments.
mod raster_text {
    include!("raster_text.rs");
}
use three_rs::loaders::FontLoader;
use three_rs::materials::render_output;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::{
    camera_far, camera_near, float, mix, position_view, screen_coordinate, screen_size,
    texture_load, uniform_settable, vec2_join, vec3s, vec4_join, view_z_to_logarithmic_depth,
};
use three_rs::nodes::{NodeRef, Type};
use three_rs::renderer::RenderTargetOptions;
use three_rs::{
    DepthTexture, MeshBasicNodeMaterial, QuadMesh, RenderTarget, Renderer, Texture, TextureType,
    ToneMapping,
};

pub fn logarithmic() -> NodeRef {
    view_z_to_logarithmic_depth(position_view().z(), camera_near(), camera_far())
}

const WIDTH: usize = 256;
const HEIGHT: usize = 32;
fn captions<const N: usize>(labels: [&str; N]) -> [Texture; N] {
    let font = FontLoader::new()
        .load(three_rs::testing::three_js_dir().join("examples/fonts/gentilis_bold.typeface.json"))
        .unwrap();
    labels.map(|text| {
        let mut pixels = vec![0u8; WIDTH * HEIGHT * 4];
        let units = &font.data["glyphs"];
        let scale = 16.8 / font.data["resolution"].as_f64().unwrap();
        let width = text
            .chars()
            .map(|ch| units[ch.to_string()]["ha"].as_f64().unwrap())
            .sum::<f64>()
            * scale;
        let advance = scale * units["A"]["ha"].as_f64().unwrap();
        raster_text::label(
            &font,
            text,
            ((WIDTH as f64 - width) / 2., 23),
            advance,
            0.,
            WIDTH,
            |x, y, fill| {
                if (0..HEIGHT as i32).contains(&y) {
                    let p = &mut pixels[(y as usize * WIDTH + x) * 4];
                    *p = p.saturating_add((fill * 255.).round() as u8);
                }
            },
        );
        Texture::data_rgba8(WIDTH as u32, HEIGHT as u32, pixels)
    })
}

pub struct Panels<const N: usize> {
    pub targets: [RenderTarget; N],
    offsets: [SettableValue; N],
    composite: QuadMesh,
}

impl<const N: usize> Panels<N> {
    pub fn new(labels: [&str; N], samples: u32, depth_float: bool, divider: bool) -> Self {
        let targets = std::array::from_fn(|_| {
            let mut options = RenderTargetOptions::default();
            options.texture_type = TextureType::HalfFloat;
            options.samples = samples;
            let rt = RenderTarget::new_with_options(1, 1, options).unwrap();
            if depth_float {
                let depth = DepthTexture::new();
                depth.set_type(TextureType::Float).unwrap();
                rt.set_depth_texture(depth);
            }
            rt
        });
        let titles = captions(labels);
        let offsets: [_; N] = std::array::from_fn(|_| uniform_settable(Type::Vec2, vec![0., 1.]));
        let pixel = screen_coordinate().floor();
        let mut color = vec3s(0.);
        for (i, (layout, _)) in offsets.iter().enumerate() {
            let w = layout.y();
            let x = pixel.x().sub(layout.x());
            let local = vec2_join(vec![x.clamp(0., w.sub(1.).max(0.)), pixel.y()]);
            let rgb = render_output(
                texture_load(&targets[i].texture(), local),
                ToneMapping::None,
            )
            .rgb();
            let texel = vec2_join(vec![
                x.sub(w.mul(0.5).floor())
                    .add((WIDTH / 2) as f64)
                    .clamp(0., (WIDTH - 1) as f64),
                pixel
                    .y()
                    .sub(screen_size().y())
                    .add(73.)
                    .clamp(0., (HEIGHT - 1) as f64),
            ]);
            let coverage = texture_load(&titles[i], texel).x();
            let panel = mix(rgb, vec3s(1.), coverage);
            color = x
                .greater_than_equal(0.)
                .and(x.less_than(w))
                .select(panel, color);
        }
        if divider {
            let x = pixel.x().sub(offsets[1].0.x());
            // CSS inset border, one pixel on each side of a 2 px bar.
            let dark = x.equal(0.).or(pixel.y().equal(0.));
            let light = x.equal(3.).or(pixel.y().equal(screen_size().y().sub(1.)));
            let shade = dark.select(vec3s(0.47), light.select(vec3s(1.), vec3s(0.8)));
            color = x
                .greater_than_equal(0.)
                .and(x.less_than(4.))
                .select(mix(color.clone(), shade, 0.8), color);
        }
        let mut material = MeshBasicNodeMaterial::new();
        material.fragment_node = Some(vec4_join(vec![color, float(1.)]));
        Self {
            targets,
            offsets: offsets.map(|(_, v)| v),
            composite: QuadMesh::new(material),
        }
    }
    pub fn resize(&self, widths: [u32; N], height: u32) {
        let mut left = 0;
        for ((target, layout), w) in self.targets.iter().zip(&self.offsets).zip(widths) {
            target.set_size(w.max(1), height.max(1));
            layout.set(vec![left as f64, w as f64]);
            left += w;
        }
    }
    pub fn present(&self, renderer: &mut Renderer) {
        renderer.set_render_target(None);
        renderer.render_quad(&self.composite);
    }
}
