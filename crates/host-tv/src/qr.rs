use bevy::asset::Handle;
use bevy::image::{Image, ImageSampler};
use bevy::prelude::Resource;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use qrcode::{Color as QrColor, QrCode};

/// Default pixel width/height per QR module when rasterizing for the TV lobby.
pub const DEFAULT_QR_MODULE_SCALE: u32 = 8;
/// Standard 4-module quiet zone around the QR code matrix for reliable phone scanning.
pub const DEFAULT_QR_QUIET_MODULES: u32 = 4;

/// Pure RGBA8 pixel buffer representing a scannable QR code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrRgbaBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Rasterizes a UTF-8 payload (such as the room join URL) into a crisp black-on-white RGBA8 buffer.
pub fn render_qr_rgba(
    payload: &str,
    module_scale: u32,
    quiet_modules: u32,
) -> Result<QrRgbaBuffer, String> {
    if module_scale == 0 {
        return Err("QR module_scale must be greater than 0".to_owned());
    }

    let code = QrCode::new(payload.as_bytes())
        .map_err(|err| format!("failed to encode QR payload: {err}"))?;
    let matrix_size = code.width() as u32;
    let total_modules = matrix_size + quiet_modules.saturating_mul(2);
    let pixel_size = total_modules
        .checked_mul(module_scale)
        .ok_or_else(|| "QR pixel dimensions overflowed u32".to_owned())?;

    let mut pixels = vec![255u8; (pixel_size as usize) * (pixel_size as usize) * 4];
    let colors = code.to_colors();

    for module_y in 0..matrix_size {
        for module_x in 0..matrix_size {
            let idx = (module_y * matrix_size + module_x) as usize;
            if colors[idx] != QrColor::Dark {
                continue;
            }
            let start_x = (module_x + quiet_modules) * module_scale;
            let start_y = (module_y + quiet_modules) * module_scale;
            for dy in 0..module_scale {
                let y = start_y + dy;
                for dx in 0..module_scale {
                    let x = start_x + dx;
                    let offset = ((y * pixel_size + x) as usize) * 4;
                    pixels[offset] = 0;
                    pixels[offset + 1] = 0;
                    pixels[offset + 2] = 0;
                    pixels[offset + 3] = 255;
                }
            }
        }
    }

    Ok(QrRgbaBuffer {
        width: pixel_size,
        height: pixel_size,
        pixels,
    })
}

/// Converts a [`QrRgbaBuffer`] into a nearest-neighbor sampled Bevy [`Image`].
pub fn qr_to_bevy_image(buffer: &QrRgbaBuffer) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: buffer.width,
            height: buffer.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        buffer.pixels.clone(),
        TextureFormat::Rgba8UnormSrgb,
        Default::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// Cached Bevy texture handle for the active lobby join URL QR code.
#[derive(Resource, Default)]
pub struct QrTextureCache {
    pub encoded_url: Option<String>,
    pub handle: Option<Handle<Image>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_square_high_contrast_qr_buffer() {
        let buf = render_qr_rgba("http://192.168.1.42:8080", 4, 4).expect("qr should render");
        assert_eq!(buf.width, buf.height);
        assert!(buf.width >= 29 * 4);
        assert_eq!(buf.pixels.len(), (buf.width * buf.height * 4) as usize);

        let mut dark_pixels = 0usize;
        let mut light_pixels = 0usize;
        for px in buf.pixels.as_chunks::<4>().0 {
            assert_eq!(px[3], 255, "QR alpha channel must stay opaque");
            if px[0] == 0 && px[1] == 0 && px[2] == 0 {
                dark_pixels += 1;
            } else if px[0] == 255 && px[1] == 255 && px[2] == 255 {
                light_pixels += 1;
            } else {
                panic!("unexpected intermediate QR pixel: {px:?}");
            }
        }
        assert!(dark_pixels > 0, "QR buffer must contain dark modules");
        assert!(
            light_pixels > dark_pixels,
            "quiet zone + light modules must exist"
        );

        // Top-left corner sits inside the quiet zone and must be pure white.
        assert_eq!(&buf.pixels[0..4], &[255, 255, 255, 255]);
    }
}
