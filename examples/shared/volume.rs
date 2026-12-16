// Shared density and camera setup for the three volumetric lighting pages.
use three_rs::addons::controls::OrbitControls;
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::materials::volume::VolumetricLightingModel;
use three_rs::nodes::node::SettableValue;
use three_rs::nodes::tsl::*;
use three_rs::nodes::{NodeRef, Type};
use three_rs::textures::Wrapping;
use three_rs::{
    Data3DTexture, MinFilter, PassNode, PerspectiveCamera, Renderer, RendererParameters,
    TextureFilter, ToneMapping,
};

pub const INNER_WIDTH: f64 = 800.;
pub const INNER_HEIGHT: f64 = 500.;
pub const DPR: f64 = 1.;

pub fn view(rect: bool) -> (Renderer, PerspectiveCamera, OrbitControls) {
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(DPR);
    renderer.set_size(INNER_WIDTH, INNER_HEIGHT);
    renderer.start_animation_clock();
    renderer.tone_mapping = ToneMapping::Neutral;
    renderer.tone_mapping_exposure = 2.;
    renderer.shadow_map_enabled = true;

    let mut camera = PerspectiveCamera::new(
        60.,
        INNER_WIDTH / INNER_HEIGHT,
        0.1,
        if rect { 250. } else { 100. },
    );
    if rect {
        camera.node.borrow_mut().position.set(0., 5., -15.);
    } else {
        camera.node.borrow_mut().position.set(-8., 1., -6.);
    }
    let mut controls = OrbitControls::new(&mut camera);
    controls.set_element_size(INNER_WIDTH, INNER_HEIGHT);
    if rect {
        controls.min_distance = 5.;
        controls.max_distance = 200.;
        controls.target.set(0., 5.5, 0.);
        controls.update(&mut camera, None);
    } else {
        controls.min_distance = 2.;
        controls.max_distance = 40.;
    }
    (renderer, camera, controls)
}

fn noise_texture() -> Data3DTexture {
    const SIZE: u32 = 128;
    let perlin = ImprovedNoise::new();
    let coord = |n: u32| n as f64 * 50. / SIZE as f64;
    let mut data = Vec::with_capacity(SIZE.pow(3) as usize);
    for z in 0..SIZE {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let noise = perlin.noise(coord(x), coord(y), coord(z));
                // JS writes to Uint8Array (truncate, then wrap).
                data.push((128. + 128. * noise) as i32 as u8);
            }
        }
    }
    let map = Data3DTexture::new(data, SIZE, SIZE, SIZE, wgpu::TextureFormat::R8Unorm);
    map.set_min_filter(MinFilter::Linear);
    map.set_mag_filter(TextureFilter::Linear);
    map.set_wrapping(Wrapping::Repeat, Wrapping::Repeat, Wrapping::ClampToEdge);
    map.set_needs_update();
    map
}

pub struct Smoke {
    pub model: VolumetricLightingModel,
    pub amount: SettableValue,
    pub steps: SettableValue,
}

pub fn smoke(depth: &PassNode, offset: NodeRef, clock: NodeRef) -> Smoke {
    let (amount, amount_value) = uniform_settable(Type::F32, vec![2.]);
    let (steps, steps_value) = uniform_settable(Type::I32, vec![12.]);
    let mut model = VolumetricLightingModel::new(steps);
    model.offset_node = Some(offset);
    model.depth_node = Some(depth.depth_texture_node_at(screen_uv()));
    let noise = noise_texture();
    model.scattering_node = Some(inline_fn(1, Type::F32, move |args| {
        let drift = vec3_join(vec![clock.clone(), float(0.), clock.mul(0.3)]);
        let grain = |scale: f64, speed: f64| {
            let uv = args[0].add(drift.mul(speed)).mul(scale).fract();
            texture_3d_level(&noise, uv, 0.).add(0.5)
        };
        let density = grain(0.1, 1.).mul(grain(0.05, 1.)).mul(grain(0.02, 2.));
        mix(float(1.), density, amount.clone())
    }));
    Smoke {
        model,
        amount: amount_value,
        steps: steps_value,
    }
}
