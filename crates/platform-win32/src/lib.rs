//! Isolated Win32 and COM integration boundary for Diptych.

pub mod clipboard;
pub mod dialog;
pub mod drag;
pub mod error;
pub mod hotkey;
pub mod shell_thumb;
pub mod shortcut;
mod uia;
pub mod window;

pub use clipboard::{
    RegisteredFormats, flush_ole_clipboard, list_current_clipboard_formats, read_clipboard_clip,
    read_clipboard_text, register_format, resolve_write_format_id, write_clipboard_formats,
    write_clipboard_text,
};
pub use dialog::{pick_folder, pick_open_file};
pub use drag::{
    OleGuard, accept_file_drops, build_hdrop_bytes, drag_threshold, extract_dropped_files,
    start_ole_drag,
};
pub use error::Win32Error;
pub use hotkey::{
    HotkeySpec, format_hotkey, format_modifier_prefix, parse_global_hotkey, parse_key_combo,
};
pub use shell_thumb::shell_thumbnail_bgra;
pub use shortcut::{has_start_menu_shortcut, set_start_menu_shortcut, start_menu_shortcut_path};
pub use window::{
    PopupAnchorMode, SingleInstanceGuard, TRAY_BALLOON_CLICK, TrayIcon, WindowHandle,
    add_clipboard_listener,
    attach_parent_console, caret_or_cursor_point, clamp_window_to_monitor, from_wide_null,
    is_local_fixed_drive,
    is_system_dark_mode, position_popup_smart, position_popup_with_previous, process_name_for_hwnd,
    register_global_hotkey, register_taskbar_created_msg, remove_clipboard_listener,
    restore_foreground, send_ctrl_v, send_key_combo, set_autostart, set_window_opacity,
    to_wide_null, trim_working_set, unregister_global_hotkey,
};
