use std::ptr;
use std::thread;
use std::time::Duration;

use diptych_core::{FormatId, FormatPolicy, PrivacyFlags, RawClip, RawFormat};
use windows_sys::Win32::Foundation::{GetLastError, GlobalFree, HGLOBAL};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW,
    GetClipboardOwner, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Ole::{
    CF_DIB, CF_DIBV5, CF_HDROP, CF_OEMTEXT, CF_TEXT, CF_UNICODETEXT, OleFlushClipboard,
};

use crate::error::Win32Error;
use crate::window::{WindowHandle, process_name_for_hwnd, to_wide_null};

const OPEN_RETRIES: usize = 3;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(5);
const MAX_CLIP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_SEARCH_PASTE_BYTES: usize = 1024 * 1024;
const LEGACY_VIEWER_IGNORE: &str = "Clipboard Viewer Ignore";

#[derive(Debug, Clone, Copy)]
pub struct RegisteredFormats {
    pub png: u32,
    pub html: u32,
    pub rtf: u32,
    pub exclude_monitor: u32,
    pub can_include_history: u32,
    pub viewer_ignore: u32,
    pub diptych_ignore: u32,
}

impl RegisteredFormats {
    pub fn register() -> Result<Self, Win32Error> {
        Ok(Self {
            png: register_format(FormatId::PNG)?,
            html: register_format(FormatId::HTML)?,
            rtf: register_format(FormatId::RTF)?,
            exclude_monitor: register_format(FormatId::EXCLUDE_MONITOR)?,
            can_include_history: register_format(FormatId::CAN_INCLUDE_HISTORY)?,
            viewer_ignore: register_format(LEGACY_VIEWER_IGNORE)?,
            diptych_ignore: register_format(FormatId::DIPTYCH_IGNORE)?,
        })
    }
}

pub fn register_format(name: &str) -> Result<u32, Win32Error> {
    let wide = to_wide_null(name);
    // SAFETY: `wide` is NUL-terminated UTF-16 valid for the duration of the call.
    let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    if id == 0 {
        // SAFETY: Called immediately after a failing Win32 call on the same thread.
        return Err(Win32Error::new("RegisterClipboardFormatW", unsafe {
            GetLastError()
        }));
    }
    Ok(id)
}

struct ClipboardGuard;

impl ClipboardGuard {
    fn open(owner: WindowHandle) -> Result<Self, Win32Error> {
        let mut last_err = 0u32;
        for attempt in 0..OPEN_RETRIES {
            // SAFETY: `owner` is either null or a window handle value validated by Win32.
            if unsafe { OpenClipboard(owner.as_raw()) } != 0 {
                return Ok(Self);
            }
            // SAFETY: Reads thread-local last error from `OpenClipboard`.
            last_err = unsafe { GetLastError() };
            if attempt + 1 < OPEN_RETRIES {
                thread::sleep(OPEN_RETRY_DELAY);
            }
        }
        Err(Win32Error::new("OpenClipboard", last_err))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: Constructed only after a successful `OpenClipboard`.
        unsafe {
            CloseClipboard();
        }
    }
}

struct GlobalLockGuard {
    handle: HGLOBAL,
    ptr: *mut core::ffi::c_void,
}

impl GlobalLockGuard {
    fn lock(handle: HGLOBAL) -> Option<Self> {
        if handle.is_null() {
            return None;
        }
        // SAFETY: Caller supplies a clipboard or `GMEM_MOVEABLE` global memory handle.
        let ptr = unsafe { GlobalLock(handle) };
        if ptr.is_null() {
            None
        } else {
            Some(Self { handle, ptr })
        }
    }
}

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        // SAFETY: Matches a successful `GlobalLock` on `self.handle`.
        unsafe {
            GlobalUnlock(self.handle);
        }
    }
}

/// Lists the format names currently advertised on the Windows clipboard without reading payloads.
#[must_use]
pub fn list_current_clipboard_formats(
    owner: WindowHandle,
    formats: RegisteredFormats,
) -> Vec<String> {
    let Ok(_guard) = ClipboardGuard::open(owner) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut fmt_id = 0u32;
    loop {
        // SAFETY: Clipboard is held open by `_guard`.
        fmt_id = unsafe { EnumClipboardFormats(fmt_id) };
        if fmt_id == 0 {
            break;
        }
        if let Some(name) = clipboard_format_name(fmt_id, formats)
            && !matches!(
                name.as_str(),
                FormatId::EXCLUDE_MONITOR
                    | FormatId::CAN_INCLUDE_HISTORY
                    | FormatId::DIPTYCH_IGNORE
                    | LEGACY_VIEWER_IGNORE
            )
            && !out.contains(&name)
        {
            out.push(name);
        }
    }
    out
}

pub fn read_clipboard_clip(
    owner: WindowHandle,
    formats: RegisteredFormats,
    captured_at_ms: i64,
    policy: &FormatPolicy,
) -> Result<Option<(RawClip, PrivacyFlags)>, Win32Error> {
    let _guard = ClipboardGuard::open(owner)?;
    let privacy = read_privacy_flags_locked(formats);
    if privacy.self_generated || privacy.exclude_from_monitor || privacy.history_disallowed {
        return Ok(None);
    }

    // SAFETY: Returns the current clipboard owner HWND (or null if unowned).
    let source_hwnd = WindowHandle::from_raw(unsafe { GetClipboardOwner() });
    let source_app = if source_hwnd.is_null() {
        None
    } else {
        process_name_for_hwnd(source_hwnd)
    };

    let mut raw_formats = Vec::new();
    let mut total_read = 0u64;
    let mut fmt_id = 0u32;
    loop {
        // SAFETY: Clipboard is held open by `_guard`.
        fmt_id = unsafe { EnumClipboardFormats(fmt_id) };
        if fmt_id == 0 {
            break;
        }
        let Some(name) = clipboard_format_name(fmt_id, formats) else {
            continue;
        };
        if !should_materialize(&name, policy) {
            continue;
        }
        // SAFETY: Clipboard is open and `fmt_id` was just enumerated.
        let handle = unsafe { GetClipboardData(fmt_id) } as HGLOBAL;
        if handle.is_null() {
            continue;
        }
        // SAFETY: `handle` is a valid global handle owned by the clipboard while held open.
        let size = unsafe { GlobalSize(handle) };
        if size == 0
            || size as u64 > policy.max_format_bytes
            || total_read.saturating_add(size as u64) > MAX_CLIP_TOTAL_BYTES
        {
            continue;
        }
        let Some(locked) = GlobalLockGuard::lock(handle) else {
            continue;
        };
        // SAFETY: `locked.ptr` is valid for at least `size` bytes while locked and clipboard is open.
        let bytes = unsafe { std::slice::from_raw_parts(locked.ptr.cast::<u8>(), size) }.to_vec();
        total_read = total_read.saturating_add(size as u64);
        raw_formats.push(RawFormat {
            format: FormatId::new(name),
            data: bytes,
        });
    }

    if raw_formats.is_empty() {
        return Ok(None);
    }

    Ok(Some((
        RawClip {
            formats: raw_formats,
            source_app,
            captured_at_ms,
        },
        privacy,
    )))
}

pub fn write_clipboard_formats(
    owner: WindowHandle,
    registered: RegisteredFormats,
    formats: &[(FormatId, Vec<u8>)],
) -> Result<(), Win32Error> {
    let _guard = ClipboardGuard::open(owner)?;
    // SAFETY: Clipboard is open with `_guard`.
    if unsafe { EmptyClipboard() } == 0 {
        return Err(Win32Error::new("EmptyClipboard", unsafe { GetLastError() }));
    }

    set_global_format(registered.diptych_ignore, &1u32.to_le_bytes())?;

    for (format, bytes) in formats {
        let Some(id) = resolve_write_format_id(format.as_str(), registered) else {
            continue;
        };
        set_global_format(id, bytes)?;
    }
    Ok(())
}

pub fn read_clipboard_text(owner: WindowHandle) -> Result<Option<String>, Win32Error> {
    let _guard = ClipboardGuard::open(owner)?;
    // SAFETY: Clipboard is held open by `_guard`.
    if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) } == 0 {
        return Ok(None);
    }
    // SAFETY: Format availability was just checked while clipboard is open.
    let handle = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) } as HGLOBAL;
    if handle.is_null() {
        return Ok(None);
    }
    // SAFETY: `handle` belongs to the open clipboard.
    let size = unsafe { GlobalSize(handle) }.min(MAX_SEARCH_PASTE_BYTES);
    if size < 2 {
        return Ok(None);
    }
    let Some(locked) = GlobalLockGuard::lock(handle) else {
        return Ok(None);
    };
    // SAFETY: `locked.ptr` is valid for at least `size` bytes while locked.
    let bytes = unsafe { std::slice::from_raw_parts(locked.ptr.cast::<u8>(), size) };
    let mut units = Vec::with_capacity(size / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let u = u16::from_le_bytes(*pair);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    Ok(Some(String::from_utf16_lossy(&units)))
}

pub fn write_clipboard_text(
    owner: WindowHandle,
    registered: RegisteredFormats,
    text: &str,
) -> Result<(), Win32Error> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    write_clipboard_formats(
        owner,
        registered,
        &[(FormatId::new(FormatId::UNICODE_TEXT), bytes)],
    )
}

pub fn flush_ole_clipboard() {
    // SAFETY: Flushes delayed-render OLE clipboard data to the OS during shutdown.
    unsafe {
        let _ = OleFlushClipboard();
    }
}

fn read_privacy_flags_locked(formats: RegisteredFormats) -> PrivacyFlags {
    // SAFETY: Clipboard is held open by the caller.
    let self_generated = unsafe { IsClipboardFormatAvailable(formats.diptych_ignore) } != 0;
    let exclude_from_monitor = unsafe { IsClipboardFormatAvailable(formats.exclude_monitor) } != 0
        || unsafe { IsClipboardFormatAvailable(formats.viewer_ignore) } != 0;
    let history_disallowed = if unsafe { IsClipboardFormatAvailable(formats.can_include_history) } != 0
    {
        read_u32_format_locked(formats.can_include_history) == Some(0)
    } else {
        false
    };

    PrivacyFlags {
        self_generated,
        exclude_from_monitor,
        history_disallowed,
    }
}

fn read_u32_format_locked(fmt_id: u32) -> Option<u32> {
    // SAFETY: Clipboard is held open by the caller.
    let handle = unsafe { GetClipboardData(fmt_id) } as HGLOBAL;
    if handle.is_null() {
        return None;
    }
    // SAFETY: Handle belongs to the open clipboard.
    if unsafe { GlobalSize(handle) } < 4 {
        return None;
    }
    let locked = GlobalLockGuard::lock(handle)?;
    // SAFETY: Verified size >= 4 and lock is held.
    let bytes = unsafe { std::slice::from_raw_parts(locked.ptr.cast::<u8>(), 4) };
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn clipboard_format_name(fmt_id: u32, registered: RegisteredFormats) -> Option<String> {
    if fmt_id == u32::from(CF_UNICODETEXT) {
        return Some(FormatId::UNICODE_TEXT.to_string());
    }
    if fmt_id == u32::from(CF_TEXT) {
        return Some(FormatId::ANSI_TEXT.to_string());
    }
    if fmt_id == u32::from(CF_OEMTEXT) {
        return Some(FormatId::OEM_TEXT.to_string());
    }
    if fmt_id == u32::from(CF_DIB) {
        return Some(FormatId::DIB.to_string());
    }
    if fmt_id == u32::from(CF_DIBV5) {
        return Some(FormatId::DIB_V5.to_string());
    }
    if fmt_id == u32::from(CF_HDROP) {
        return Some(FormatId::HDROP.to_string());
    }
    if fmt_id == registered.png {
        return Some(FormatId::PNG.to_string());
    }
    if fmt_id == registered.html {
        return Some(FormatId::HTML.to_string());
    }
    if fmt_id == registered.rtf {
        return Some(FormatId::RTF.to_string());
    }

    let mut buf = [0u16; 256];
    // SAFETY: `buf` is a writable UTF-16 slice with exact length passed.
    let len = unsafe { GetClipboardFormatNameW(fmt_id, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn should_materialize(name: &str, policy: &FormatPolicy) -> bool {
    if matches!(
        name,
        FormatId::UNICODE_TEXT
            | FormatId::ANSI_TEXT
            | FormatId::OEM_TEXT
            | FormatId::PNG
            | FormatId::DIB
            | FormatId::DIB_V5
            | FormatId::HTML
            | FormatId::RTF
            | FormatId::HDROP
    ) {
        return true;
    }
    policy
        .custom_format_allowlist
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(name))
}

pub fn resolve_write_format_id(name: &str, registered: RegisteredFormats) -> Option<u32> {
    match name {
        FormatId::UNICODE_TEXT => Some(u32::from(CF_UNICODETEXT)),
        FormatId::ANSI_TEXT => Some(u32::from(CF_TEXT)),
        FormatId::OEM_TEXT => Some(u32::from(CF_OEMTEXT)),
        FormatId::DIB => Some(u32::from(CF_DIB)),
        FormatId::DIB_V5 => Some(u32::from(CF_DIBV5)),
        FormatId::HDROP => Some(u32::from(CF_HDROP)),
        FormatId::PNG => Some(registered.png),
        FormatId::HTML => Some(registered.html),
        FormatId::RTF => Some(registered.rtf),
        other => register_format(other).ok(),
    }
}

fn set_global_format(fmt_id: u32, bytes: &[u8]) -> Result<(), Win32Error> {
    let size = bytes.len().max(1);
    // SAFETY: Allocates movable memory transferable to `SetClipboardData`.
    let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, size) };
    if handle.is_null() {
        return Err(Win32Error::new("GlobalAlloc", unsafe { GetLastError() }));
    }
    {
        let Some(locked) = GlobalLockGuard::lock(handle) else {
            // SAFETY: Ownership was not transferred to the clipboard.
            unsafe { GlobalFree(handle) };
            return Err(Win32Error::new("GlobalLock", unsafe { GetLastError() }));
        };
        if !bytes.is_empty() {
            // SAFETY: Destination has `bytes.len()` bytes allocated and locked.
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), locked.ptr.cast::<u8>(), bytes.len());
            }
        } else {
            // SAFETY: `size` is at least 1 byte when `bytes` is empty.
            unsafe {
                *locked.ptr.cast::<u8>() = 0;
            }
        }
    }
    // SAFETY: Clipboard is held open; on success Windows takes ownership of `handle`.
    let placed = unsafe { SetClipboardData(fmt_id, handle) };
    if placed.is_null() {
        let code = unsafe { GetLastError() };
        // SAFETY: Transfer failed, so we still own `handle` and must free it.
        unsafe { GlobalFree(handle) };
        return Err(Win32Error::new("SetClipboardData", code));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_standard_custom_formats() {
        let registered = RegisteredFormats::register().unwrap();
        assert!(registered.png != 0);
        assert!(registered.html != 0);
        assert!(registered.rtf != 0);
        assert!(registered.diptych_ignore != 0);
    }
}
