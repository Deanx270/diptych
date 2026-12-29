use std::mem::ManuallyDrop;
use std::ptr;

use windows::Win32::Foundation::{
    DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
    DV_E_DVASPECT, DV_E_FORMATETC, DV_E_TYMED, E_INVALIDARG, E_NOTIMPL, GlobalFree, HGLOBAL, HWND,
    OLE_E_ADVISENOTSUPPORTED, S_OK,
};
use windows::Win32::System::Com::{
    DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject, IDataObject_Impl,
    IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize,
    OleUninitialize,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, HDROP, SHCreateStdEnumFmtEtc,
};
use windows::core::{BOOL, HRESULT, Ref, Result as WinResult, implement};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXDRAG, SM_CYDRAG};

use crate::error::Win32Error;
use crate::window::WindowHandle;

#[derive(Debug)]
pub struct OleGuard;

impl OleGuard {
    #[must_use]
    pub fn init() -> Option<Self> {
        // SAFETY: Initializes OLE STA on the calling UI thread; matched by `OleUninitialize` on drop.
        unsafe { OleInitialize(None).ok().map(|()| Self) }
    }
}

impl Drop for OleGuard {
    fn drop(&mut self) {
        // SAFETY: Only constructed after a succeeding `OleInitialize` (`S_OK` or `S_FALSE`).
        unsafe {
            OleUninitialize();
        }
    }
}

/// Returns the system drag-start threshold in pixels (minimum 4 px per axis).
#[must_use]
pub fn drag_threshold() -> (f32, f32) {
    // SAFETY: Pure metric queries requiring no handle or synchronization.
    let cx = unsafe { GetSystemMetrics(SM_CXDRAG) };
    let cy = unsafe { GetSystemMetrics(SM_CYDRAG) };
    (cx.max(4) as f32, cy.max(4) as f32)
}

/// Encodes absolute file paths as a Win32 UTF-16 `CF_HDROP` (`DROPFILES`) payload.
#[must_use]
pub fn build_hdrop_bytes(paths: &[String]) -> Vec<u8> {
    let valid: Vec<&str> = paths
        .iter()
        .map(String::as_str)
        .filter(|p| !p.is_empty())
        .collect();
    if valid.is_empty() {
        return Vec::new();
    }

    let utf16_units: usize = valid.iter().map(|p| p.encode_utf16().count() + 1).sum::<usize>() + 1;
    let mut out = Vec::with_capacity(20 + utf16_units * 2);
    // DROPFILES header: pFiles=20, pt=(0,0), fNC=0, fWide=1 (UTF-16LE).
    out.extend_from_slice(&20u32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&1i32.to_le_bytes());
    for path in valid {
        for unit in path.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[implement(IDataObject)]
struct ClipDataObject {
    formats: Vec<(u16, Vec<u8>)>,
}

impl ClipDataObject {
    fn new(formats: Vec<(u16, Vec<u8>)>) -> Self {
        Self { formats }
    }

    fn match_format(&self, fmt: &FORMATETC) -> Result<&[u8], HRESULT> {
        if fmt.dwAspect != DVASPECT_CONTENT.0 {
            return Err(DV_E_DVASPECT);
        }
        if (fmt.tymed & (TYMED_HGLOBAL.0 as u32)) == 0 {
            return Err(DV_E_TYMED);
        }
        if fmt.lindex != -1 {
            return Err(DV_E_FORMATETC);
        }
        self.formats
            .iter()
            .find(|(cf, _)| *cf == fmt.cfFormat)
            .map(|(_, bytes)| bytes.as_slice())
            .ok_or(DV_E_FORMATETC)
    }

    fn format_etcs(&self) -> Vec<FORMATETC> {
        self.formats
            .iter()
            .map(|(cf, _)| FORMATETC {
                cfFormat: *cf,
                ptd: ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            })
            .collect()
    }
}

fn alloc_hglobal_copy(bytes: &[u8]) -> WinResult<HGLOBAL> {
    let size = bytes.len().max(1);
    // SAFETY: Allocates movable OLE memory transferred to the drop target on success.
    let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, size)? };
    // SAFETY: Locks freshly allocated `handle` to write payload bytes.
    let dst = unsafe { GlobalLock(handle) };
    if dst.is_null() {
        // SAFETY: `handle` is still owned by us and must be freed on failure.
        unsafe {
            let _ = GlobalFree(Some(handle));
        }
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: Destination has `size >= bytes.len().max(1)` allocated and locked.
    unsafe {
        if bytes.is_empty() {
            *dst.cast::<u8>() = 0;
        } else {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
        }
        let _ = GlobalUnlock(handle);
    }
    Ok(handle)
}

impl IDataObject_Impl for ClipDataObject_Impl {
    fn GetData(&self, pformatetcin: *const FORMATETC) -> WinResult<STGMEDIUM> {
        if pformatetcin.is_null() {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: Non-null pointer validated above per COM contract.
        let fmt = unsafe { &*pformatetcin };
        let bytes = self.match_format(fmt).map_err(windows::core::Error::from)?;
        let handle = alloc_hglobal_copy(bytes)?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: handle },
            pUnkForRelease: ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(&self, _pformatetc: *const FORMATETC, _pmedium: *mut STGMEDIUM) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
        if pformatetc.is_null() {
            return E_INVALIDARG;
        }
        // SAFETY: Non-null pointer validated above per COM contract.
        let fmt = unsafe { &*pformatetc };
        match self.match_format(fmt) {
            Ok(_) => S_OK,
            Err(hr) => hr,
        }
    }

    fn GetCanonicalFormatEtc(
        &self,
        _pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> HRESULT {
        if !pformatetcout.is_null() {
            // SAFETY: Caller supplied writable output `FORMATETC` pointer.
            unsafe {
                (*pformatetcout).ptd = ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> WinResult<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> WinResult<IEnumFORMATETC> {
        if dwdirection != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        let fmts = self.format_etcs();
        // SAFETY: `fmts` is valid for the duration of the call; shell clones the array internally.
        unsafe { SHCreateStdEnumFmtEtc(&fmts) }
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: Ref<IAdviseSink>,
    ) -> WinResult<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _dwconnection: u32) -> WinResult<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> WinResult<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

#[implement(IDropSource)]
struct ClipDropSource;

impl IDropSource_Impl for ClipDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> HRESULT {
        if fescapepressed.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Enables `WM_DROPFILES` acceptance on `hwnd` so Explorer files can be dropped in.
pub fn accept_file_drops(hwnd: WindowHandle) {
    // SAFETY: Registers an owned window handle to accept Shell file drops.
    unsafe {
        DragAcceptFiles(HWND(hwnd.as_raw()), true);
    }
}

struct DropFinishGuard(HDROP);

impl Drop for DropFinishGuard {
    fn drop(&mut self) {
        // SAFETY: Matches the `HDROP` handle delivered via `WM_DROPFILES`.
        unsafe {
            DragFinish(self.0);
        }
    }
}

/// Extracts all dropped file paths from a `WM_DROPFILES` `wParam` handle and calls `DragFinish`.
#[must_use]
pub fn extract_dropped_files(hdrop_raw: *mut core::ffi::c_void) -> Vec<String> {
    if hdrop_raw.is_null() {
        return Vec::new();
    }
    let hdrop = HDROP(hdrop_raw);
    let _guard = DropFinishGuard(hdrop);
    // SAFETY: Valid `HDROP` handle guaranteed until `_guard` drops.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut out = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, idx, None) } as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        let written = unsafe { DragQueryFileW(hdrop, idx, Some(&mut buf)) } as usize;
        if written > 0 {
            out.push(String::from_utf16_lossy(&buf[..written]));
        }
    }
    out
}

/// Runs a modal OLE drag-and-drop operation offering `formats` as `DROPEFFECT_COPY`.
///
/// Requires `OleGuard::init()` on the calling STA thread. Returns `Ok(true)` when dropped.
pub fn start_ole_drag(formats: Vec<(u16, Vec<u8>)>) -> Result<bool, Win32Error> {
    if formats.is_empty() {
        return Ok(false);
    }
    let data_obj: IDataObject = ClipDataObject::new(formats).into();
    let drop_src: IDropSource = ClipDropSource.into();
    let mut effect = DROPEFFECT(0);
    // SAFETY: Valid COM interfaces created above; runs nested OLE drag loop on STA thread.
    let hr = unsafe { DoDragDrop(&data_obj, &drop_src, DROPEFFECT_COPY, &mut effect) };
    if hr.is_err() {
        return Err(Win32Error::new("DoDragDrop", hr.0 as u32));
    }
    Ok(hr == DRAGDROP_S_DROP && effect.0 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_dropfiles_utf16_double_null() {
        let bytes = build_hdrop_bytes(&["C:\\a.png".to_string(), "D:\\b.txt".to_string()]);
        assert!(bytes.len() > 20);
        assert_eq!(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]), 20);
        assert_eq!(u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]), 1);
        let units: Vec<u16> = bytes[20..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let expected: Vec<u16> = "C:\\a.png\0D:\\b.txt\0\0".encode_utf16().collect();
        assert_eq!(units, expected);
    }

    #[test]
    fn empty_hdrop_paths_yields_empty_bytes() {
        assert!(build_hdrop_bytes(&[]).is_empty());
        assert!(build_hdrop_bytes(&["".to_string()]).is_empty());
    }
}
