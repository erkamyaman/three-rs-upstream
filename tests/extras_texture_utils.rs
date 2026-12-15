//! Compare texture fitting and byte counts with the pinned TextureUtils.js.
//! The compressed mip tests additionally exercise the renderer's CPU layout.

use std::path::Path;
use std::process::Command;

use three_rs::extras::texture_utils::{contain, cover, fill, get_byte_length};
use three_rs::loaders::{EngineFormat, EngineType};
use three_rs::math::{Matrix3, Vector2};
use three_rs::textures::{Mipmap, Texture};
use three_rs::Error;

#[test]
fn fit_is_centered_on_the_same_handle() {
    let texture = Texture::new(8, 4, None);
    texture.set_rotation(0.7);
    texture.set_center(0.2, 0.3);
    let original = texture.matrix();
    assert!(std::ptr::eq(contain(&texture, 1.0), &texture));
    assert_eq!(texture.borrow().repeat, Vector2::new(1., 2.));
    assert_eq!(texture.borrow().offset, Vector2::new(0., -0.5));
    assert!(std::ptr::eq(cover(&texture, 1.0), &texture));
    assert_eq!(texture.borrow().repeat, Vector2::new(0.5, 1.));
    assert_eq!(texture.borrow().offset, Vector2::new(0.25, 0.));
    assert!(std::ptr::eq(fill(&texture), &texture));
    assert_ne!(original, Matrix3::identity());
    assert_eq!(texture.matrix(), original);
    assert_eq!(texture.version(), 0);
}

#[test]
fn packed_types_and_compressed_minimums() {
    let bytes = |format, ty| get_byte_length(17, 9, format, ty).unwrap();
    assert_eq!(bytes(1021, 1015), 153.0); // Alpha ignores FloatType.
    assert_eq!(bytes(1023, 1017), 306.0); // RGBA, UnsignedShort4444
    assert_eq!(bytes(1022, 35902), 612.0); // RGB, UnsignedInt5999
    assert_eq!(bytes(35841, 1009), 38.25); // PVRTC 2bpp
    assert_eq!(bytes(35840, 1009), 76.5); // PVRTC 4bpp
    for format in 35840..=35843 {
        assert_eq!(get_byte_length(1, 1, format, 1009).unwrap(), 32.);
    }
    assert!(get_byte_length(8, 4, 1032, 1009).is_err()); // RGBInteger
    assert!(get_byte_length(8, 4, 33776, 1020).is_err()); // DXT1, unknown type
}

#[test]
fn texture_uploads_count_blocks_and_layers_and_replace_mip_zero() {
    use wgpu::{AstcBlock, AstcChannel, TextureFormat};
    let bc1 = EngineFormat::RgbS3tcDxt1 as u32;
    let u8_type = EngineType::UnsignedByte as u32;
    let mip = |width, height, count| Mipmap {
        width,
        height,
        data: vec![0; count],
    };
    let texture = Texture::compressed(
        vec![mip(7, 5, 32), mip(3, 2, 8)],
        7,
        5,
        TextureFormat::Bc1RgbaUnorm,
    );
    assert_eq!(texture.data_len(), 32);
    assert_eq!(
        texture.data_len() as f64,
        get_byte_length(7, 5, bc1, u8_type).unwrap()
    );
    texture.set_data(vec![1; 32]);
    assert_eq!(texture.borrow().mipmaps[0].data, [1; 32]);
    assert_eq!(texture.borrow().mipmaps[1].data, [0; 8]);
    assert!(texture.borrow().data.is_none());
    assert_eq!(texture.version(), 1);

    let array = Texture::compressed_array(
        vec![mip(11, 9, 432)],
        11,
        9,
        3,
        TextureFormat::Astc {
            block: AstcBlock::B5x4,
            channel: AstcChannel::Unorm,
        },
    );
    // Three columns, three rows, sixteen bytes/block, three array layers.
    assert_eq!(array.data_len(), 432);
    assert_eq!(
        array.data_len() as f64,
        3. * get_byte_length(11, 9, 37809, u8_type).unwrap()
    );
    array.set_data(vec![3; 432]);
    assert_eq!(array.borrow().mipmaps[0].data, [3; 432]);

    let rgba = Texture::new(7, 5, None);
    rgba.set_data(vec![2; 140]);
    assert_eq!(rgba.borrow().data.as_deref(), Some(&[2; 140][..]));
}

#[test]
fn all_three_js_formats_types_and_fit_modes() {
    let three = three_rs::testing::three_js_dir();
    if !three.join("src/extras/TextureUtils.js").is_file() {
        assert!(
            std::env::var_os("CI").is_none(),
            "missing three.js at {}",
            three.display()
        );
        eprintln!("skipped texture oracle: set THREE_JS_DIR");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/texture_utils_reference.mjs");
    let output = match Command::new("node").arg(script).arg(three).output() {
        Ok(output) => output,
        Err(err)
            if err.kind() == std::io::ErrorKind::NotFound && std::env::var_os("CI").is_none() =>
        {
            eprintln!("skipped texture oracle: install Node");
            return;
        }
        Err(err) => panic!("cannot run Three.js oracle: {err}"),
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    type Length = (u32, u32, u32, u32, String);
    type Transform = (u32, u32, f64, String, [String; 13]);
    let (lengths, transforms): (Vec<Length>, Vec<Transform>) =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(lengths.len(), 47 * 13 * 9);
    assert_eq!(transforms.len(), 3 * 7);
    for (width, height, format, ty, result) in lengths {
        let label = format!("{width}x{height}, format={format} type={ty}");
        match get_byte_length(width, height, format, ty) {
            Ok(n) => assert_eq!(n, result.parse::<f64>().expect(&label), "{label}"),
            Err(Error::UnsupportedFormat { what, value }) => {
                let id = if result == "type" { ty } else { format };
                assert_eq!(
                    what,
                    format!("TextureUtils.getByteLength {result}"),
                    "{label}"
                );
                assert_eq!(value, id.to_string(), "{label}");
            }
            Err(err) => panic!("{label}: {err}"),
        }
    }
    for (width, height, aspect, op, expected) in transforms {
        let texture = Texture::new(width, height, None);
        texture.set_offset(5., 7.);
        texture.set_repeat(3., 2.);
        texture.set_center(0.25, 0.875);
        let updated = match op.as_str() {
            "contain" => contain(&texture, aspect),
            "cover" => cover(&texture, aspect),
            "fill" => fill(&texture),
            _ => panic!("unknown transform {op}"),
        }
        .borrow();
        let values = [
            updated.repeat.x,
            updated.repeat.y,
            updated.offset.x,
            updated.offset.y,
        ];
        for (i, (actual, expected)) in values
            .into_iter()
            .chain(updated.matrix.elements)
            .zip(expected)
            .enumerate()
        {
            let expected = expected.parse::<f64>().unwrap();
            if !expected.is_nan() || !actual.is_nan() {
                assert_eq!(
                    actual, expected,
                    "{op} {width}x{height} at {aspect}, element {i}"
                );
            }
        }
    }
}
