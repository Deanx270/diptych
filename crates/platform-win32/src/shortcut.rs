use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows_core::{Interface, PCWSTR};

use crate::error::Win32Error;
use crate::window::to_wide_null;

/// Returns `%APPDATA%\Microsoft\Windows\Start Menu\Programs\<name>.lnk`.
///
/// Rejects empty names or names containing path separators / traversal tokens.
#[must_use]
pub fn start_menu_shortcut_path(name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains(['\\', '/', ':', '*'])
        || trimmed.contains("..")
    {
        return None;
    }
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join(format!("{trimmed}.lnk")),
    )
}

#[must_use]
pub fn has_start_menu_shortcut(name: &str) -> bool {
    start_menu_shortcut_path(name).is_some_and(|p| p.is_file())
}

/// Creates or removes a per-user Start Menu shortcut via `IShellLinkW` + `IPersistFile`.
///
/// Requires `OleGuard::init()` (STA COM) on the calling thread when `enable` is `true`.
pub fn set_start_menu_shortcut(
    enable: bool,
    name: &str,
    exe_path: &Path,
    description: &str,
) -> Result<(), Win32Error> {
    let path = start_menu_shortcut_path(name).ok_or_else(|| Win32Error::new("StartMenuPath", 0))?;
    if !enable {
        match std::fs::remove_file(&path) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => {
                return Err(Win32Error::new(
                    "RemoveStartMenuShortcut",
                    err.raw_os_error().unwrap_or(0) as u32,
                ));
            }
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            Win32Error::new("CreateStartMenuDir", err.raw_os_error().unwrap_or(0) as u32)
        })?;
    }

    let exe_w = to_wide_null(&exe_path.to_string_lossy());
    let work_w = exe_path
        .parent()
        .map(|p| to_wide_null(&p.to_string_lossy()))
        .unwrap_or_else(|| to_wide_null(""));
    let desc_w = to_wide_null(description);
    let lnk_w = to_wide_null(&path.to_string_lossy());

    // SAFETY: STA COM `ShellLink` created, configured with NUL-terminated UTF-16 paths, saved, and released.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Win32Error::new("CoCreateShellLink", e.code().0 as u32))?;
        link.SetPath(PCWSTR(exe_w.as_ptr()))
            .map_err(|e| Win32Error::new("SetPath", e.code().0 as u32))?;
        if work_w.len() > 1 {
            let _ = link.SetWorkingDirectory(PCWSTR(work_w.as_ptr()));
        }
        let _ = link.SetIconLocation(PCWSTR(exe_w.as_ptr()), 0);
        let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));
        let persist: IPersistFile = link
            .cast()
            .map_err(|e| Win32Error::new("CastIPersistFile", e.code().0 as u32))?;
        persist
            .Save(PCWSTR(lnk_w.as_ptr()), true)
            .map_err(|e| Win32Error::new("SaveShortcut", e.code().0 as u32))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_menu_shortcut_path_validates_name() {
        assert!(start_menu_shortcut_path("").is_none());
        assert!(start_menu_shortcut_path("../evil").is_none());
        assert!(start_menu_shortcut_path("a\\b").is_none());
        assert!(start_menu_shortcut_path("a/b").is_none());
        if let Some(p) = start_menu_shortcut_path("Diptych") {
            assert!(p.ends_with(r"Microsoft\Windows\Start Menu\Programs\Diptych.lnk"));
        }
    }
}
