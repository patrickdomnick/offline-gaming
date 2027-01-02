//! High-resolution procedural PBR textures, `256×384` playing card artwork,
//! and stylized PlayLink avatar face/portrait generators for the 3D TV studio.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, Image, ImageFormat, ImageSampler, ImageType};
use bevy::prelude::default;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use platform_core::PlayerAvatar;

pub const CARD_TEX_W: u32 = 256;
pub const CARD_TEX_H: u32 = 384;

fn parse_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let clean = hex.trim().trim_start_matches('#');
    match clean.len() {
        3 => {
            let mut cs = clean.chars();
            let ex = |c: char| c.to_digit(16).map(|d| (d as u8) * 17);
            match (
                cs.next().and_then(ex),
                cs.next().and_then(ex),
                cs.next().and_then(ex),
            ) {
                (Some(r), Some(g), Some(b)) => [r, g, b],
                _ => fallback,
            }
        }
        6 | 8 => {
            let r = u8::from_str_radix(&clean[0..2], 16).ok();
            let g = u8::from_str_radix(&clean[2..4], 16).ok();
            let b = u8::from_str_radix(&clean[4..6], 16).ok();
            match (r, g, b) {
                (Some(r), Some(g), Some(b)) => [r, g, b],
                _ => fallback,
            }
        }
        _ => fallback,
    }
}

fn hash2(x: u32, y: u32) -> f32 {
    let mut n = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n & 0xFFFF) as f32 / 65535.0
}

fn blend_rgba(dst: &mut [u8], src: [u8; 4]) {
    let a = src[3] as f32 / 255.0;
    if a <= 0.001 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = (src[0] as f32 * a + dst[0] as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[1] = (src[1] as f32 * a + dst[1] as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[2] = (src[2] as f32 * a + dst[2] as f32 * inv)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[3] = 255;
}

fn rounded_rect_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hw = (x1 - x0) * 0.5 - r;
    let hh = (y1 - y0) * 0.5 - r;
    let dx = (px - cx).abs() - hw;
    let dy = (py - cy).abs() - hh;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
}

fn make_rgba_image(w: u32, h: u32, pixels: Vec<u8>, linear: bool) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    img.sampler = if linear {
        ImageSampler::linear()
    } else {
        ImageSampler::nearest()
    };
    img
}

/// Neutral woven baize felt texture (`512×512`) modulated by `StandardMaterial::base_color`
/// so every game's theme palette gets rich cloth weave, chiaroscuro falloff, and stitched rings.
pub fn build_felt_table_texture() -> Image {
    let size = 512u32;
    let mut pixels = vec![255u8; (size * size * 4) as usize];
    let half = size as f32 * 0.5;

    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 - half) / half;
            let ny = (y as f32 - half) / half;
            let r = (nx * nx + ny * ny).sqrt();

            // Fine diagonal twill cloth weave + organic felt grain.
            let warp = ((x as f32 + y as f32 * 0.5) * 1.45).sin() * 0.028;
            let weft = ((y as f32 - x as f32 * 0.5) * 1.45).cos() * 0.028;
            let grain = (hash2(x, y) - 0.5) * 0.085;
            let macro_var = ((nx * 3.1).sin() * (ny * 2.7).cos()) * 0.03;

            // Buckshot-style chiaroscuro radial falloff (bright center pool, moody dark rim).
            let vignette = (1.0 - (r * 0.88).powf(2.0) * 0.44).clamp(0.46, 1.0);
            let center_pool = (1.0 - (r * 2.2).min(1.0)) * 0.10;
            let lum = (0.86 + warp + weft + grain + macro_var + center_pool) * vignette;

            // Subtle stitched inner seam near center well.
            let stitch_ring = (r - 0.37).abs() < 0.0045;
            let angle = ny.atan2(nx);
            let stitch_dash = ((angle * 96.0).sin()) > 0.15;
            let v = if stitch_ring && stitch_dash {
                (lum * 1.18).clamp(0.0, 1.0)
            } else {
                lum.clamp(0.28, 1.0)
            };

            let c = (v * 255.0).round() as u8;
            let idx = ((y * size + x) as usize) * 4;
            pixels[idx] = c;
            pixels[idx + 1] = c;
            pixels[idx + 2] = (c as f32 * 1.01).min(255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    make_rgba_image(size, size, pixels, true)
}

/// Rich dark-walnut wood grain texture (`512×512`) for the elliptical tabletop rail and trays.
pub fn build_wood_rail_texture() -> Image {
    let size = 512u32;
    let mut pixels = vec![255u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let u = x as f32 / size as f32;
            let v = y as f32 / size as f32;
            let warp = (v * std::f32::consts::TAU * 2.0).sin() * 0.06
                + (u * std::f32::consts::TAU * 3.0 + v * 4.0).sin() * 0.03;
            let rings = ((u * 26.0 + warp * 9.0).sin() * 0.5 + 0.5).powf(0.65);
            let fine = ((u * 140.0 + v * 12.0 + warp * 24.0).sin() * 0.5 + 0.5) * 0.18;
            let noise = (hash2(x / 2, y) - 0.5) * 0.07;
            let t = (rings * 0.72 + fine + noise).clamp(0.0, 1.0);

            // Dark espresso walnut -> warm oiled mahogany highlight.
            let r = (46.0 + t * 76.0).round().clamp(0.0, 255.0) as u8;
            let g = (26.0 + t * 44.0).round().clamp(0.0, 255.0) as u8;
            let b = (16.0 + t * 24.0).round().clamp(0.0, 255.0) as u8;
            let idx = ((y * size + x) as usize) * 4;
            pixels[idx] = r;
            pixels[idx + 1] = g;
            pixels[idx + 2] = b;
            pixels[idx + 3] = 255;
        }
    }

    make_rgba_image(size, size, pixels, true)
}

/// Moody radial studio floor texture (`256×256`) so outer corners melt cleanly into shadow.
pub fn build_studio_floor_texture() -> Image {
    let size = 256u32;
    let mut pixels = vec![255u8; (size * size * 4) as usize];
    let half = size as f32 * 0.5;

    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 - half) / half;
            let ny = (y as f32 - half) / half;
            let r = (nx * nx + ny * ny).sqrt();
            let grid = ((x % 32 == 0) || (y % 32 == 0)) as u8 as f32 * 0.03;
            let grain = (hash2(x, y) - 0.5) * 0.03;
            let falloff = (1.0 - (r * 0.95).powf(1.6) * 0.78).clamp(0.18, 1.0);
            let lum = (0.85 + grid + grain) * falloff;

            let idx = ((y * size + x) as usize) * 4;
            pixels[idx] = (14.0 + lum * 28.0).clamp(0.0, 255.0) as u8;
            pixels[idx + 1] = (15.0 + lum * 30.0).clamp(0.0, 255.0) as u8;
            pixels[idx + 2] = (28.0 + lum * 52.0).clamp(0.0, 255.0) as u8;
            pixels[idx + 3] = 255;
        }
    }

    make_rgba_image(size, size, pixels, true)
}

/// High-resolution `256×384` playing card back with rounded ivory rim, diamond lattice, and studio emblem.
pub fn build_highres_card_back_image(accent_hex: &str) -> Image {
    let w = CARD_TEX_W;
    let h = CARD_TEX_H;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let base = parse_rgb(accent_hex, [34, 42, 86]);
    let dark = [
        (base[0] as f32 * 0.58) as u8,
        (base[1] as f32 * 0.58) as u8,
        (base[2] as f32 * 0.68) as u8,
    ];

    for y in 0..h {
        for x in 0..w {
            let fx = x as f32;
            let fy = y as f32;
            let outer_sdf =
                rounded_rect_sdf(fx, fy, 4.0, 4.0, w as f32 - 5.0, h as f32 - 5.0, 22.0);
            let inner_sdf =
                rounded_rect_sdf(fx, fy, 18.0, 18.0, w as f32 - 19.0, h as f32 - 19.0, 14.0);
            let line_sdf =
                rounded_rect_sdf(fx, fy, 26.0, 26.0, w as f32 - 27.0, h as f32 - 27.0, 10.0);

            let idx = ((y * w + x) as usize) * 4;
            if outer_sdf > 0.0 {
                pixels[idx..idx + 4].copy_from_slice(&[24, 24, 34, 255]);
                continue;
            }
            if outer_sdf > -3.0 {
                pixels[idx..idx + 4].copy_from_slice(&[205, 208, 222, 255]);
                continue;
            }
            if inner_sdf > 0.0 {
                // Crisp warm-ivory outer card rim.
                let shade = 248.0 - (fy / h as f32) * 14.0;
                pixels[idx..idx + 4].copy_from_slice(&[
                    shade as u8,
                    shade as u8,
                    (shade + 4.0).min(255.0) as u8,
                    255,
                ]);
                continue;
            }

            let t = (fy / h as f32).clamp(0.0, 1.0);
            let mut r = base[0] as f32 * (1.0 - t * 0.32) + dark[0] as f32 * (t * 0.32);
            let mut g = base[1] as f32 * (1.0 - t * 0.32) + dark[1] as f32 * (t * 0.32);
            let mut b = base[2] as f32 * (1.0 - t * 0.25) + dark[2] as f32 * (t * 0.25);

            // Fine geometric diamond lattice.
            let d1 = ((x as i32 + y as i32).rem_euclid(24)) == 0;
            let d2 = ((x as i32 - y as i32).rem_euclid(24)) == 0;
            if d1 || d2 {
                r = (r + 36.0).min(255.0);
                g = (g + 44.0).min(255.0);
                b = (b + 74.0).min(255.0);
            }

            let mut col = [r as u8, g as u8, b as u8, 255];

            // Double inner gold/cyan trim.
            if line_sdf.abs() < 2.2 {
                col = [255, 209, 102, 255];
            } else if (line_sdf + 6.0).abs() < 1.2 {
                col = [72, 224, 255, 255];
            }

            // Central diamond medallion + crisp star emblem.
            let cx = (fx - w as f32 * 0.5).abs();
            let cy = (fy - h as f32 * 0.5).abs();
            let manhattan = cx / 58.0 + cy / 86.0;
            if manhattan < 1.0 && manhattan > 0.87 {
                col = [255, 209, 102, 255];
            } else if manhattan <= 0.87 && manhattan > 0.78 {
                col = [28, 32, 62, 255];
            } else if manhattan < 0.42 {
                col = if manhattan > 0.30 {
                    [56, 214, 255, 255]
                } else {
                    [255, 214, 110, 255]
                };
            }

            pixels[idx..idx + 4].copy_from_slice(&col);
        }
    }

    make_rgba_image(w, h, pixels, true)
}

/// High-resolution `256×384` playing card face with rounded frame, corner indices,
/// bold 5×7 drop-shadow typography, sublabel pill, and procedural vector emblems.
pub fn build_highres_card_face_image(
    card_key: &str,
    label: &str,
    sublabel: Option<&str>,
    accent_hex: &str,
) -> Image {
    build_highres_card_face_image_ex(card_key, label, sublabel, accent_hex, None)
}

/// Extended card face renderer supporting dual-color split frames (e.g. NOPE! dual cards)
/// and bold full-bleed color-coded tiles for 10-ft living-room TV legibility (Skyjo, UNO, Flip 7).
pub fn build_highres_card_face_image_ex(
    card_key: &str,
    label: &str,
    sublabel: Option<&str>,
    accent_hex: &str,
    secondary_accent_hex: Option<&str>,
) -> Image {
    let w = CARD_TEX_W;
    let h = CARD_TEX_H;
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let accent = parse_rgb(accent_hex, [66, 132, 245]);
    let secondary = secondary_accent_hex.map(|hex| parse_rgb(hex, accent));
    let key_l = card_key.to_ascii_lowercase();
    let is_full_bleed =
        key_l.starts_with("skyjo_") || key_l.starts_with("color_") || (secondary.is_some());
    let luma =
        (accent[0] as f32 * 0.299 + accent[1] as f32 * 0.587 + accent[2] as f32 * 0.114) / 255.0;
    let dark_ink = [18u8, 22, 38, 255];
    let crisp_white = [255u8, 255, 255, 255];
    let fg_ink = if is_full_bleed && luma < 0.68 {
        crisp_white
    } else {
        dark_ink
    };

    for y in 0..h {
        for x in 0..w {
            let fx = x as f32;
            let fy = y as f32;
            let outer_sdf =
                rounded_rect_sdf(fx, fy, 3.0, 3.0, w as f32 - 4.0, h as f32 - 4.0, 24.0);
            let frame_sdf =
                rounded_rect_sdf(fx, fy, 14.0, 14.0, w as f32 - 15.0, h as f32 - 15.0, 16.0);
            let inner_sdf =
                rounded_rect_sdf(fx, fy, 28.0, 28.0, w as f32 - 29.0, h as f32 - 29.0, 12.0);

            let idx = ((y * w + x) as usize) * 4;
            if outer_sdf > 0.0 {
                pixels[idx..idx + 4].copy_from_slice(&[20, 22, 34, 255]);
                continue;
            }
            if frame_sdf > 0.0 {
                // Crisp thick outer ivory border for silhouette contrast against dark felt.
                let sheen = 250.0 - (fy / h as f32) * 10.0;
                pixels[idx..idx + 4].copy_from_slice(&[
                    sheen as u8,
                    sheen as u8,
                    (sheen + 3.0).min(255.0) as u8,
                    255,
                ]);
                continue;
            }

            // Pick diagonal split color for dual-color NOPE! cards.
            let active_col = if let Some(sec) = secondary {
                if (fx / w as f32 + fy / h as f32) > 1.0 {
                    sec
                } else {
                    accent
                }
            } else {
                accent
            };

            if inner_sdf > 0.0 || is_full_bleed {
                // Vibrant saturated color band / full-bleed tile with subtle sheen gradient.
                let grad = 1.10 - (fy / h as f32) * 0.24;
                let base_c = [
                    (active_col[0] as f32 * grad).clamp(0.0, 255.0) as u8,
                    (active_col[1] as f32 * grad).clamp(0.0, 255.0) as u8,
                    (active_col[2] as f32 * grad).clamp(0.0, 255.0) as u8,
                    255,
                ];
                // Subtle bright inner gloss ring on full-bleed tiles.
                if is_full_bleed && inner_sdf.abs() < 3.0 {
                    pixels[idx..idx + 4].copy_from_slice(&[
                        (base_c[0] as u16 + 48).min(255) as u8,
                        (base_c[1] as u16 + 48).min(255) as u8,
                        (base_c[2] as u16 + 48).min(255) as u8,
                        255,
                    ]);
                } else {
                    pixels[idx..idx + 4].copy_from_slice(&base_c);
                }
                continue;
            }

            // Clean bright ivory inner field with bold colored radial medallion.
            let dx = (fx - w as f32 * 0.5) / 94.0;
            let dy = (fy - h as f32 * 0.48) / 120.0;
            let ell = dx * dx + dy * dy;
            let field = if ell < 0.88 {
                let tint = 0.20;
                [
                    (252.0 * (1.0 - tint) + active_col[0] as f32 * tint) as u8,
                    (252.0 * (1.0 - tint) + active_col[1] as f32 * tint) as u8,
                    (255.0 * (1.0 - tint) + active_col[2] as f32 * tint) as u8,
                    255,
                ]
            } else if ell < 0.99 {
                [active_col[0], active_col[1], active_col[2], 255]
            } else {
                let s = 252.0 - (fy / h as f32) * 10.0;
                [s as u8, s as u8, (s + 3.0).min(255.0) as u8, 255]
            };
            pixels[idx..idx + 4].copy_from_slice(&field);
        }
    }

    // Draw thematic procedural vector emblem behind/above center text.
    if !is_full_bleed {
        draw_card_emblem(&mut pixels, w, h, card_key, sublabel, accent);
    }

    let trimmed = label.trim();
    let display = if trimmed.is_empty() { "?" } else { trimmed };
    let corner_text: String = display.chars().take(3).collect();
    let center_text: String = display.chars().take(5).collect();

    let corner_col = if is_full_bleed {
        if luma < 0.68 { crisp_white } else { dark_ink }
    } else {
        [accent[0], accent[1], accent[2], 255]
    };

    // High-contrast corner indices (top-left + bottom-right).
    draw_text_5x7(&mut pixels, w, h, &corner_text, 4, 38, 38, corner_col);
    draw_text_5x7_centered(
        &mut pixels,
        w,
        h,
        &corner_text,
        4,
        (w as i32) - 58,
        (h as i32) - 54,
        corner_col,
    );

    let has_sub = sublabel.is_some_and(|s| !s.trim().is_empty());
    let main_scale = match center_text.len() {
        1 => 16,
        2 => 13,
        3 => 9,
        4 => 7,
        _ => 5,
    };
    let main_y = if has_sub {
        (h as i32 / 2) - 22
    } else {
        h as i32 / 2
    };

    // Crisp thick drop shadow behind central label for 10-ft readability.
    let shadow_col = if is_full_bleed && luma < 0.68 {
        [10, 12, 24, 210]
    } else {
        [accent[0], accent[1], accent[2], 150]
    };
    draw_text_5x7_centered(
        &mut pixels,
        w,
        h,
        &center_text,
        main_scale,
        (w as i32 / 2) + 5,
        main_y + 6,
        shadow_col,
    );
    draw_text_5x7_centered(
        &mut pixels,
        w,
        h,
        &center_text,
        main_scale,
        w as i32 / 2,
        main_y,
        fg_ink,
    );

    // Spacious bold sublabel pill at bottom of card.
    if let Some(sub) = sublabel.map(str::trim).filter(|s| !s.is_empty()) {
        let short_sub: String = sub.chars().take(10).collect();
        let pill_w = (short_sub.len() as f32 * 22.0 + 36.0).clamp(132.0, 224.0);
        let x0 = (w as f32 - pill_w) * 0.5;
        let x1 = x0 + pill_w;
        let y0 = 266.0;
        let y1 = 314.0;
        let pill_bg = if is_full_bleed {
            [18, 22, 38, 220]
        } else {
            [accent[0], accent[1], accent[2], 255]
        };
        for py in (y0 as u32)..=(y1 as u32).min(h - 1) {
            for px in (x0 as u32)..=(x1 as u32).min(w - 1) {
                if rounded_rect_sdf(px as f32, py as f32, x0, y0, x1, y1, 18.0) <= 0.0 {
                    let idx = ((py * w + px) as usize) * 4;
                    pixels[idx..idx + 4].copy_from_slice(&pill_bg);
                }
            }
        }
        draw_text_5x7_centered(
            &mut pixels,
            w,
            h,
            &short_sub,
            3,
            w as i32 / 2,
            290,
            crisp_white,
        );
    }

    make_rgba_image(w, h, pixels, true)
}

fn draw_card_emblem(
    pixels: &mut [u8],
    w: u32,
    _h: u32,
    card_key: &str,
    sublabel: Option<&str>,
    accent: [u8; 3],
) {
    let key_l = card_key.to_ascii_lowercase();
    let sub_l = sublabel.unwrap_or("").to_ascii_lowercase();
    let cx = w as f32 * 0.5;
    let cy = 96.0_f32;
    let em_col = [accent[0], accent[1], accent[2], 180];

    if key_l.contains("wild") {
        // 4-color UNO Wild wheel at top center.
        let quad_colors = [
            [255u8, 69, 58, 255],
            [52, 199, 89, 255],
            [0, 145, 255, 255],
            [255, 214, 10, 255],
        ];
        for y in 66..126 {
            for x in 98..158 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy <= 26.0 * 26.0 {
                    let q = ((dx >= 0.0) as usize) + ((dy >= 0.0) as usize) * 2;
                    let idx = ((y * w + x) as usize) * 4;
                    pixels[idx..idx + 4].copy_from_slice(&quad_colors[q]);
                }
            }
        }
    } else if sub_l.contains("peek") || sub_l.contains("spy") {
        // Stylized Eye icon.
        for y in 74..118 {
            for x in 92..164 {
                let dx = (x as f32 - cx) / 30.0;
                let dy = (y as f32 - cy) / 14.0;
                let shape = dx * dx + dy * dy;
                let pupil = (x as f32 - cx).hypot(y as f32 - cy);
                let idx = ((y * w + x) as usize) * 4;
                if (0.65..=1.0).contains(&shape) {
                    blend_rgba(&mut pixels[idx..idx + 4], em_col);
                } else if pupil <= 8.0 {
                    blend_rgba(&mut pixels[idx..idx + 4], [24, 28, 52, 220]);
                }
            }
        }
    } else if sub_l.contains("swap") || key_l.contains("reverse") {
        // Opposing horizontal bars/arrows.
        for y in 80..112 {
            for x in 94..162 {
                let in_top = (86..92).contains(&y) && (104..152).contains(&x);
                let in_bot = (100..106).contains(&y) && (104..152).contains(&x);
                let right_head = (80..98).contains(&y)
                    && x >= 148
                    && (x - 148) <= 9 - (y as i32 - 89).unsigned_abs();
                let left_head = (94..112).contains(&y)
                    && x <= 108
                    && (108 - x) <= 9 - (y as i32 - 103).unsigned_abs();
                if in_top || in_bot || right_head || left_head {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], em_col);
                }
            }
        }
    } else if sub_l.contains("crown") || key_l.contains("wizard") || key_l == "rank_0" {
        // Simple 3-peak crown.
        for y in 74..114 {
            for x in 98..158 {
                let rel_x = x as f32 - cx;
                let base_bar = y >= 102 && rel_x.abs() <= 24.0;
                let peak = ((rel_x.abs() - 16.0).abs() < 6.0
                    && y >= 82 + (rel_x.abs() - 16.0).abs() as u32)
                    || (rel_x.abs() < 7.0 && y >= 78 + rel_x.abs() as u32);
                if base_bar || peak {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], [245, 180, 20, 220]);
                }
            }
        }
    } else if key_l.contains("exploding") || key_l.contains("bomb") {
        // Starburst hazard circle.
        for y in 66..126 {
            for x in 98..158 {
                let d = (x as f32 - cx).hypot(y as f32 - cy);
                let ang = (y as f32 - cy).atan2(x as f32 - cx);
                let spike = 18.0 + (ang * 8.0).sin().abs() * 11.0;
                if d <= spike {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], [255, 92, 46, 210]);
                }
            }
        }
    } else if key_l.contains("freeze") {
        // 6-ray snowflake.
        for y in 72..120 {
            for x in 104..152 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = dx.hypot(dy);
                let ang = dy.atan2(dx);
                let ray = (ang * 3.0).sin().abs() < 0.22 && d < 22.0;
                if ray {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], [72, 210, 255, 210]);
                }
            }
        }
    }
}

/// Decodes raw PNG, JPEG, or WebP bytes (used for phone-uploaded selfie photos) into a Bevy [`Image`].
pub fn decode_avatar_image(bytes: &[u8]) -> Option<Image> {
    let format = if bytes.len() >= 8
        && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
    {
        ImageFormat::Png
    } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        ImageFormat::Jpeg
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ImageFormat::WebP
    } else {
        return None;
    };

    Image::from_buffer(
        bytes,
        ImageType::Format(format),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::default(),
    )
    .ok()
}

/// Generates a stylized `128×128` 3D character faceplate texture matching `profile.head_color` and `profile.eyes`.
pub fn build_avatar_face_image(profile: &PlayerAvatar) -> Image {
    let size = 128u32;
    let skin = parse_rgb(&profile.head_color, [255, 214, 176]);
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    for chunk in pixels.as_chunks_mut::<4>().0 {
        chunk.copy_from_slice(&[skin[0], skin[1], skin[2], 255]);
    }

    draw_face_features(&mut pixels, size, size, 64.0, 62.0, 1.0, profile);
    make_rgba_image(size, size, pixels, true)
}

/// Generates a crisp `96×96` circular PlayLink/Catan bust portrait for the top TV HUD strip.
pub fn build_avatar_hud_portrait_image(profile: &PlayerAvatar) -> Image {
    let size = 96u32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let bg = parse_rgb(&profile.base_color, [0, 212, 255]);
    let body = parse_rgb(&profile.body_color, [30, 58, 95]);
    let skin = parse_rgb(&profile.head_color, [255, 214, 176]);
    let cx = 48.0_f32;
    let cy = 48.0_f32;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;
            let dist = (fx - cx).hypot(fy - cy);
            let idx = ((y * size + x) as usize) * 4;
            if dist > 46.5 {
                pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            if dist > 42.5 {
                pixels[idx..idx + 4].copy_from_slice(&[bg[0], bg[1], bg[2], 255]);
                continue;
            }

            // Soft darkened radial backdrop in base_color.
            let t = (dist / 43.0).clamp(0.0, 1.0);
            let mut col = [
                (bg[0] as f32 * (0.28 + 0.14 * (1.0 - t)) + 16.0) as u8,
                (bg[1] as f32 * (0.28 + 0.14 * (1.0 - t)) + 16.0) as u8,
                (bg[2] as f32 * (0.30 + 0.16 * (1.0 - t)) + 26.0) as u8,
                255,
            ];

            // Shoulders / torso.
            let sh_dx = (fx - cx) / 29.0;
            let sh_dy = (fy - 84.0) / 22.0;
            if sh_dx * sh_dx + sh_dy * sh_dy <= 1.0 {
                col = [body[0], body[1], body[2], 255];
            }

            // Head shape.
            let hx = fx - cx;
            let hy = fy - 46.0;
            let in_head = match profile.head_shape % 6 {
                1 => (hx / 18.0).powi(2) + (hy / 22.0).powi(2) <= 1.0, // oval
                2 => rounded_rect_sdf(fx, fy, 28.0, 27.0, 68.0, 66.0, 8.0) <= 0.0, // square
                3 => hx.abs() / 20.0 + hy.abs() / 26.0 <= 1.15 && hx.abs() <= 19.0, // hex
                4 => {
                    let round = hx * hx + hy * hy <= 20.0 * 20.0;
                    let ear_l =
                        (20.0..=38.0).contains(&fy) && (fx - 33.0).abs() <= (fy - 20.0) * 0.55;
                    let ear_r =
                        (20.0..=38.0).contains(&fy) && (fx - 63.0).abs() <= (fy - 20.0) * 0.55;
                    round || ear_l || ear_r
                }
                5 => (hx / 19.0).powi(2) + ((hy + hx * 0.1) / 21.0).powi(2) <= 1.0, // bean
                _ => hx * hx + hy * hy <= 20.5 * 20.5,                              // round
            };
            if in_head {
                col = [skin[0], skin[1], skin[2], 255];
            }

            // Hair crown silhouette.
            if profile.hair != 0 && (18.0..=36.0).contains(&fy) && hx.abs() <= 21.0 && in_head {
                col = [42, 30, 28, 255];
            }

            // Hat silhouette.
            match profile.hat % 7 {
                1 => {
                    if (18.0..=31.0).contains(&fy) && hx.abs() <= 22.0 {
                        col = [bg[0], bg[1], bg[2], 255];
                    }
                    if (28.0..=33.0).contains(&fy) && (32.0..=76.0).contains(&fx) {
                        col = [bg[0], bg[1], bg[2], 255];
                    }
                }
                2 => {
                    if (16.0..=32.0).contains(&fy)
                        && (hx / 22.0).powi(2) + ((fy - 30.0) / 15.0).powi(2) <= 1.0
                    {
                        col = [bg[0], bg[1], bg[2], 255];
                    }
                }
                3 => {
                    if (14.0..=29.0).contains(&fy) && hx.abs() <= 18.0 {
                        col = [255, 209, 102, 255];
                    }
                }
                4 => {
                    if ((8.0..=27.0).contains(&fy) && hx.abs() <= 14.0)
                        || ((25.0..=30.0).contains(&fy) && hx.abs() <= 24.0)
                    {
                        col = [28, 30, 44, 255];
                    }
                }
                5 => {
                    if (5.0..=28.0).contains(&fy) && hx.abs() <= (fy - 4.0) * 0.85 {
                        col = [88, 56, 178, 255];
                    }
                }
                6 => {
                    let ring = ((hx / 18.0).powi(2) + ((fy - 16.0) / 5.0).powi(2) - 1.0).abs();
                    if ring < 0.35 {
                        col = [255, 224, 102, 255];
                    }
                }
                _ => {}
            }

            pixels[idx..idx + 4].copy_from_slice(&col);
        }
    }

    draw_face_features(&mut pixels, size, size, cx, 47.0, 0.56, profile);
    make_rgba_image(size, size, pixels, true)
}

fn draw_face_features(
    pixels: &mut [u8],
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    scale: f32,
    profile: &PlayerAvatar,
) {
    let eye_y = cy - 6.0 * scale;
    let eye_dx = 20.0 * scale;
    let ink = [26u8, 28, 42, 255];
    let blush = [255u8, 128, 138, 110];

    // Rosy cheeks.
    for side in [-1.0_f32, 1.0_f32] {
        let bx = cx + side * 30.0 * scale;
        let by = cy + 12.0 * scale;
        let r = 10.0 * scale;
        for y in (by - r).max(0.0) as u32..=(by + r).min((h - 1) as f32) as u32 {
            for x in (bx - r).max(0.0) as u32..=(bx + r).min((w - 1) as f32) as u32 {
                if (x as f32 - bx).hypot(y as f32 - by) <= r {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], blush);
                }
            }
        }
    }

    // Eyes matching `profile.eyes` (0=classic, 1=happy, 2=wink, 3=fierce, 4=wide, 5=sleepy).
    let eye_r = if profile.eyes % 6 == 4 {
        11.0 * scale
    } else {
        7.5 * scale
    };
    for (i, side) in [-1.0_f32, 1.0_f32].into_iter().enumerate() {
        let ex = cx + side * eye_dx;
        let style = profile.eyes % 6;
        let draw_line = (style == 1) || (style == 2 && i == 1) || style == 5;
        if draw_line {
            for dx in -((9.0 * scale) as i32)..=((9.0 * scale) as i32) {
                let curve = if style == 1 {
                    ((dx as f32 / (9.0 * scale)).powi(2) * 5.0 * scale) as i32
                } else {
                    0
                };
                for thick in -1..=1 {
                    let px = (ex as i32 + dx).clamp(0, w as i32 - 1) as u32;
                    let py = (eye_y as i32 + curve + thick).clamp(0, h as i32 - 1) as u32;
                    let idx = ((py * w + px) as usize) * 4;
                    pixels[idx..idx + 4].copy_from_slice(&ink);
                }
            }
        } else {
            for y in (eye_y - eye_r).max(0.0) as u32..=(eye_y + eye_r).min((h - 1) as f32) as u32 {
                for x in (ex - eye_r).max(0.0) as u32..=(ex + eye_r).min((w - 1) as f32) as u32 {
                    let d = (x as f32 - ex).hypot(y as f32 - eye_y);
                    if d <= eye_r {
                        let idx = ((y * w + x) as usize) * 4;
                        if style == 4 && d > eye_r * 0.55 {
                            pixels[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                        } else {
                            pixels[idx..idx + 4].copy_from_slice(&ink);
                        }
                    }
                }
            }
            // Bright eye glint.
            let gx = (ex - 2.2 * scale).clamp(0.0, (w - 1) as f32) as u32;
            let gy = (eye_y - 2.5 * scale).clamp(0.0, (h - 1) as f32) as u32;
            let gr = (2.5 * scale).max(1.0) as u32;
            for y in gy.saturating_sub(gr)..=(gy + gr).min(h - 1) {
                for x in gx.saturating_sub(gr)..=(gx + gr).min(w - 1) {
                    let idx = ((y * w + x) as usize) * 4;
                    pixels[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
            if style == 3 {
                // Fierce eyebrow slant.
                for step in -10..=10 {
                    let px =
                        (ex as i32 + (step as f32 * scale) as i32).clamp(0, w as i32 - 1) as u32;
                    let tilt = if side < 0.0 { step } else { -step };
                    let py = (eye_y - 12.0 * scale + tilt as f32 * 0.35 * scale)
                        .clamp(0.0, (h - 1) as f32) as u32;
                    let idx = ((py * w + px) as usize) * 4;
                    pixels[idx..idx + 4].copy_from_slice(&ink);
                }
            }
        }
    }

    // Glasses hint on portrait/faceplate.
    if profile.glasses % 5 == 2 {
        for side in [-1.0_f32, 1.0_f32] {
            let ex = cx + side * eye_dx;
            for y in (eye_y - 10.0 * scale).max(0.0) as u32
                ..=(eye_y + 9.0 * scale).min((h - 1) as f32) as u32
            {
                for x in (ex - 14.0 * scale).max(0.0) as u32
                    ..=(ex + 14.0 * scale).min((w - 1) as f32) as u32
                {
                    let idx = ((y * w + x) as usize) * 4;
                    blend_rgba(&mut pixels[idx..idx + 4], [20, 24, 38, 210]);
                }
            }
        }
    } else if profile.glasses % 5 == 3 {
        for y in
            (eye_y - 9.0 * scale).max(0.0) as u32..=(eye_y + 9.0 * scale).min((h - 1) as f32) as u32
        {
            for x in
                (cx - 34.0 * scale).max(0.0) as u32..=(cx + 34.0 * scale).min((w - 1) as f32) as u32
            {
                let idx = ((y * w + x) as usize) * 4;
                blend_rgba(&mut pixels[idx..idx + 4], [0, 224, 255, 200]);
            }
        }
    }

    // Friendly smile.
    let mouth_y = cy + 20.0 * scale;
    let mouth_w = 16.0 * scale;
    for dx in -(mouth_w as i32)..=(mouth_w as i32) {
        let t = dx as f32 / mouth_w;
        let curve = (1.0 - t * t) * 7.0 * scale;
        for thick in -1..=1 {
            let px = (cx as i32 + dx).clamp(0, w as i32 - 1) as u32;
            let py = (mouth_y as i32 + curve as i32 + thick).clamp(0, h as i32 - 1) as u32;
            let idx = ((py * w + px) as usize) * 4;
            pixels[idx..idx + 4].copy_from_slice(&ink);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_5x7(
    pixels: &mut [u8],
    img_w: u32,
    img_h: u32,
    text: &str,
    scale: u32,
    start_x: u32,
    start_y: u32,
    color: [u8; 4],
) {
    let spacing = 1u32;
    for (ci, ch) in text.chars().enumerate() {
        let glyph = bitmap_glyph_5x7(ch.to_ascii_uppercase());
        let ox = start_x + (ci as u32) * (5 + spacing) * scale;
        for (ry, row_bits) in glyph.iter().enumerate() {
            for rx in 0..5u32 {
                if (row_bits >> (4 - rx)) & 1 == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = ox + rx * scale + dx;
                        let py = start_y + ry as u32 * scale + dy;
                        if px < img_w && py < img_h {
                            let idx = ((py * img_w + px) as usize) * 4;
                            blend_rgba(&mut pixels[idx..idx + 4], color);
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_5x7_centered(
    pixels: &mut [u8],
    img_w: u32,
    img_h: u32,
    text: &str,
    scale: u32,
    cx: i32,
    cy: i32,
    color: [u8; 4],
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let total_w = (chars.len() as u32 * 5 + (chars.len() as u32 - 1)) * scale;
    let total_h = 7 * scale;
    let sx = (cx - total_w as i32 / 2).max(0) as u32;
    let sy = (cy - total_h as i32 / 2).max(0) as u32;
    draw_text_5x7(pixels, img_w, img_h, text, scale, sx, sy, color);
}

fn bitmap_glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '?' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100,
        ],
        '×' | '*' => [
            0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        ' ' => [0b00000; 7],
        _ => [
            0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highres_textures_and_cards_have_expected_dimensions() {
        let felt = build_felt_table_texture();
        assert_eq!(felt.size().x, 512);
        assert_eq!(felt.size().y, 512);

        let wood = build_wood_rail_texture();
        assert_eq!(wood.size().x, 512);
        assert_eq!(wood.size().y, 512);

        let floor = build_studio_floor_texture();
        assert_eq!(floor.size().x, 256);

        let face = build_highres_card_face_image("rank_7", "7", Some("PEEK"), "#38d9a9");
        assert_eq!(face.size().x, CARD_TEX_W);
        assert_eq!(face.size().y, CARD_TEX_H);

        let back = build_highres_card_back_image("#2d3561");
        assert_eq!(back.size().x, CARD_TEX_W);
        assert_eq!(back.size().y, CARD_TEX_H);

        let p = PlayerAvatar::default();
        assert_eq!(build_avatar_face_image(&p).size().x, 128);
        assert_eq!(build_avatar_hud_portrait_image(&p).size().x, 96);
    }

    #[test]
    fn decode_avatar_image_rejects_invalid_bytes() {
        assert!(decode_avatar_image(&[]).is_none());
        assert!(decode_avatar_image(b"not an image").is_none());
    }
}
