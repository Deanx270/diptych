use std::io::Cursor;

use png::{BitDepth, ColorType, Compression, Decoder, Encoder, PixelDimensions, Transformations, Unit};

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const BI_ALPHABITFIELDS: u32 = 6;
const PROFILE_LINKED: u32 = 0x4C49_4E4B;
const PROFILE_EMBEDDED: u32 = 0x4D42_4544;
const MAX_PIXEL_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
struct DecodedDib {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    has_meaningful_alpha: bool,
    all_alpha_zero: bool,
    has_custom_profile: bool,
    x_ppm: u32,
    y_ppm: u32,
}

#[derive(Debug, Clone)]
struct DecodedPng {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    has_alpha_channel: bool,
    has_icc_profile: bool,
    bit_depth: BitDepth,
}

/// Encodes top-down 32-bit BGRA pixels (e.g. from Shell thumbnails) into lossless PNG.
#[must_use]
pub fn encode_bgra_to_png(width: u32, height: u32, bgra: &[u8]) -> Option<Vec<u8>> {
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if width == 0 || height == 0 || bgra.len() != expected {
        return None;
    }
    let mut rgba = Vec::with_capacity(expected);
    for px in bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, width, height);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    Some(out)
}

/// Losslessly encodes a standard 24/32-bit DIB into canonical PNG using fast compression.
///
/// Returns `None` for exotic formats (paletted, compressed, or embedded/linked ICC profiles) so
/// callers keep the original DIB bytes verbatim.
#[must_use]
pub fn encode_dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let decoded = decode_dib(dib)?;
    if decoded.has_custom_profile {
        return None;
    }

    let (color_type, pixels) = if decoded.has_meaningful_alpha {
        (ColorType::Rgba, decoded.rgba)
    } else {
        let mut rgb = Vec::with_capacity((decoded.width as usize) * (decoded.height as usize) * 3);
        for px in decoded.rgba.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
        (ColorType::Rgb, rgb)
    };

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, decoded.width, decoded.height);
        encoder.set_color(color_type);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        if decoded.x_ppm > 0 && decoded.y_ppm > 0 {
            encoder.set_pixel_dims(Some(PixelDimensions {
                xppu: decoded.x_ppm,
                yppu: decoded.y_ppm,
                unit: Unit::Meter,
            }));
        }
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&pixels).ok()?;
    }
    Some(out)
}

/// Returns `true` only when `dib` and `png` match pixel-for-pixel with compatible alpha and color metadata.
#[must_use]
pub fn dib_equivalent_to_png(dib: &[u8], png: &[u8]) -> bool {
    let (Some(d), Some(p)) = (decode_dib(dib), decode_png(png)) else {
        return false;
    };
    if d.has_custom_profile || p.has_icc_profile || p.bit_depth == BitDepth::Sixteen {
        return false;
    }
    if d.width != p.width || d.height != p.height {
        return false;
    }

    let dib_opaque = !d.has_meaningful_alpha && (d.all_alpha_zero || all_alpha_opaque(&d.rgba));
    for (dp, pp) in d
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(p.rgba.as_chunks::<4>().0.iter())
    {
        if dp[0] != pp[0] || dp[1] != pp[1] || dp[2] != pp[2] {
            return false;
        }
        if dib_opaque {
            if p.has_alpha_channel && pp[3] != 255 {
                return false;
            }
        } else if dp[3] != pp[3] {
            return false;
        }
    }
    true
}

/// Synthesizes a bottom-up `CF_DIB` payload from stored PNG bytes for targets requesting DIB on paste.
#[must_use]
pub fn synthesize_dib_from_png(png: &[u8]) -> Option<Vec<u8>> {
    let decoded = decode_png(png)?;
    let use_alpha = decoded.has_alpha_channel && !all_alpha_opaque(&decoded.rgba);
    let bpp = if use_alpha { 32usize } else { 24usize };
    let stride = (decoded.width as usize * bpp).div_ceil(32) * 4;
    let image_size = stride.checked_mul(decoded.height as usize)?;
    if image_size > MAX_PIXEL_BYTES {
        return None;
    }

    let header_size = if use_alpha { 108usize } else { 40usize };
    let mut out = vec![0u8; header_size + image_size];

    write_u32(&mut out, 0, header_size as u32);
    write_i32(&mut out, 4, decoded.width as i32);
    write_i32(&mut out, 8, decoded.height as i32);
    write_u16(&mut out, 12, 1);
    write_u16(&mut out, 14, bpp as u16);
    write_u32(&mut out, 16, if use_alpha { BI_BITFIELDS } else { BI_RGB });
    write_u32(&mut out, 20, image_size as u32);

    if use_alpha {
        write_u32(&mut out, 40, 0x00FF_0000);
        write_u32(&mut out, 44, 0x0000_FF00);
        write_u32(&mut out, 48, 0x0000_00FF);
        write_u32(&mut out, 52, 0xFF00_0000);
        // LCS_sRGB
        write_u32(&mut out, 56, 0x7352_4742);
    }

    let w = decoded.width as usize;
    let h = decoded.height as usize;
    for y in 0..h {
        let src_row = &decoded.rgba[(h - 1 - y) * w * 4..(h - y) * w * 4];
        let dst_row = &mut out[header_size + y * stride..header_size + (y + 1) * stride];
        if use_alpha {
            for (x, px) in src_row.as_chunks::<4>().0.iter().enumerate() {
                let off = x * 4;
                dst_row[off] = px[2];
                dst_row[off + 1] = px[1];
                dst_row[off + 2] = px[0];
                dst_row[off + 3] = px[3];
            }
        } else {
            for (x, px) in src_row.as_chunks::<4>().0.iter().enumerate() {
                let off = x * 3;
                dst_row[off] = px[2];
                dst_row[off + 1] = px[1];
                dst_row[off + 2] = px[0];
            }
        }
    }

    Some(out)
}

/// Generates a compact PNG thumbnail fitting within `max_edge` while preserving aspect ratio.
#[must_use]
/// Reads width and height from a PNG `IHDR` header without decoding pixel data.
pub fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if png.len() < 24 || &png[..8] != SIG || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

#[must_use]
pub fn generate_png_thumbnail(png: &[u8], max_edge: u32) -> Option<Vec<u8>> {
    if max_edge == 0 {
        return None;
    }
    let decoded = decode_png(png)?;
    let (dst_w, dst_h) = fit_within(decoded.width, decoded.height, max_edge);

    let thumb_rgba = if dst_w == decoded.width && dst_h == decoded.height {
        decoded.rgba
    } else {
        box_downsample(&decoded.rgba, decoded.width, decoded.height, dst_w, dst_h)
    };

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, dst_w, dst_h);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&thumb_rgba).ok()?;
    }
    Some(out)
}

/// Losslessly stitches two or more PNG images horizontally or vertically onto an RGBA canvas.
#[must_use]
pub fn stitch_pngs(pngs: &[Vec<u8>], horizontal: bool) -> Option<Vec<u8>> {
    if pngs.len() < 2 {
        return None;
    }
    let mut decoded = Vec::with_capacity(pngs.len());
    for bytes in pngs {
        decoded.push(decode_png(bytes)?);
    }

    let (canvas_w, canvas_h) = if horizontal {
        let mut w = 0u32;
        let mut h = 0u32;
        for img in &decoded {
            w = w.checked_add(img.width)?;
            h = h.max(img.height);
        }
        (w, h)
    } else {
        let mut w = 0u32;
        let mut h = 0u32;
        for img in &decoded {
            w = w.max(img.width);
            h = h.checked_add(img.height)?;
        }
        (w, h)
    };
    let canvas_len = (canvas_w as usize)
        .checked_mul(canvas_h as usize)?
        .checked_mul(4)?;
    if canvas_w == 0 || canvas_h == 0 || canvas_len > MAX_PIXEL_BYTES {
        return None;
    }

    let mut canvas = vec![0u8; canvas_len];
    let dst_stride = (canvas_w as usize) * 4;
    let mut ox = 0usize;
    let mut oy = 0usize;
    for img in &decoded {
        let src_stride = (img.width as usize) * 4;
        for row in 0..img.height as usize {
            let dst_start = (oy + row) * dst_stride + ox * 4;
            let src_start = row * src_stride;
            canvas[dst_start..dst_start + src_stride]
                .copy_from_slice(&img.rgba[src_start..src_start + src_stride]);
        }
        if horizontal {
            ox += img.width as usize;
        } else {
            oy += img.height as usize;
        }
    }

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, canvas_w, canvas_h);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_compression(Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&canvas).ok()?;
    }
    Some(out)
}

fn decode_dib(dib: &[u8]) -> Option<DecodedDib> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = read_u32(dib, 0)? as usize;
    if header_size < 40 || header_size > dib.len() {
        return None;
    }

    let raw_w = read_i32(dib, 4)?;
    let raw_h = read_i32(dib, 8)?;
    if raw_w <= 0 || raw_h == 0 || raw_h == i32::MIN {
        return None;
    }
    let width = raw_w as u32;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    let planes = read_u16(dib, 12)?;
    let bpp = read_u16(dib, 14)?;
    let compression = read_u32(dib, 16)?;
    let x_ppm = read_i32(dib, 24)?.max(0) as u32;
    let y_ppm = read_i32(dib, 28)?.max(0) as u32;
    let colors_used = read_u32(dib, 32)? as usize;

    if planes != 1 || !matches!(bpp, 24 | 32) {
        return None;
    }

    let pixel_count = (width as usize).checked_mul(height as usize)?;
    let rgba_len = pixel_count.checked_mul(4)?;
    if rgba_len > MAX_PIXEL_BYTES {
        return None;
    }

    let has_custom_profile = if header_size >= 124 {
        let cs_type = read_u32(dib, 56)?;
        matches!(cs_type, PROFILE_LINKED | PROFILE_EMBEDDED)
    } else {
        false
    };

    let (r_mask, g_mask, b_mask, a_mask, extra_masks_len) = match compression {
        BI_RGB => (0x00FF_0000u32, 0x0000_FF00u32, 0x0000_00FFu32, 0xFF00_0000u32, 0usize),
        BI_BITFIELDS | BI_ALPHABITFIELDS if bpp == 32 => {
            let need_alpha = compression == BI_ALPHABITFIELDS;
            if header_size >= 56 {
                (
                    read_u32(dib, 40)?,
                    read_u32(dib, 44)?,
                    read_u32(dib, 48)?,
                    read_u32(dib, 52)?,
                    0,
                )
            } else {
                let extra = if need_alpha { 16 } else { 12 };
                if dib.len() < header_size + extra {
                    return None;
                }
                (
                    read_u32(dib, header_size)?,
                    read_u32(dib, header_size + 4)?,
                    read_u32(dib, header_size + 8)?,
                    if need_alpha {
                        read_u32(dib, header_size + 12)?
                    } else {
                        0
                    },
                    extra,
                )
            }
        }
        _ => return None,
    };

    let stride = (width as usize * bpp as usize).div_ceil(32) * 4;
    let palette_bytes = colors_used.checked_mul(4)?;
    let pixel_offset = header_size
        .checked_add(extra_masks_len)?
        .checked_add(palette_bytes)?;
    let required = pixel_offset.checked_add(stride.checked_mul(height as usize)?)?;
    if dib.len() < required {
        return None;
    }

    let r_chan = channel_extract(r_mask)?;
    let g_chan = channel_extract(g_mask)?;
    let b_chan = channel_extract(b_mask)?;
    let a_chan = (a_mask != 0).then(|| channel_extract(a_mask)).flatten();

    let mut rgba = vec![0u8; rgba_len];
    let mut all_alpha_zero = true;
    let mut any_partial_alpha = false;
    let has_explicit_alpha = bpp == 32 && matches!(compression, BI_BITFIELDS | BI_ALPHABITFIELDS) && a_chan.is_some();

    for y in 0..height as usize {
        let src_y = if top_down { y } else { height as usize - 1 - y };
        let src_row = &dib[pixel_offset + src_y * stride..pixel_offset + (src_y + 1) * stride];
        let dst_row = &mut rgba[y * width as usize * 4..(y + 1) * width as usize * 4];

        if bpp == 24 {
            for x in 0..width as usize {
                let s = x * 3;
                let d = x * 4;
                dst_row[d] = src_row[s + 2];
                dst_row[d + 1] = src_row[s + 1];
                dst_row[d + 2] = src_row[s];
                dst_row[d + 3] = 255;
            }
            all_alpha_zero = false;
        } else {
            for x in 0..width as usize {
                let s = x * 4;
                let px = u32::from_le_bytes([
                    src_row[s],
                    src_row[s + 1],
                    src_row[s + 2],
                    src_row[s + 3],
                ]);
                let a = match a_chan {
                    Some((shift, mask, max_val)) => scale_channel((px & mask) >> shift, max_val),
                    None => 255,
                };
                if a != 0 {
                    all_alpha_zero = false;
                }
                if a != 0 && a != 255 {
                    any_partial_alpha = true;
                }
                let d = x * 4;
                dst_row[d] = scale_channel((px & r_chan.1) >> r_chan.0, r_chan.2);
                dst_row[d + 1] = scale_channel((px & g_chan.1) >> g_chan.0, g_chan.2);
                dst_row[d + 2] = scale_channel((px & b_chan.1) >> b_chan.0, b_chan.2);
                dst_row[d + 3] = a;
            }
        }
    }

    let has_meaningful_alpha = if bpp == 24 || a_chan.is_none() {
        false
    } else if has_explicit_alpha {
        !all_alpha_opaque(&rgba)
    } else {
        // BI_RGB 32-bit DIBs frequently store 0x00 in the unused alpha byte; treat all-zero as opaque.
        any_partial_alpha || (!all_alpha_zero && !all_alpha_opaque(&rgba))
    };

    Some(DecodedDib {
        width,
        height,
        rgba,
        has_meaningful_alpha,
        all_alpha_zero,
        has_custom_profile,
        x_ppm,
        y_ppm,
    })
}

fn decode_png(bytes: &[u8]) -> Option<DecodedPng> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let bit_depth = info.bit_depth;
    let has_icc_profile = info.icc_profile.is_some();
    let width = info.width;
    let height = info.height;
    let pixel_count = (width as usize).checked_mul(height as usize)?;
    if pixel_count.checked_mul(4)? > MAX_PIXEL_BYTES {
        return None;
    }

    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..frame.buffer_size()];
    let has_alpha_channel = matches!(frame.color_type, ColorType::Rgba | ColorType::GrayscaleAlpha);

    let mut rgba = vec![0u8; pixel_count * 4];
    match frame.color_type {
        ColorType::Rgba => rgba.copy_from_slice(raw),
        ColorType::Rgb => {
            for (src, dst) in raw.as_chunks::<3>().0.iter().zip(rgba.as_chunks_mut::<4>().0.iter_mut()) {
                *dst = [src[0], src[1], src[2], 255];
            }
        }
        ColorType::Grayscale => {
            for (&g, dst) in raw.iter().zip(rgba.as_chunks_mut::<4>().0.iter_mut()) {
                *dst = [g, g, g, 255];
            }
        }
        ColorType::GrayscaleAlpha => {
            for (src, dst) in raw.as_chunks::<2>().0.iter().zip(rgba.as_chunks_mut::<4>().0.iter_mut()) {
                *dst = [src[0], src[0], src[0], src[1]];
            }
        }
        ColorType::Indexed => return None,
    }

    Some(DecodedPng {
        width,
        height,
        rgba,
        has_alpha_channel,
        has_icc_profile,
        bit_depth,
    })
}

fn channel_extract(mask: u32) -> Option<(u32, u32, u32)> {
    if mask == 0 {
        return None;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    if max_val == 0 {
        return None;
    }
    Some((shift, mask, max_val))
}

fn scale_channel(val: u32, max_val: u32) -> u8 {
    if max_val == 255 {
        val as u8
    } else {
        ((val * 255 + max_val / 2) / max_val) as u8
    }
}

fn all_alpha_opaque(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255)
}

fn fit_within(src_w: u32, src_h: u32, max_edge: u32) -> (u32, u32) {
    if src_w <= max_edge && src_h <= max_edge {
        return (src_w, src_h);
    }
    if src_w >= src_h {
        let h = ((src_h as u64 * max_edge as u64) / src_w as u64).max(1) as u32;
        (max_edge, h)
    } else {
        let w = ((src_w as u64 * max_edge as u64) / src_h as u64).max(1) as u32;
        (w, max_edge)
    }
}

fn box_downsample(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; dst_w as usize * dst_h as usize * 4];
    for dy in 0..dst_h as usize {
        let y0 = dy * src_h as usize / dst_h as usize;
        let y1 = ((dy + 1) * src_h as usize).div_ceil(dst_h as usize).min(src_h as usize);
        for dx in 0..dst_w as usize {
            let x0 = dx * src_w as usize / dst_w as usize;
            let x1 = ((dx + 1) * src_w as usize).div_ceil(dst_w as usize).min(src_w as usize);
            let (mut r, mut g, mut b, mut a, mut count) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let off = (sy * src_w as usize + sx) * 4;
                    r += u64::from(src[off]);
                    g += u64::from(src[off + 1]);
                    b += u64::from(src[off + 2]);
                    a += u64::from(src[off + 3]);
                    count += 1;
                }
            }
            let out_off = (dy * dst_w as usize + dx) * 4;
            dst[out_off] = (r / count) as u8;
            dst[out_off + 1] = (g / count) as u8;
            dst[out_off + 2] = (b / count) as u8;
            dst[out_off + 3] = (a / count) as u8;
        }
    }
    dst
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?))
}

fn read_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    Some(i32::from_le_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?))
}

fn write_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dib_bgra(w: u32, h: u32, pixels_rgba: &[[u8; 4]]) -> Vec<u8> {
        let img_len = (w * h * 4) as usize;
        let mut dib = vec![0u8; 40 + img_len];
        write_u32(&mut dib, 0, 40);
        write_i32(&mut dib, 4, w as i32);
        write_i32(&mut dib, 8, h as i32);
        write_u16(&mut dib, 12, 1);
        write_u16(&mut dib, 14, 32);
        write_u32(&mut dib, 16, BI_RGB);
        write_u32(&mut dib, 20, img_len as u32);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let src = pixels_rgba[(h as usize - 1 - y) * w as usize + x];
                let off = 40 + (y * w as usize + x) * 4;
                dib[off] = src[2];
                dib[off + 1] = src[1];
                dib[off + 2] = src[0];
                dib[off + 3] = src[3];
            }
        }
        dib
    }

    #[test]
    fn round_trips_dib_to_png_and_back_losslessly() {
        let pixels = [
            [247, 76, 0, 255],
            [178, 52, 18, 255],
            [255, 247, 237, 255],
            [28, 30, 33, 255],
        ];
        let dib = sample_dib_bgra(2, 2, &pixels);
        let png = encode_dib_to_png(&dib).expect("png encode");
        assert!(dib_equivalent_to_png(&dib, &png));

        let rebuilt_dib = synthesize_dib_from_png(&png).expect("dib synthesize");
        assert!(dib_equivalent_to_png(&rebuilt_dib, &png));
    }

    #[test]
    fn treats_all_zero_bi_rgb_alpha_as_opaque_when_matching_png() {
        let dib_zero_alpha = sample_dib_bgra(1, 1, &[[10, 20, 30, 0]]);
        let dib_opaque = sample_dib_bgra(1, 1, &[[10, 20, 30, 255]]);
        let png = encode_dib_to_png(&dib_opaque).unwrap();
        assert!(dib_equivalent_to_png(&dib_zero_alpha, &png));
    }

    #[test]
    fn rejects_mismatched_pixels_and_embedded_icc_profile() {
        let a = sample_dib_bgra(1, 1, &[[10, 20, 30, 255]]);
        let b = sample_dib_bgra(1, 1, &[[10, 20, 31, 255]]);
        let png_b = encode_dib_to_png(&b).unwrap();
        assert!(!dib_equivalent_to_png(&a, &png_b));

        let mut v5 = vec![0u8; 124 + 4];
        write_u32(&mut v5, 0, 124);
        write_i32(&mut v5, 4, 1);
        write_i32(&mut v5, 8, 1);
        write_u16(&mut v5, 12, 1);
        write_u16(&mut v5, 14, 32);
        write_u32(&mut v5, 16, BI_RGB);
        write_u32(&mut v5, 56, PROFILE_EMBEDDED);
        assert!(encode_dib_to_png(&v5).is_none());
        assert!(!dib_equivalent_to_png(&v5, &png_b));
    }

    #[test]
    fn reads_png_dimensions_from_ihdr_and_rejects_invalid() {
        let pixels = vec![[10u8, 20, 30, 255]; 12 * 7];
        let img = sample_dib_bgra(12, 7, &pixels);
        let png = encode_dib_to_png(&img).unwrap();
        assert_eq!(png_dimensions(&png), Some((12, 7)));
        assert_eq!(png_dimensions(b"not a png"), None);
    }

    #[test]
    fn generates_aspect_preserving_thumbnail() {
        let mut pixels = Vec::with_capacity(64 * 32);
        for _ in 0..(64 * 32) {
            pixels.push([247, 76, 0, 255]);
        }
        let dib = sample_dib_bgra(64, 32, &pixels);
        let png = encode_dib_to_png(&dib).unwrap();
        let thumb = generate_png_thumbnail(&png, 16).expect("thumbnail");
        let decoded = decode_png(&thumb).unwrap();
        assert_eq!((decoded.width, decoded.height), (16, 8));
    }

    #[test]
    fn stitches_pngs_horizontally_and_vertically() {
        let red = encode_dib_to_png(&sample_dib_bgra(2, 2, &[[255, 0, 0, 255]; 4])).unwrap();
        let blue = encode_dib_to_png(&sample_dib_bgra(3, 1, &[[0, 0, 255, 255]; 3])).unwrap();

        let horiz = decode_png(&stitch_pngs(&[red.clone(), blue.clone()], true).unwrap()).unwrap();
        assert_eq!((horiz.width, horiz.height), (5, 2));
        assert_eq!(&horiz.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&horiz.rgba[2 * 4..3 * 4], &[0, 0, 255, 255]);

        let vert = decode_png(&stitch_pngs(&[red, blue], false).unwrap()).unwrap();
        assert_eq!((vert.width, vert.height), (3, 3));
        assert_eq!(&vert.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&vert.rgba[2 * 3 * 4..2 * 3 * 4 + 4], &[0, 0, 255, 255]);
    }
}
