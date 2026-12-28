//! Turns clipboard image formats into PNG plus a thumbnail. Pure: no Windows calls.

use std::io::Cursor;

use image::imageops::{self, FilterType};
use image::{ImageFormat, RgbaImage};

use crate::store::{ContentKind, content_hash};

/// Thumbnails are stored at twice the largest size the interface shows (136 × 92),
/// so they stay sharp at 200 % scaling.
pub const THUMB_WIDTH: u32 = 272;
pub const THUMB_HEIGHT: u32 = 184;

/// Larger images are skipped rather than risking a huge allocation.
const MAX_PIXELS: u64 = 64_000_000;

pub fn decode_png(bytes: &[u8]) -> Option<RgbaImage> {
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png).ok()?;
    within_limits(img.into_rgba8())
}

/// Decodes a `CF_DIB` / `CF_DIBV5` block by giving it the BMP file header it lacks.
pub fn decode_dib(dib: &[u8]) -> Option<RgbaImage> {
    let header_size = read_u32(dib, 0)? as usize;
    let bit_count = read_u16(dib, 14)?;
    let compression = read_u32(dib, 16)?;
    let colors_used = read_u32(dib, 32)? as usize;

    const BI_BITFIELDS: u32 = 3;
    const BI_ALPHABITFIELDS: u32 = 6;
    // Only the old 40-byte header keeps its colour masks outside the header.
    let masks = match (header_size, compression) {
        (40, BI_BITFIELDS) => 12,
        (40, BI_ALPHABITFIELDS) => 16,
        _ => 0,
    };
    let palette = if bit_count <= 8 {
        if colors_used == 0 { 1usize << bit_count } else { colors_used }
    } else {
        colors_used
    } * 4;
    let pixel_offset = 14 + header_size + masks + palette;
    if pixel_offset > dib.len() + 14 {
        return None;
    }

    let mut bmp = Vec::with_capacity(dib.len() + 14);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((dib.len() + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&(pixel_offset as u32).to_le_bytes());
    bmp.extend_from_slice(dib);

    let img = image::load_from_memory_with_format(&bmp, ImageFormat::Bmp).ok()?;
    let mut rgba = within_limits(img.into_rgba8())?;
    // Many programs write 32-bit DIBs with every alpha byte at 0; that means opaque.
    if rgba.pixels().all(|p| p[3] == 0) {
        rgba.pixels_mut().for_each(|p| p[3] = 255);
    }
    Some(rgba)
}

pub fn encode_png(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// `CF_DIBV5` block: BITMAPV5HEADER, 32-bit BGRA with an alpha mask, bottom-up rows, sRGB.
pub fn encode_dibv5(img: &RgbaImage) -> Vec<u8> {
    const HEADER: u32 = 124;
    const BI_BITFIELDS: u32 = 3;
    const LCS_SRGB: u32 = 0x7352_4742;
    const LCS_GM_IMAGES: u32 = 4;
    let (w, h) = img.dimensions();
    let pixels = w as usize * h as usize * 4;
    let mut d = Vec::with_capacity(HEADER as usize + pixels);
    d.extend_from_slice(&HEADER.to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(h as i32).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes()); // planes
    d.extend_from_slice(&32u16.to_le_bytes());
    d.extend_from_slice(&BI_BITFIELDS.to_le_bytes());
    d.extend_from_slice(&(pixels as u32).to_le_bytes());
    d.extend_from_slice(&2835i32.to_le_bytes()); // 72 dpi
    d.extend_from_slice(&2835i32.to_le_bytes());
    d.extend_from_slice(&[0; 8]); // colours used / important
    for mask in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff, 0xff00_0000] {
        d.extend_from_slice(&mask.to_le_bytes());
    }
    d.extend_from_slice(&LCS_SRGB.to_le_bytes());
    d.extend_from_slice(&[0; 36 + 12]); // endpoints and gamma, unused with sRGB
    d.extend_from_slice(&LCS_GM_IMAGES.to_le_bytes());
    d.extend_from_slice(&[0; 12]); // profile data, profile size, reserved
    debug_assert_eq!(d.len(), HEADER as usize);
    for row in img.rows().rev() {
        for p in row {
            d.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    d
}

/// Fills `THUMB_WIDTH × THUMB_HEIGHT` (cropping the centre), without enlarging small images.
pub fn thumbnail(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let scale = f64::max(THUMB_WIDTH as f64 / w as f64, THUMB_HEIGHT as f64 / h as f64);
    let scaled = if scale < 1.0 {
        let sw = ((w as f64 * scale).round() as u32).max(THUMB_WIDTH);
        let sh = ((h as f64 * scale).round() as u32).max(THUMB_HEIGHT);
        imageops::resize(img, sw, sh, FilterType::Triangle)
    } else {
        img.clone()
    };
    let (sw, sh) = scaled.dimensions();
    let cw = sw.min(THUMB_WIDTH);
    let ch = sh.min(THUMB_HEIGHT);
    imageops::crop_imm(&scaled, (sw - cw) / 2, (sh - ch) / 2, cw, ch).to_image()
}

/// Hash of the pixels, so the same picture copied as PNG or as DIB counts as a repeat.
pub fn pixel_hash(img: &RgbaImage) -> [u8; 32] {
    let (w, h) = img.dimensions();
    let mut bytes = Vec::with_capacity(8 + img.as_raw().len());
    bytes.extend_from_slice(&w.to_le_bytes());
    bytes.extend_from_slice(&h.to_le_bytes());
    bytes.extend_from_slice(img.as_raw());
    content_hash(ContentKind::Image, &bytes)
}

fn within_limits(img: RgbaImage) -> Option<RgbaImage> {
    let (w, h) = img.dimensions();
    (w > 0 && h > 0 && (w as u64) * (h as u64) <= MAX_PIXELS).then_some(img)
}

fn read_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// BITMAPINFOHEADER (40 bytes) + pixels. `height > 0` means bottom-up rows.
    fn dib(width: i32, height: i32, bit_count: u16, pixels: &[u8]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&40u32.to_le_bytes());
        d.extend_from_slice(&width.to_le_bytes());
        d.extend_from_slice(&height.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&bit_count.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
        d.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
        d.extend_from_slice(&[0; 16]);
        d.extend_from_slice(pixels);
        d
    }

    #[test]
    fn dib_32bit_bottom_up_with_zero_alpha_is_opaque() {
        // Rows bottom-up, BGRA: bottom row blue, green; top row red, white.
        let pixels = [
            255, 0, 0, 0, 0, 255, 0, 0, // bottom
            0, 0, 255, 0, 255, 255, 255, 0, // top
        ];
        let img = decode_dib(&dib(2, 2, 32, &pixels)).unwrap();
        assert_eq!(img.dimensions(), (2, 2));
        assert_eq!(*img.get_pixel(0, 0), Rgba([255, 0, 0, 255]));
        assert_eq!(*img.get_pixel(1, 0), Rgba([255, 255, 255, 255]));
        assert_eq!(*img.get_pixel(0, 1), Rgba([0, 0, 255, 255]));
        assert_eq!(*img.get_pixel(1, 1), Rgba([0, 255, 0, 255]));
    }

    #[test]
    fn dib_24bit_with_row_padding() {
        // 3 px wide → 9 bytes per row, padded to 12. Top-down (negative height).
        let mut pixels = Vec::new();
        for _ in 0..2 {
            pixels.extend_from_slice(&[0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]);
        }
        let img = decode_dib(&dib(3, -2, 24, &pixels)).unwrap();
        assert_eq!(img.dimensions(), (3, 2));
        assert_eq!(*img.get_pixel(0, 0), Rgba([255, 0, 0, 255]));
        assert_eq!(*img.get_pixel(2, 1), Rgba([0, 0, 255, 255]));
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(decode_dib(&[1, 2, 3]).is_none());
        assert!(decode_png(b"not a png").is_none());
    }

    #[test]
    fn png_round_trip_and_same_hash_as_dib() {
        let pixels = [255, 0, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0, 255, 255, 255, 0];
        let from_dib = decode_dib(&dib(2, 2, 32, &pixels)).unwrap();
        let png = encode_png(&from_dib).unwrap();
        let from_png = decode_png(&png).unwrap();
        assert_eq!(from_png, from_dib);
        assert_eq!(pixel_hash(&from_png), pixel_hash(&from_dib));
    }

    #[test]
    fn dibv5_round_trip_keeps_pixels_and_alpha() {
        let img = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8 * 80, y as u8 * 120, 200, 128 + x as u8]));
        let dib = encode_dibv5(&img);
        assert_eq!(dib.len(), 124 + 3 * 2 * 4);
        assert_eq!(decode_dib(&dib).unwrap(), img);
    }

    #[test]
    fn thumbnail_sizes() {
        let size = |w, h| thumbnail(&RgbaImage::new(w, h)).dimensions();
        assert_eq!(size(1440, 960), (THUMB_WIDTH, THUMB_HEIGHT));
        assert_eq!(size(3000, 500), (THUMB_WIDTH, THUMB_HEIGHT));
        assert_eq!(size(400, 4000), (THUMB_WIDTH, THUMB_HEIGHT));
        assert_eq!(size(100, 50), (100, 50), "small images are not enlarged");
        assert_eq!(size(600, 100), (THUMB_WIDTH, 100));
    }
}
