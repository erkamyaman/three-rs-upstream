// createTexture3D shared by the three volumetric light pages and caustics.
use three_rs::addons::improved_noise::ImprovedNoise;
use three_rs::textures::Wrapping;
use three_rs::{Data3DTexture, MinFilter, TextureFilter};

pub fn noise_texture() -> Data3DTexture {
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
