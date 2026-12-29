use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT,
    SIIGBF_THUMBNAILONLY,
};
use windows::core::PCWSTR;

use crate::window::to_wide_null;

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Guard exclusively owns the HBITMAP returned by `GetImage`.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

/// Fetches a thumbnail (or shell icon when `thumbnail_only` is `false`) as top-down BGRA pixels.
#[must_use]
pub fn shell_thumbnail_bgra(
    path: &Path,
    max_edge: u32,
    thumbnail_only: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    if !path.exists() {
        return None;
    }
    let edge = max_edge.clamp(16, 512) as i32;
    let wide = to_wide_null(&path.to_string_lossy());

    // SAFETY: STA COM initialization + Shell item lookup + GDI DIB readback with RAII cleanup.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let flags = SIIGBF_BIGGERSIZEOK
            | if thumbnail_only {
                SIIGBF_THUMBNAILONLY
            } else {
                SIIGBF_RESIZETOFIT
            };
        let hbmp = factory.GetImage(SIZE { cx: edge, cy: edge }, flags).ok()?;
        let _guard = BitmapGuard(hbmp);

        let mut bm = BITMAP::default();
        let info_bytes = GetObjectW(
            HGDIOBJ(hbmp.0),
            size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        );
        if info_bytes == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return None;
        }
        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let byte_len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if byte_len == 0 || byte_len > 16 * 1024 * 1024 {
            return None;
        }

        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; byte_len];
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            h,
            Some(bgra.as_mut_ptr().cast()),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        if lines == 0 {
            return None;
        }
        normalize_all_zero_alpha(&mut bgra);
        Some((w, h, bgra))
    }
}

fn normalize_all_zero_alpha(bgra: &mut [u8]) {
    let all_zero = bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0);
    if all_zero {
        for px in bgra.as_chunks_mut::<4>().0.iter_mut() {
            px[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_all_zero_alpha_without_touching_real_transparency() {
        let mut opaque = [10u8, 20, 30, 0, 40, 50, 60, 0];
        normalize_all_zero_alpha(&mut opaque);
        assert_eq!(opaque[3], 255);
        assert_eq!(opaque[7], 255);

        let mut alpha = [10u8, 20, 30, 0, 40, 50, 60, 128];
        normalize_all_zero_alpha(&mut alpha);
        assert_eq!(alpha[3], 0);
        assert_eq!(alpha[7], 128);
    }
}
