use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows_core::PCWSTR;

use crate::window::{WindowHandle, to_wide_null};

/// Opens a native Windows file-open dialog and returns the selected path, or `None` if cancelled.
///
/// Requires `OleGuard::init()` (STA COM) on the calling thread.
#[must_use]
pub fn pick_open_file(
    owner: WindowHandle,
    title: &str,
    initial_dir: Option<&Path>,
    filter_name: &str,
    filter_spec: &str,
) -> Option<PathBuf> {
    let title_w = to_wide_null(title);
    let fname_w = to_wide_null(filter_name);
    let fspec_w = to_wide_null(filter_spec);
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(fname_w.as_ptr()),
        pszSpec: PCWSTR(fspec_w.as_ptr()),
    }];

    // SAFETY: STA COM dialog created, configured, shown modally, and released before returning.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM);
        let _ = dialog.SetTitle(PCWSTR(title_w.as_ptr()));
        let _ = dialog.SetFileTypes(&filters);
        if let Some(dir) = initial_dir
            && dir.is_dir()
        {
            let dir_w = to_wide_null(&dir.to_string_lossy());
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(dir_w.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(Some(HWND(owner.as_raw()))).ok()?;
        let result = dialog.GetResult().ok()?;
        let raw_path = result.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path_str = raw_path.to_string().ok();
        CoTaskMemFree(Some(raw_path.0.cast()));
        path_str.map(PathBuf::from)
    }
}

/// Opens a native Windows folder picker and returns the chosen directory, or `None` if cancelled.
///
/// Requires `OleGuard::init()` (STA COM) on the calling thread.
#[must_use]
pub fn pick_folder(
    owner: WindowHandle,
    title: &str,
    initial_dir: Option<&Path>,
) -> Option<PathBuf> {
    let title_w = to_wide_null(title);
    // SAFETY: STA COM dialog created, configured for folders, shown modally, and released before returning.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        let _ = dialog.SetTitle(PCWSTR(title_w.as_ptr()));
        if let Some(dir) = initial_dir
            && dir.is_dir()
        {
            let dir_w = to_wide_null(&dir.to_string_lossy());
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(dir_w.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&item);
            }
        }
        dialog.Show(Some(HWND(owner.as_raw()))).ok()?;
        let result = dialog.GetResult().ok()?;
        let raw_path = result.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path_str = raw_path.to_string().ok();
        CoTaskMemFree(Some(raw_path.0.cast()));
        path_str.map(PathBuf::from)
    }
}
