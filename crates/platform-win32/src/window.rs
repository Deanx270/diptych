use std::fmt;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, POINT,
    RECT,
};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RRF_RT_REG_DWORD,
};
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOD_ALT,
    MOD_CONTROL, MOD_SHIFT, MOD_WIN, MapVirtualKeyW, RegisterHotKey, SendInput, UnregisterHotKey,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_LARGE_ICON, NIIF_NOSOUND,
    NIIF_RESPECT_QUIET_TIME, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GWL_EXSTYLE, GetCursorPos, GetGUIThreadInfo, GetWindowLongPtrW,
    GetWindowThreadProcessId, HICON, LWA_ALPHA, RegisterWindowMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED,
};

use crate::error::Win32Error;
use crate::uia::uia_caret_point;

const DRIVE_FIXED: u32 = 3;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const THEME_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// `Send`/`Sync` wrapper around a Win32 `HWND` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowHandle(pub isize);

impl WindowHandle {
    pub const NULL: Self = Self(0);

    #[must_use]
    pub fn from_raw(hwnd: HWND) -> Self {
        Self(hwnd as isize)
    }

    #[must_use]
    pub fn as_raw(self) -> HWND {
        self.0 as HWND
    }

    #[must_use]
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

#[must_use]
pub fn to_wide_null(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}

#[must_use]
pub fn from_wide_null(buf: &[u16]) -> String {
    let len = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[derive(Debug)]
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Result<Option<Self>, Win32Error> {
        let wide = to_wide_null(name);
        // SAFETY: `wide` is NUL-terminated UTF-16 valid for the call duration.
        let handle = unsafe { CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(Win32Error::new("CreateMutexW", unsafe { GetLastError() }));
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: Close duplicate handle before returning `None`.
            unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        // SAFETY: Handle was returned by a successful `CreateMutexW`.
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

/// Returns `true` only when `path` resides on a fixed local drive (safe for SQLite `mmap`).
#[must_use]
pub fn is_local_fixed_drive(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let Some(root) = drive_root_from_path(&text) else {
        return false;
    };
    let wide = to_wide_null(&root);
    // SAFETY: `wide` is a NUL-terminated root path such as `C:\`.
    unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
}

fn drive_root_from_path(text: &str) -> Option<String> {
    let trimmed = text.strip_prefix(r"\\?\").unwrap_or(text);
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = bytes[0] as char;
        return Some(format!("{drive}:\\"));
    }
    None
}

#[must_use]
pub fn process_name_for_hwnd(hwnd: WindowHandle) -> Option<String> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: Caller provides a window handle value; Windows validates it and rejects stale handles.
    unsafe {
        GetWindowThreadProcessId(hwnd.as_raw(), &mut pid);
    }
    if pid == 0 {
        return None;
    }
    // SAFETY: Opens process with minimal read-only query rights.
    let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if proc_handle.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: Valid process handle and writable UTF-16 buffer with matching capacity.
    let ok = unsafe { QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut len) };
    // SAFETY: Always close the handle returned by `OpenProcess`.
    unsafe { CloseHandle(proc_handle) };
    if ok == 0 || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    Path::new(&full)
        .file_name()
        .and_then(|n| n.to_str())
        .map(ToOwned::to_owned)
}

#[must_use]
pub fn is_system_dark_mode() -> bool {
    let subkey = to_wide_null(THEME_SUBKEY);
    let value = to_wide_null("AppsUseLightTheme");
    let mut data = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: All pointers and buffer sizes match the DWORD output.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    if status != 0 {
        return true;
    }
    data == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PopupAnchorMode {
    #[default]
    Caret,
    Cursor,
    Center,
    Previous,
}

#[must_use]
pub fn caret_or_cursor_point() -> (i32, i32) {
    caret_point().unwrap_or_else(cursor_point)
}

fn caret_point() -> Option<(i32, i32)> {
    win32_caret_point().or_else(uia_caret_point)
}

fn win32_caret_point() -> Option<(i32, i32)> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is initialized accurately for `GUITHREADINFO`.
    if unsafe { GetGUIThreadInfo(0, &mut info) } != 0 && !info.hwndCaret.is_null() {
        let mut pt = POINT {
            x: info.rcCaret.left,
            y: info.rcCaret.bottom,
        };
        // SAFETY: `info.hwndCaret` is reported non-null by `GetGUIThreadInfo`.
        if unsafe { ClientToScreen(info.hwndCaret, &mut pt) } != 0 {
            return Some((pt.x, pt.y));
        }
    }
    None
}

fn cursor_point() -> (i32, i32) {
    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: Valid mutable `POINT`.
    unsafe {
        GetCursorPos(&mut cursor);
    }
    (cursor.x, cursor.y)
}

#[must_use]
pub fn position_popup_smart(width: i32, height: i32, mode: PopupAnchorMode) -> (i32, i32) {
    position_popup_with_previous(width, height, mode, None)
}

#[must_use]
pub fn position_popup_with_previous(
    width: i32,
    height: i32,
    mode: PopupAnchorMode,
    previous: Option<(i32, i32)>,
) -> (i32, i32) {
    if mode == PopupAnchorMode::Previous
        && let Some((px, py)) = previous
    {
        return clamp_window_to_monitor(px, py, width, height);
    }
    let anchor = match mode {
        PopupAnchorMode::Caret => caret_point().unwrap_or_else(cursor_point),
        PopupAnchorMode::Cursor | PopupAnchorMode::Center | PopupAnchorMode::Previous => {
            cursor_point()
        }
    };
    let work = monitor_work_area(anchor.0, anchor.1);
    match mode {
        PopupAnchorMode::Center => optical_center_in_work_area(width, height, work),
        PopupAnchorMode::Caret | PopupAnchorMode::Cursor | PopupAnchorMode::Previous => {
            position_popup_near_anchor(anchor.0, anchor.1, width, height, work)
        }
    }
}

fn monitor_work_area(x: i32, y: i32) -> RECT {
    let pt = POINT { x, y };
    // SAFETY: Pure query returning the nearest monitor handle.
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` matches `MONITORINFO` size.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
    }
    info.rcWork
}

fn position_popup_near_anchor(
    anchor_x: i32,
    anchor_y: i32,
    width: i32,
    height: i32,
    work: RECT,
) -> (i32, i32) {
    const GAP: i32 = 6;
    let x = if anchor_x + GAP + width <= work.right {
        anchor_x + GAP
    } else {
        anchor_x - width - GAP
    };
    let y = if anchor_y + GAP + height <= work.bottom {
        anchor_y + GAP
    } else {
        anchor_y - height - GAP
    };
    clamp_against_work_area(x, y, width, height, work)
}

fn optical_center_in_work_area(width: i32, height: i32, work: RECT) -> (i32, i32) {
    let work_w = (work.right - work.left).max(width);
    let work_h = (work.bottom - work.top).max(height);
    let x = work.left + (work_w - width) / 2;
    let y = work.top + ((work_h - height) as f32 * 0.38).round() as i32;
    clamp_against_work_area(x, y, width, height, work)
}

#[must_use]
pub fn clamp_window_to_monitor(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
    clamp_against_work_area(x, y, width, height, monitor_work_area(x, y))
}

fn clamp_against_work_area(x: i32, y: i32, width: i32, height: i32, work: RECT) -> (i32, i32) {
    let max_x = (work.right - width).max(work.left);
    let max_y = (work.bottom - height).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

pub fn register_global_hotkey(
    hwnd: WindowHandle,
    id: i32,
    modifiers: u32,
    vk: u32,
) -> Result<(), Win32Error> {
    // SAFETY: `hwnd.as_raw()` is either null (thread queue) or a window handle validated by Win32.
    if unsafe { RegisterHotKey(hwnd.as_raw(), id, modifiers, vk) } == 0 {
        return Err(Win32Error::new("RegisterHotKey", unsafe { GetLastError() }));
    }
    Ok(())
}

pub fn unregister_global_hotkey(hwnd: WindowHandle, id: i32) {
    // SAFETY: Unregisters hotkey if present; harmless if already removed.
    unsafe {
        UnregisterHotKey(hwnd.as_raw(), id);
    }
}

pub fn add_clipboard_listener(hwnd: WindowHandle) -> Result<(), Win32Error> {
    // SAFETY: Registers `hwnd` to receive `WM_CLIPBOARDUPDATE`.
    if unsafe { AddClipboardFormatListener(hwnd.as_raw()) } == 0 {
        return Err(Win32Error::new("AddClipboardFormatListener", unsafe {
            GetLastError()
        }));
    }
    Ok(())
}

pub fn remove_clipboard_listener(hwnd: WindowHandle) {
    // SAFETY: Unregisters `hwnd` if previously registered.
    unsafe {
        RemoveClipboardFormatListener(hwnd.as_raw());
    }
}

/// Applies layered window opacity (`60..=100` percent) to `hwnd` without extra GPU surfaces.
pub fn set_window_opacity(hwnd: WindowHandle, opacity_pct: u8) {
    let clamped = opacity_pct.clamp(60, 100);
    // SAFETY: Standard extended-style update on an owned window handle.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd.as_raw(), GWL_EXSTYLE);
        if clamped >= 100 {
            if (ex & WS_EX_LAYERED as isize) != 0 {
                SetWindowLongPtrW(hwnd.as_raw(), GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            }
        } else {
            if (ex & WS_EX_LAYERED as isize) == 0 {
                SetWindowLongPtrW(hwnd.as_raw(), GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            }
            let alpha = ((u32::from(clamped) * 255) / 100).min(255) as u8;
            SetLayeredWindowAttributes(hwnd.as_raw(), 0, alpha, LWA_ALPHA);
        }
    }
}

/// Attaches the parent process's console when a GUI-subsystem binary is invoked with CLI flags.
pub fn attach_parent_console() {
    // SAFETY: Only attaches when stdout is absent so redirected pipes (`> file`) keep their handles.
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out == INVALID_HANDLE_VALUE {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Hints Windows to move cold unreferenced pages out of the working set when UI hides.
pub fn trim_working_set() {
    // SAFETY: `SetProcessWorkingSetSizeEx(-1, -1, 0)` is the documented Win32 working-set trim call.
    unsafe {
        SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
    }
}

/// Registers the shell broadcast sent when `explorer.exe` restarts so tray icons can recover.
#[must_use]
pub fn register_taskbar_created_msg() -> u32 {
    let wide = to_wide_null("TaskbarCreated");
    // SAFETY: Static NUL-terminated string valid for the call duration.
    unsafe { RegisterWindowMessageW(wide.as_ptr()) }
}

pub fn restore_foreground(hwnd: WindowHandle) -> bool {
    if hwnd.is_null() {
        return false;
    }
    // SAFETY: Attempts to restore focus to the saved target window; Win32 validates the handle.
    unsafe { SetForegroundWindow(hwnd.as_raw()) != 0 }
}

pub fn send_ctrl_v() -> Result<(), Win32Error> {
    send_key_combo(MOD_CONTROL, VK_V)
}

pub fn send_key_combo(modifiers: u32, vk: u16) -> Result<(), Win32Error> {
    let key = |code: u16, flags: u32| {
        // SAFETY: Pure key-code translation table lookup.
        let scan = unsafe { MapVirtualKeyW(u32::from(code), MAPVK_VK_TO_VSC) } as u16;
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: code,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    };

    let mut mods = Vec::with_capacity(4);
    if modifiers & MOD_CONTROL != 0 {
        mods.push(VK_CONTROL);
    }
    if modifiers & MOD_SHIFT != 0 {
        mods.push(VK_SHIFT);
    }
    if modifiers & MOD_ALT != 0 {
        mods.push(VK_MENU);
    }
    if modifiers & MOD_WIN != 0 {
        mods.push(VK_LWIN);
    }

    let mut events = Vec::with_capacity(mods.len() * 2 + 2);
    for &m in &mods {
        events.push(key(m, 0));
    }
    events.push(key(vk, 0));
    events.push(key(vk, KEYEVENTF_KEYUP));
    for &m in mods.iter().rev() {
        events.push(key(m, KEYEVENTF_KEYUP));
    }

    // SAFETY: `events` is a contiguous initialized array of `INPUT` structs.
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent != events.len() as u32 {
        return Err(Win32Error::new("SendInput", unsafe { GetLastError() }));
    }
    Ok(())
}

/// Configures per-user logon startup via Task Scheduler (`PT0S` delay) to bypass
/// Explorer's throttled `HKCU\...\Run` queue, and always clears any legacy Run entry.
pub fn set_autostart(enabled: bool, value_name: &str, exe_path: &Path) -> Result<(), Win32Error> {
    if value_name.is_empty()
        || value_name.contains(['\\', '/', ':', '"', '\0'])
    {
        return Err(Win32Error::new("TaskSchedulerAutostart", 87));
    }

    let _ = remove_legacy_run_autostart(value_name);

    if enabled {
        let user = current_user_id();
        let xml = build_autostart_task_xml(&user, value_name, exe_path);
        let tmp_path = std::env::temp_dir().join(format!(
            "diptych-autostart-{}.xml",
            std::process::id()
        ));
        let mut utf16_bytes = Vec::with_capacity(2 + xml.len() * 2);
        utf16_bytes.extend_from_slice(&[0xFF, 0xFE]);
        for unit in xml.encode_utf16() {
            utf16_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&tmp_path, &utf16_bytes)
            .map_err(|e| Win32Error::new("WriteAutostartXml", e.raw_os_error().unwrap_or(1) as u32))?;
        let status = Command::new("schtasks.exe")
            .args(["/Create", "/TN", value_name, "/XML"])
            .arg(&tmp_path)
            .arg("/F")
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let _ = fs::remove_file(&tmp_path);
        let out = status.map_err(|e| {
            Win32Error::new("schtasks(/Create)", e.raw_os_error().unwrap_or(1) as u32)
        })?;
        if !out.status.success() {
            return Err(Win32Error::new(
                "schtasks(/Create)",
                out.status.code().unwrap_or(1) as u32,
            ));
        }
        Ok(())
    } else {
        let out = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", value_name, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| {
                Win32Error::new("schtasks(/Delete)", e.raw_os_error().unwrap_or(1) as u32)
            })?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
            // `schtasks /Delete` exits 1 when the task does not exist.
            if !stderr.contains("cannot find") {
                return Err(Win32Error::new(
                    "schtasks(/Delete)",
                    out.status.code().unwrap_or(1) as u32,
                ));
            }
        }
        Ok(())
    }
}

fn remove_legacy_run_autostart(value_name: &str) -> Result<(), Win32Error> {
    let subkey = to_wide_null(RUN_SUBKEY);
    let mut hkey = ptr::null_mut();
    // SAFETY: Opens HKCU Run key with `KEY_SET_VALUE` only.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != 0 {
        return Err(Win32Error::new("RegOpenKeyExW", status));
    }
    let name = to_wide_null(value_name);
    // SAFETY: Deletes named Run entry if present.
    let op_status = unsafe { RegDeleteValueW(hkey, name.as_ptr()) };
    // SAFETY: Always closes the opened registry handle.
    unsafe { RegCloseKey(hkey) };
    if op_status != 0 && op_status != 2 {
        return Err(Win32Error::new("RegDeleteValueW", op_status));
    }
    Ok(())
}

fn current_user_id() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    if !domain.is_empty() && !user.is_empty() {
        format!("{domain}\\{user}")
    } else {
        user
    }
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn build_autostart_task_xml(user_id: &str, name: &str, exe_path: &Path) -> String {
    let u = xml_escape(user_id);
    let desc = xml_escape(&format!("{name} clipboard manager logon startup"));
    let cmd = xml_escape(&exe_path.display().to_string());
    let wd = exe_path
        .parent()
        .map(|p| xml_escape(&p.display().to_string()))
        .unwrap_or_default();
    let wd_tag = if wd.is_empty() {
        String::new()
    } else {
        format!("\n      <WorkingDirectory>{wd}</WorkingDirectory>")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
  <RegistrationInfo>\n\
    <Author>{u}</Author>\n\
    <Description>{desc}</Description>\n\
  </RegistrationInfo>\n\
  <Triggers>\n\
    <LogonTrigger>\n\
      <Enabled>true</Enabled>\n\
      <UserId>{u}</UserId>\n\
      <Delay>PT0S</Delay>\n\
    </LogonTrigger>\n\
  </Triggers>\n\
  <Principals>\n\
    <Principal id=\"Author\">\n\
      <UserId>{u}</UserId>\n\
      <LogonType>InteractiveToken</LogonType>\n\
      <RunLevel>LeastPrivilege</RunLevel>\n\
    </Principal>\n\
  </Principals>\n\
  <Settings>\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
    <AllowHardTerminate>true</AllowHardTerminate>\n\
    <StartWhenAvailable>true</StartWhenAvailable>\n\
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\n\
    <AllowStartOnDemand>true</AllowStartOnDemand>\n\
    <Enabled>true</Enabled>\n\
    <Hidden>false</Hidden>\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
    <Priority>5</Priority>\n\
  </Settings>\n\
  <Actions Context=\"Author\">\n\
    <Exec>\n\
      <Command>{cmd}</Command>{wd_tag}\n\
    </Exec>\n\
  </Actions>\n\
</Task>"
    )
}

pub const TRAY_BALLOON_CLICK: u32 = NIN_BALLOONUSERCLICK;

pub struct TrayIcon {
    data: NOTIFYICONDATAW,
    added: bool,
}

impl fmt::Debug for TrayIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrayIcon")
            .field("id", &self.data.uID)
            .field("added", &self.added)
            .finish()
    }
}

impl TrayIcon {
    pub fn add(
        hwnd: WindowHandle,
        id: u32,
        callback_message: u32,
        icon: HICON,
        tooltip: &str,
    ) -> Result<Self, Win32Error> {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd.as_raw(),
            uID: id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: callback_message,
            hIcon: icon,
            ..Default::default()
        };
        write_wide_fixed(&mut data.szTip, tooltip);
        // SAFETY: `data` is fully initialized with accurate `cbSize`.
        if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
            return Err(Win32Error::new("Shell_NotifyIconW(NIM_ADD)", unsafe {
                GetLastError()
            }));
        }
        Ok(Self { data, added: true })
    }

    pub fn set_tooltip(&mut self, tooltip: &str) -> Result<(), Win32Error> {
        self.data.uFlags = NIF_TIP;
        write_wide_fixed(&mut self.data.szTip, tooltip);
        // SAFETY: `self.data` remains valid while tray icon is registered.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) } == 0 {
            return Err(Win32Error::new("Shell_NotifyIconW(NIM_MODIFY)", unsafe {
                GetLastError()
            }));
        }
        Ok(())
    }

    pub fn show_balloon(
        &mut self,
        title: &str,
        body: &str,
        icon: Option<HICON>,
    ) -> Result<(), Win32Error> {
        self.data.uFlags = NIF_INFO;
        write_wide_fixed(&mut self.data.szInfoTitle, title);
        write_wide_fixed(&mut self.data.szInfo, body);
        let quiet = NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        if let Some(hicon) = icon {
            // `LoadIconW` returns `SM_CXICON` (large); omitting `NIIF_LARGE_ICON` fails on Win11 with error 1462.
            self.data.hBalloonIcon = hicon;
            self.data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | quiet;
            // SAFETY: `self.data` remains valid while tray icon is registered.
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) } != 0 {
                return Ok(());
            }
        }
        self.data.hBalloonIcon = ptr::null_mut();
        self.data.dwInfoFlags = NIIF_INFO | quiet;
        // SAFETY: `self.data` remains valid while tray icon is registered.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data) } == 0 {
            return Err(Win32Error::new("Shell_NotifyIconW(NIF_INFO)", unsafe {
                GetLastError()
            }));
        }
        Ok(())
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            // SAFETY: Removes the previously added notification icon.
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            self.added = false;
        }
    }
}

fn write_wide_fixed<const N: usize>(dst: &mut [u16; N], text: &str) {
    dst.fill(0);
    if N == 0 {
        return;
    }
    let mut i = 0;
    let mut buf = [0u16; 2];
    for ch in text.chars() {
        let encoded = ch.encode_utf16(&mut buf);
        if i + encoded.len() >= N {
            break;
        }
        dst[i..i + encoded.len()].copy_from_slice(encoded);
        i += encoded.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_string_round_trips() {
        let wide = to_wide_null("Diptych 🦀");
        assert_eq!(wide.last(), Some(&0));
        assert_eq!(from_wide_null(&wide), "Diptych 🦀");
    }

    #[test]
    fn drive_root_parser_and_fixed_drive_check_work() {
        assert_eq!(drive_root_from_path(r"E:\Docs\diptych.db").as_deref(), Some(r"E:\"));
        assert_eq!(drive_root_from_path(r"\\server\share\diptych.db"), None);
        assert!(is_local_fixed_drive(Path::new(env!("CARGO_MANIFEST_DIR"))));
        assert!(!is_local_fixed_drive(Path::new(r"\\server\share\diptych.db")));
    }

    #[test]
    fn clamps_popup_inside_monitor_work_area() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(clamp_against_work_area(-50, -10, 600, 400, work), (0, 0));
        assert_eq!(clamp_against_work_area(1800, 900, 600, 400, work), (1320, 640));
        let (x, y) = clamp_window_to_monitor(99_999, 99_999, 400, 300);
        assert!(x < 99_999 && y < 99_999);
    }

    #[test]
    fn flips_popup_away_from_edges_and_centers_optically() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert_eq!(position_popup_near_anchor(100, 100, 376, 368, work), (106, 106));
        assert_eq!(
            position_popup_near_anchor(1850, 990, 376, 368, work),
            (1468, 616)
        );
        let (cx, cy) = optical_center_in_work_area(376, 368, work);
        assert_eq!(cx, (1920 - 376) / 2);
        assert!(cy < (1040 - 368) / 2);
    }

    #[test]
    fn reads_system_theme_without_error() {
        let _ = is_system_dark_mode();
    }

    #[test]
    fn write_wide_fixed_preserves_surrogate_pairs_and_null_terminator() {
        let mut buf = [0xFFFFu16; 4];
        write_wide_fixed(&mut buf, "a🦀b");
        assert_eq!(buf, [u16::from(b'a'), 0xD83E, 0xDD80, 0]);
        let mut small = [0xFFFFu16; 3];
        write_wide_fixed(&mut small, "a🦀b");
        assert_eq!(small, [u16::from(b'a'), 0, 0]);
    }

    #[test]
    fn autostart_task_xml_escapes_paths_and_sets_no_delay_limits() {
        let xml = build_autostart_task_xml(
            r"PC\A&B",
            "Diptych",
            Path::new(r"C:\Program Files\D&T\diptych.exe"),
        );
        assert!(xml.contains("<UserId>PC\\A&amp;B</UserId>"));
        assert!(xml.contains("<Command>C:\\Program Files\\D&amp;T\\diptych.exe</Command>"));
        assert!(xml.contains("<WorkingDirectory>C:\\Program Files\\D&amp;T</WorkingDirectory>"));
        assert!(xml.contains("<Delay>PT0S</Delay>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
    }
}
