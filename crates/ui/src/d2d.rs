use std::cell::Cell;
use std::io::Cursor;

use png::{ColorType, Decoder, Transformations};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWMWCP_ROUND, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{BOOL, PCWSTR, Result as WinResult, w};

use crate::state::RectF;
use crate::theme::{ColorRgba, font_sizes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Leading,
    Center,
    Trailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Meta,
    Body,
    BodyWrap,
    BodyStrong,
    Input,
    Title,
    Mono,
}

pub struct D2dResources {
    pub factory: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub fmt_meta: IDWriteTextFormat,
    pub fmt_body: IDWriteTextFormat,
    pub fmt_body_wrap: IDWriteTextFormat,
    pub fmt_body_strong: IDWriteTextFormat,
    pub fmt_input: IDWriteTextFormat,
    pub fmt_title: IDWriteTextFormat,
    pub fmt_mono: IDWriteTextFormat,
}

impl std::fmt::Debug for D2dResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("D2dResources").finish_non_exhaustive()
    }
}

impl D2dResources {
    pub fn new() -> WinResult<Self> {
        Self::new_with_font(None, None)
    }

    pub fn new_with_font(font_family: Option<&str>, body_size: Option<f32>) -> WinResult<Self> {
        // SAFETY: Initializes single-threaded Direct2D and shared DirectWrite factories.
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let (fmt_meta, fmt_body, fmt_body_wrap, fmt_body_strong, fmt_input, fmt_title, fmt_mono) =
            build_text_formats(&dwrite, font_family, body_size)?;

        Ok(Self {
            factory,
            dwrite,
            fmt_meta,
            fmt_body,
            fmt_body_wrap,
            fmt_body_strong,
            fmt_input,
            fmt_title,
            fmt_mono,
        })
    }

    pub fn set_ui_font(&mut self, font_family: Option<&str>, body_size: Option<f32>) -> WinResult<()> {
        let (fmt_meta, fmt_body, fmt_body_wrap, fmt_body_strong, fmt_input, fmt_title, fmt_mono) =
            build_text_formats(&self.dwrite, font_family, body_size)?;
        self.fmt_meta = fmt_meta;
        self.fmt_body = fmt_body;
        self.fmt_body_wrap = fmt_body_wrap;
        self.fmt_body_strong = fmt_body_strong;
        self.fmt_input = fmt_input;
        self.fmt_title = fmt_title;
        self.fmt_mono = fmt_mono;
        Ok(())
    }

    pub fn create_target(
        &self,
        hwnd_raw: isize,
        width: u32,
        height: u32,
    ) -> WinResult<ID2D1HwndRenderTarget> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            ..D2D1_RENDER_TARGET_PROPERTIES::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: HWND(hwnd_raw as *mut _),
            pixelSize: D2D_SIZE_U {
                width: width.max(1),
                height: height.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        // SAFETY: Caller supplies a live top-level HWND sized to at least 1x1 pixels.
        let target = unsafe { self.factory.CreateHwndRenderTarget(&rt_props, &hwnd_props)? };
        unsafe {
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        }
        Ok(target)
    }

    pub fn format(&self, style: TextStyle) -> &IDWriteTextFormat {
        match style {
            TextStyle::Meta => &self.fmt_meta,
            TextStyle::Body => &self.fmt_body,
            TextStyle::BodyWrap => &self.fmt_body_wrap,
            TextStyle::BodyStrong => &self.fmt_body_strong,
            TextStyle::Input => &self.fmt_input,
            TextStyle::Title => &self.fmt_title,
            TextStyle::Mono => &self.fmt_mono,
        }
    }
}

type TextFormatTuple = (
    IDWriteTextFormat,
    IDWriteTextFormat,
    IDWriteTextFormat,
    IDWriteTextFormat,
    IDWriteTextFormat,
    IDWriteTextFormat,
    IDWriteTextFormat,
);

fn build_text_formats(
    dwrite: &IDWriteFactory,
    font_family: Option<&str>,
    body_size: Option<f32>,
) -> WinResult<TextFormatTuple> {
    let family_str = font_family
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Segoe UI");
    let family_w: Vec<u16> = family_str.encode_utf16().chain(std::iter::once(0)).collect();
    let ui_font = PCWSTR(family_w.as_ptr());
    let mono_font = w!("Consolas");

    let body_sz = body_size.unwrap_or(font_sizes::BODY).clamp(11.0, 18.0);
    let delta = body_sz - font_sizes::BODY;
    let meta_sz = (font_sizes::META + delta * 0.5).clamp(10.0, 15.0);
    let input_sz = (font_sizes::INPUT + delta * 0.75).clamp(12.0, 18.0);
    let title_sz = (font_sizes::TITLE + delta * 0.5).clamp(14.0, 20.0);

    let make_fmt = |family: PCWSTR, weight, size: f32, wrap: bool| -> WinResult<IDWriteTextFormat> {
        // SAFETY: Factory is valid and `family` points to a NUL-terminated UTF-16 string.
        let fmt = unsafe {
            dwrite.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )?
        };
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            delimiter: 0,
            delimiterCount: 0,
        };
        unsafe {
            fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            fmt.SetParagraphAlignment(if wrap {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            })?;
            let sign = dwrite.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(&trimming, Some(&sign))?;
        }
        Ok(fmt)
    };

    let fmt_body_wrap = make_fmt(ui_font, DWRITE_FONT_WEIGHT_NORMAL, body_sz, true)?;
    let line_pitch = (body_sz * 1.38).round().max(16.0);
    let baseline = (line_pitch * 0.75).round();
    // SAFETY: Uniform line pitch keeps multi-line popup text rows cleanly bounded.
    unsafe {
        fmt_body_wrap.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line_pitch, baseline)?;
    }

    Ok((
        make_fmt(ui_font, DWRITE_FONT_WEIGHT_NORMAL, meta_sz, false)?,
        make_fmt(ui_font, DWRITE_FONT_WEIGHT_NORMAL, body_sz, false)?,
        fmt_body_wrap,
        make_fmt(ui_font, DWRITE_FONT_WEIGHT_MEDIUM, body_sz, false)?,
        make_fmt(ui_font, DWRITE_FONT_WEIGHT_NORMAL, input_sz, false)?,
        make_fmt(ui_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, title_sz, false)?,
        make_fmt(mono_font, DWRITE_FONT_WEIGHT_NORMAL, meta_sz, true)?,
    ))
}

/// Applies Windows 11 rounded corners and dark/light titlebar frame attributes.
pub fn apply_dwm_chrome(hwnd_raw: isize, is_dark: bool) {
    let hwnd = HWND(hwnd_raw as *mut _);
    let dark_val: i32 = i32::from(is_dark);
    let corner_val = DWMWCP_ROUND;
    // SAFETY: Attribute pointers and byte lengths match each DWM attribute's exact type.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            core::ptr::from_ref(&corner_val).cast(),
            size_of_val(&corner_val) as u32,
        );
    }
}

pub fn colorf(c: ColorRgba) -> D2D1_COLOR_F {
    let (r, g, b, a) = c.as_f32_rgba();
    D2D1_COLOR_F { r, g, b, a }
}

pub fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

pub fn rounded(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

thread_local! {
    static ACTIVE_BRUSH: Cell<*const ID2D1SolidColorBrush> = const { Cell::new(core::ptr::null()) };
}

struct FrameBrushGuard;

impl Drop for FrameBrushGuard {
    fn drop(&mut self) {
        ACTIVE_BRUSH.with(|c| c.set(core::ptr::null()));
    }
}

/// Reuses a single solid-color brush across all drawing primitives within `f`.
pub fn with_frame_brush<R>(target: &ID2D1HwndRenderTarget, f: impl FnOnce() -> R) -> R {
    let brush = solid_brush(target, ColorRgba::rgb(0, 0, 0)).ok();
    let _guard = FrameBrushGuard;
    if let Some(ref b) = brush {
        ACTIVE_BRUSH.with(|c| c.set(core::ptr::from_ref(b)));
    }
    f()
}

fn with_solid_brush(
    target: &ID2D1HwndRenderTarget,
    color: ColorRgba,
    draw: impl FnOnce(&ID2D1SolidColorBrush),
) {
    let cached = ACTIVE_BRUSH.with(Cell::get);
    if !cached.is_null() {
        // SAFETY: `with_frame_brush` keeps the stack-owned brush alive for the full call and clears TLS on Drop.
        let brush = unsafe { &*cached };
        unsafe { brush.SetColor(&colorf(color)) };
        draw(brush);
        return;
    }
    if let Ok(brush) = solid_brush(target, color) {
        draw(&brush);
    }
}

pub fn solid_brush(target: &ID2D1HwndRenderTarget, color: ColorRgba) -> WinResult<ID2D1SolidColorBrush> {
    // SAFETY: `target` is a valid render target created by `D2dResources`.
    unsafe { target.CreateSolidColorBrush(&colorf(color), None) }
}

pub fn fill_rect(target: &ID2D1HwndRenderTarget, r: RectF, color: ColorRgba) {
    with_solid_brush(target, color, |brush| {
        // SAFETY: Valid target and initialized rectangle/brush.
        unsafe { target.FillRectangle(&d2d_rect(r), brush) };
    });
}

pub fn push_clip(target: &ID2D1HwndRenderTarget, r: RectF) {
    // SAFETY: Caller pairs each `push_clip` with `pop_clip` inside a `BeginDraw`/`EndDraw` block.
    unsafe {
        target.PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
}

pub fn pop_clip(target: &ID2D1HwndRenderTarget) {
    // SAFETY: Matches a preceding `push_clip` in the active drawing batch.
    unsafe {
        target.PopAxisAlignedClip();
    }
}

pub fn fill_round(target: &ID2D1HwndRenderTarget, r: RectF, radius: f32, color: ColorRgba) {
    with_solid_brush(target, color, |brush| {
        unsafe { target.FillRoundedRectangle(&rounded(r, radius), brush) };
    });
}

pub fn stroke_round(
    target: &ID2D1HwndRenderTarget,
    r: RectF,
    radius: f32,
    width: f32,
    color: ColorRgba,
) {
    with_solid_brush(target, color, |brush| {
        unsafe { target.DrawRoundedRectangle(&rounded(r, radius), brush, width, None) };
    });
}

pub fn draw_line(
    target: &ID2D1HwndRenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: ColorRgba,
) {
    let rect = if (y1 - y0).abs() <= (x1 - x0).abs() {
        RectF::new(x0.min(x1), y0, x0.max(x1), y0 + 1.0)
    } else {
        RectF::new(x0, y0.min(y1), x0 + 1.0, y0.max(y1))
    };
    fill_rect(target, rect, color);
}

pub fn draw_text(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    text: &str,
    rect: RectF,
    style: TextStyle,
    align: TextAlign,
    color: ColorRgba,
) {
    if text.is_empty() {
        return;
    }
    let fmt = res.format(style);
    let dw_align = match align {
        TextAlign::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
        TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        TextAlign::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    with_solid_brush(target, color, |brush| {
        // SAFETY: Valid DirectWrite format, brush, and UTF-16 slice bounded for the call.
        unsafe {
            let _ = fmt.SetTextAlignment(dw_align);
            target.DrawText(
                &wide,
                fmt,
                &d2d_rect(rect),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    });
}

fn utf8_to_utf16_idx(text: &str, byte_pos: usize) -> u32 {
    let mut bytes = 0usize;
    let mut units = 0u32;
    for ch in text.chars() {
        if bytes >= byte_pos {
            break;
        }
        bytes += ch.len_utf8();
        units += ch.len_utf16() as u32;
    }
    units
}

fn utf16_to_utf8_idx(text: &str, utf16_pos: u32) -> usize {
    let mut bytes = 0usize;
    let mut units = 0u32;
    for ch in text.chars() {
        if units >= utf16_pos {
            break;
        }
        let next_units = units + ch.len_utf16() as u32;
        if next_units > utf16_pos {
            break;
        }
        units = next_units;
        bytes += ch.len_utf8();
    }
    bytes
}

/// Returns X advance (DIP) of `byte_pos` within single-line `text` using DirectWrite layout metrics.
#[must_use]
pub fn caret_x_for_byte(res: &D2dResources, text: &str, byte_pos: usize, style: TextStyle) -> f32 {
    if text.is_empty() || byte_pos == 0 {
        return 0.0;
    }
    if byte_pos >= text.len() {
        return measure_text_width(res, text, style);
    }
    let fmt = res.format(style);
    let wide: Vec<u16> = text.encode_utf16().collect();
    let pos16 = utf8_to_utf16_idx(text, byte_pos);
    // SAFETY: DirectWrite factory, format, and UTF-16 slice are valid for the call duration.
    unsafe {
        let Ok(layout) = res.dwrite.CreateTextLayout(&wide, fmt, 8192.0, 64.0) else {
            return 0.0;
        };
        let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
        if layout
            .HitTestTextPosition(pos16, false, &mut x, &mut y, &mut metrics)
            .is_ok()
        {
            x
        } else {
            0.0
        }
    }
}

/// Maps a horizontal offset (DIP, relative to text origin) to a UTF-8 byte boundary in `text`.
#[must_use]
pub fn byte_for_point_x(res: &D2dResources, text: &str, x: f32, style: TextStyle) -> usize {
    if text.is_empty() || x <= 0.0 {
        return 0;
    }
    let fmt = res.format(style);
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: DirectWrite factory, format, and UTF-16 slice are valid for the call duration.
    unsafe {
        let Ok(layout) = res.dwrite.CreateTextLayout(&wide, fmt, 8192.0, 64.0) else {
            return text.len();
        };
        let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        let mut trailing = BOOL(0);
        let mut inside = BOOL(0);
        let mut metrics = DWRITE_HIT_TEST_METRICS::default();
        if layout
            .HitTestPoint(x, 12.0, &mut trailing, &mut inside, &mut metrics)
            .is_err()
        {
            return text.len();
        }
        let pos16 = if trailing.as_bool() {
            metrics.textPosition.saturating_add(metrics.length)
        } else {
            metrics.textPosition
        };
        utf16_to_utf8_idx(text, pos16)
    }
}

/// Measures single-line advance width (including trailing spaces) for caret placement.
#[must_use]
pub fn measure_text_width(res: &D2dResources, text: &str, style: TextStyle) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let fmt = res.format(style);
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: DirectWrite factory, format, and UTF-16 slice are valid for the call duration.
    unsafe {
        let Ok(layout) = res.dwrite.CreateTextLayout(&wide, fmt, 4096.0, 64.0) else {
            return 0.0;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut metrics).is_ok() {
            metrics.widthIncludingTrailingWhitespace
        } else {
            0.0
        }
    }
}

/// Measures wrapped text bounds up to `max_width` × `max_height` for tight tooltip sizing.
#[must_use]
pub fn measure_wrapped_text_size(
    res: &D2dResources,
    text: &str,
    style: TextStyle,
    max_width: f32,
    max_height: f32,
) -> (f32, f32) {
    if text.is_empty() {
        return (0.0, 0.0);
    }
    let fmt = res.format(style);
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: DirectWrite factory, format, and UTF-16 slice are valid for the call duration.
    unsafe {
        let Ok(layout) = res.dwrite.CreateTextLayout(&wide, fmt, max_width.max(40.0), max_height.max(20.0)) else {
            return (max_width.min(200.0), 36.0);
        };
        let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if layout.GetMetrics(&mut metrics).is_ok() {
            (
                metrics.widthIncludingTrailingWhitespace.ceil().clamp(40.0, max_width),
                metrics.height.ceil().clamp(18.0, max_height),
            )
        } else {
            (max_width.min(200.0), 36.0)
        }
    }
}

pub fn create_bitmap_from_png(
    target: &ID2D1HwndRenderTarget,
    png_bytes: &[u8],
) -> Option<ID2D1Bitmap> {
    let (w, h, bgra) = decode_png_premul_bgra(png_bytes)?;
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let pitch = w.checked_mul(4)?;
    // SAFETY: `bgra` holds `w * h * 4` bytes matching `pitch` and `size`.
    unsafe {
        target
            .CreateBitmap(
                D2D_SIZE_U { width: w, height: h },
                Some(bgra.as_ptr().cast()),
                pitch,
                &props,
            )
            .ok()
    }
}

/// Decodes PNG bytes into premultiplied BGRA pixels suitable for Direct2D bitmaps.
#[must_use]
pub fn decode_png_premul_bgra(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..frame.buffer_size()];
    let (w, h) = (frame.width, frame.height);
    let px_count = (w as usize).checked_mul(h as usize)?;
    if px_count == 0 || px_count > 16 * 1024 * 1024 {
        return None;
    }

    let mut bgra = vec![0u8; px_count * 4];
    match frame.color_type {
        ColorType::Rgba => {
            for (src, dst) in raw
                .as_chunks::<4>()
                .0
                .iter()
                .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
            {
                let a = u16::from(src[3]);
                let pm = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
                *dst = [pm(src[2]), pm(src[1]), pm(src[0]), src[3]];
            }
        }
        ColorType::Rgb => {
            for (src, dst) in raw
                .as_chunks::<3>()
                .0
                .iter()
                .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
            {
                *dst = [src[2], src[1], src[0], 255];
            }
        }
        ColorType::Grayscale => {
            for (&g, dst) in raw.iter().zip(bgra.as_chunks_mut::<4>().0.iter_mut()) {
                *dst = [g, g, g, 255];
            }
        }
        ColorType::GrayscaleAlpha => {
            for (src, dst) in raw
                .as_chunks::<2>()
                .0
                .iter()
                .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
            {
                let g = ((u16::from(src[0]) * u16::from(src[1]) + 127) / 255) as u8;
                *dst = [g, g, g, src[1]];
            }
        }
        ColorType::Indexed => return None,
    }
    Some((w, h, bgra))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_premul_bgra_swaps_channels_and_premultiplies() {
        let mut encoded = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut encoded, 1, 1);
            enc.set_color(ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[200, 100, 50, 128]).unwrap();
        }
        let (w, h, bgra) = decode_png_premul_bgra(&encoded).unwrap();
        assert_eq!((w, h), (1, 1));
        assert_eq!(bgra[3], 128);
        assert!(bgra[2] > bgra[1] && bgra[1] > bgra[0]);
    }
}
