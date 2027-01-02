#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod config;
mod worker;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::ptr;
use std::sync::mpsc;
use std::time::Duration;

use diptych_core::{
    ClipId, ClipSummary, FormatId, GroupId, PrivacyFlags, RawClip, RawFormat, SearchIndex,
    SearchMode, TextTransform, UndoQueue, format_bytes,
};
use diptych_platform_win32::{
    HotkeySpec, OleGuard, PopupAnchorMode, RegisteredFormats, SingleInstanceGuard,
    TRAY_BALLOON_CLICK, TrayIcon,
    WindowHandle, accept_file_drops, add_clipboard_listener, attach_parent_console,
    build_hdrop_bytes,
    clamp_window_to_monitor, drag_threshold, extract_dropped_files, flush_ole_clipboard,
    format_hotkey, format_modifier_prefix, has_start_menu_shortcut, is_system_dark_mode,
    list_current_clipboard_formats, parse_global_hotkey, parse_key_combo, pick_folder,
    pick_open_file, position_popup_with_previous, process_name_for_hwnd, read_clipboard_clip,
    read_clipboard_text, register_global_hotkey, register_taskbar_created_msg,
    remove_clipboard_listener, resolve_write_format_id, restore_foreground, send_ctrl_v,
    send_key_combo, set_autostart, set_start_menu_shortcut, set_window_opacity, start_ole_drag,
    to_wide_null, trim_working_set, unregister_global_hotkey, write_clipboard_formats,
    write_clipboard_text,
};
use diptych_store::{StorageQuery, StorageSort};
use diptych_ui::{
    COMPARE_HEIGHT, COMPARE_LINE_HEIGHT, COMPARE_WIDTH, CompareState, D2dResources, FilterChip,
    GroupPrompt, HotkeySlot, PER_APP_PRESETS, POPUP_KEY_COUNT, POPUP_KEY_LABELS, POPUP_MAX_HEIGHT,
    POPUP_MAX_WIDTH, POPUP_MIN_HEIGHT, POPUP_MIN_WIDTH, POPUP_PREVIEW_EXTRA, PROPERTIES_HEIGHT,
    PROPERTIES_WIDTH, PopupGroup, PopupHit, PopupRow, PopupState, PropertiesHit, PropertiesState,
    RectF, SETTINGS_HEIGHT, SETTINGS_WIDTH, STORAGE_HEIGHT, STORAGE_WIDTH, SettingsField,
    SettingsHit, SettingsState, SettingsTab, ShortcutsPage, StorageHit, StorageRow,
    StorageSortChoice, StorageState, TOOLTIP_FOOTER_HEIGHT, TOOLTIP_MAX_IMAGE_H,
    TOOLTIP_MAX_IMAGE_W, TOOLTIP_MAX_TEXT_H, TOOLTIP_MAX_WIDTH, TOOLTIP_MIN_HEIGHT,
    TOOLTIP_MIN_WIDTH, TOOLTIP_PAD, TextStyle, ThemeMode, ThemePalette, TooltipState,
    apply_dwm_chrome, byte_for_point_x, caret_x_for_byte, compute_line_diff,
    create_bitmap_from_png, is_popup_header_drag, measure_wrapped_text_size,
    popup_search_text_rect, quick_slot_index_for_vk, render_compare, render_popup,
    render_properties, render_settings, render_storage, render_tooltip,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, ReleaseCapture, SetCapture,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_A, VK_BACK, VK_C, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_UP, VK_V, VK_X,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, FindWindowW, GetClientRect,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowRect, HTBOTTOM, HTBOTTOMLEFT,
    HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTRANSPARENT,
    HWND_MESSAGE, HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDC_IBEAM, IDC_SIZEALL,
    IDI_APPLICATION, IDYES, IsWindowVisible, KillTimer, LoadCursorW, LoadIconW,
    MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
    MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MINMAXINFO, MSG,
    MessageBoxW,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PostMessageW, PostQuitMessage,
    RegisterClassExW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW,
    SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, TrackPopupMenu, TranslateMessage,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_DROPFILES, WM_EXITSIZEMOVE, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN,
    WM_GETMINMAXINFO, WM_NCHITTEST, WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETCURSOR,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_OVERLAPPED,
    WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU,
};

use crate::config::{AppConfig, QuickPasteKeys, format_excluded_apps, parse_excluded_apps};
use crate::worker::{
    SpecialPasteMode, WM_APP_WORKER_DONE, WorkerEvent, WorkerHandle, WorkerJob,
    cleanup_stale_drag_files, now_unix_ms,
};

const HOTKEY_ID: i32 = 1;
const HOTKEY_ACTIVATE_2: i32 = 2;
const HOTKEY_ACTIVATE_3: i32 = 3;
const HOTKEY_TEXT_ONLY_PASTE: i32 = 4;
const HOTKEY_SAVE_CLIPBOARD: i32 = 5;
const HOTKEY_COPY_AND_SAVE: i32 = 6;
const HOTKEY_BUFFER_BASE: i32 = 10;
const HOTKEY_LAST_TEN_BASE: i32 = 30;
const TRAY_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 2;
const WM_APP_SHOW_POPUP: u32 = WM_APP + 3;
const TIMER_UNDO_FLUSH: usize = 1;
const TIMER_CARET_BLINK: usize = 2;
const TIMER_DRAG_HIDE: usize = 3;
const TIMER_COPY_AND_SAVE: usize = 4;
const TIMER_HOVER_TOOLTIP: usize = 5;
const UNDO_GRACE_MS: i64 = 5_000;
const CARET_BLINK_MS: u32 = 530;
const DRAG_HIDE_DELAY_MS: u32 = 450;
const COPY_AND_SAVE_DELAY_MS: u32 = 140;
const HOVER_TOOLTIP_DELAY_MS: u32 = 550;
const WM_MOUSELEAVE: u32 = 0x02A3;
const MAX_POPUP_THUMBS: usize = 48;
const MAX_STORAGE_THUMBS: usize = 48;

const MENU_OPEN: usize = 1001;
const MENU_STORAGE: usize = 1002;
const MENU_PAUSE: usize = 1003;
const MENU_THEME_SYSTEM: usize = 1004;
const MENU_THEME_DARK: usize = 1005;
const MENU_THEME_LIGHT: usize = 1006;
const MENU_RETENTION: usize = 1007;
const MENU_DELETE_UNUSED: usize = 1010;
const MENU_BACKUP_DB: usize = 1011;
const MENU_COMPACT_DB: usize = 1012;
const MENU_SAVE_CURRENT: usize = 1013;
const MENU_RESTORE_DB: usize = 1014;
const MENU_HOTKEYS: usize = 1015;
const MENU_SETTINGS: usize = 1009;
const MENU_QUIT: usize = 1008;

const ROW_MENU_PASTE: usize = 2001;
const ROW_MENU_PASTE_PLAIN: usize = 2002;
const ROW_MENU_COPY: usize = 2003;
const ROW_MENU_PIN: usize = 2004;
const ROW_MENU_COMPARE: usize = 2005;
const ROW_MENU_PROPERTIES: usize = 2006;
const ROW_MENU_EXPORT: usize = 2007;
const ROW_MENU_DELETE: usize = 2008;
const ROW_MENU_PASTE_FORMAT: usize = 2009;
const ROW_MENU_VIEW_GROUPS: usize = 2010;
const ROW_MENU_NEW_GROUP_SEL: usize = 2011;
const ROW_MENU_NEW_GROUP_EMPTY: usize = 2012;
const ROW_MENU_REMOVE_GROUP: usize = 2013;
const ROW_MENU_TOGGLE_PREVIEW: usize = 2014;
const ROW_MENU_STORAGE: usize = 2015;
const ROW_MENU_SETTINGS: usize = 2016;
const ROW_MENU_RENAME_GROUP: usize = 2017;
const ROW_MENU_HTML_PLAIN: usize = 2018;
const ROW_MENU_IMG_HTML: usize = 2019;
const ROW_MENU_STITCH_H: usize = 2020;
const ROW_MENU_STITCH_V: usize = 2021;
const ROW_MENU_TRANSFORM_BASE: usize = 2100;
const ROW_MENU_GROUP_BASE: usize = 2200;
const ROW_MENU_BUF_SAVE_BASE: usize = 2300;
const ROW_MENU_BUF_PASTE_BASE: usize = 2310;

const MENU_TRANSFORMS: [(&str, TextTransform); 13] = [
    ("UPPER CASE", TextTransform::UpperCase),
    ("lower case", TextTransform::LowerCase),
    ("Title Case", TextTransform::Capitalize),
    ("Sentence case", TextTransform::SentenceCase),
    ("Invert Case", TextTransform::InvertCase),
    ("camelCase", TextTransform::CamelCase),
    ("Trim Whitespace", TextTransform::TrimWhitespace),
    ("Remove Line Feeds", TextTransform::RemoveLineFeeds),
    ("Paste + 1 Line Feed", TextTransform::AppendOneLineFeed),
    ("Paste + 2 Line Feeds", TextTransform::AppendTwoLineFeeds),
    ("Slugify", TextTransform::Slugify),
    ("ASCII Only", TextTransform::AsciiOnly),
    ("POSIX Paths", TextTransform::PosixifyPaths),
];

struct RowMenuSnapshot {
    ids: Vec<ClipId>,
    primary_id: Option<ClipId>,
    pinned: bool,
    current_group: Option<GroupId>,
    groups: Vec<PopupGroup>,
    groups_open: bool,
    active_group: Option<GroupId>,
    preview_open: bool,
    buffers_populated: [bool; 3],
}

enum RowMenuAction {
    Paste,
    PastePlain,
    PasteFormat,
    SpecialPaste(TextTransform),
    SpecialMode(SpecialPasteMode),
    CopyOnly,
    SaveToBuffer(usize),
    PasteFromBuffer(usize),
    TogglePin,
    ToggleGroupsBar,
    NewGroupFromSelection,
    NewEmptyGroup,
    RenameGroup(GroupId),
    SetGroup(Option<GroupId>),
    Compare,
    Properties,
    Export,
    Delete,
    TogglePreview,
    OpenStorage,
    OpenSettings,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

type ClipFormats = Vec<(FormatId, Vec<u8>)>;

#[derive(Debug, Clone, Copy)]
struct PendingRowDrag {
    idx: usize,
    start_x: f32,
    start_y: f32,
    ctrl: bool,
    shift: bool,
    started_on_selected: bool,
}

struct AppState {
    config: AppConfig,
    config_path: PathBuf,
    active_hotkey: HotkeySpec,
    theme_mode: ThemeMode,
    paused: bool,
    registered: RegisteredFormats,
    msg_hwnd: WindowHandle,
    popup_hwnd: WindowHandle,
    storage_hwnd: WindowHandle,
    settings_hwnd: WindowHandle,
    props_hwnd: WindowHandle,
    compare_hwnd: WindowHandle,
    tooltip_hwnd: WindowHandle,
    last_foreground: WindowHandle,
    d2d: D2dResources,
    popup_rt: Option<ID2D1HwndRenderTarget>,
    storage_rt: Option<ID2D1HwndRenderTarget>,
    settings_rt: Option<ID2D1HwndRenderTarget>,
    props_rt: Option<ID2D1HwndRenderTarget>,
    compare_rt: Option<ID2D1HwndRenderTarget>,
    tooltip_rt: Option<ID2D1HwndRenderTarget>,
    popup_thumbs: HashMap<ClipId, ID2D1Bitmap>,
    storage_thumbs: HashMap<ClipId, ID2D1Bitmap>,
    preview_bmp: Option<ID2D1Bitmap>,
    tooltip_bmp: Option<ID2D1Bitmap>,
    tooltip: TooltipState,
    hover_tooltip_target: Option<(ClipId, RectF)>,
    tooltip_generation: u64,
    thumb_inflight: HashSet<ClipId>,
    summaries: HashMap<ClipId, ClipSummary>,
    index: SearchIndex,
    fts_generation: u64,
    hotkey_warning: Option<String>,
    popup: PopupState,
    storage: StorageState,
    settings: SettingsState,
    props: PropertiesState,
    compare: CompareState,
    pending_row_drag: Option<PendingRowDrag>,
    search_dblclk_ms: i64,
    search_dblclk_x: f32,
    in_drag: bool,
    in_menu: bool,
    pending_format_picker: Option<(ClipId, Vec<(FormatId, String)>)>,
    pending_delete_confirm: bool,
    copy_buffers: [Option<ClipFormats>; 3],
    pending_copy_buffer: Option<usize>,
    extra_hotkey_status: Vec<String>,
    last_capture_ms: i64,
    taskbar_created_msg: u32,
    pending_startup_notify: bool,
    undo: UndoQueue,
    worker: WorkerHandle,
    tray: Option<TrayIcon>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a != "--open") {
        attach_parent_console();
    }
    let (config, config_path) = AppConfig::load();
    let db_path = config.resolve_db_path(&config_path);
    let policy = config.format_policy();

    let mut open_on_start = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print_usage();
                return;
            }
            "--open" => {
                open_on_start = true;
            }
            "--stats" => {
                if let Err(err) = cli::run_stats(&db_path, &policy) {
                    eprintln!("stats failed: {err}");
                    std::process::exit(1);
                }
                return;
            }
            "--scan-ditto" => {
                let Some(path) = args.get(i + 1) else {
                    eprintln!("missing path for --scan-ditto");
                    std::process::exit(1);
                };
                if let Err(err) = cli::run_scan_ditto(PathBuf::from(path).as_path(), &policy) {
                    eprintln!("scan failed: {err}");
                    std::process::exit(1);
                }
                return;
            }
            "--import-ditto" => {
                let Some(path) = args.get(i + 1) else {
                    eprintln!("missing path for --import-ditto");
                    std::process::exit(1);
                };
                if let Err(err) =
                    cli::run_import_ditto(PathBuf::from(path).as_path(), &db_path, &policy)
                {
                    eprintln!("import failed: {err}");
                    std::process::exit(1);
                }
                return;
            }
            "--bench-synthetic" => {
                let count = args
                    .get(i + 1)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1_700);
                if let Err(err) = cli::run_synthetic_benchmark(count) {
                    eprintln!("benchmark failed: {err}");
                    std::process::exit(1);
                }
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
    }

    let Ok(Some(_instance)) = SingleInstanceGuard::acquire("Local\\DiptychClipboardManager") else {
        let class_w = to_wide_null("DiptychMsgWnd");
        // SAFETY: Static NUL-terminated class name lookup; `PostMessageW` is thread-safe.
        unsafe {
            let existing = FindWindowW(class_w.as_ptr(), ptr::null());
            if !existing.is_null() {
                PostMessageW(existing, WM_APP_SHOW_POPUP, 0, 0);
            }
        }
        return;
    };

    let _ole = OleGuard::init();
    cleanup_stale_drag_files();

    let sync_autostart_exe = config.autostart.then(|| std::env::current_exe().ok()).flatten();

    let registered = match RegisteredFormats::register() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("failed to register clipboard formats: {err}");
            std::process::exit(1);
        }
    };
    let d2d = match D2dResources::new_with_font(
        config.popup_font_family.as_deref(),
        config.popup_font_size,
    ) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("failed to initialize Direct2D: {err}");
            std::process::exit(1);
        }
    };

    let msg_class = to_wide_null("DiptychMsgWnd");
    let popup_class = to_wide_null("DiptychPopupWnd");
    let storage_class = to_wide_null("DiptychStorageWnd");
    let settings_class = to_wide_null("DiptychSettingsWnd");
    let props_class = to_wide_null("DiptychPropsWnd");
    let compare_class = to_wide_null("DiptychCompareWnd");
    let tooltip_class = to_wide_null("DiptychTooltipWnd");
    register_class(&msg_class, msg_wnd_proc, 0);
    register_class(&popup_class, popup_wnd_proc, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS);
    register_class(&storage_class, storage_wnd_proc, CS_HREDRAW | CS_VREDRAW);
    register_class(&settings_class, settings_wnd_proc, CS_HREDRAW | CS_VREDRAW);
    register_class(&props_class, props_wnd_proc, CS_HREDRAW | CS_VREDRAW);
    register_class(&compare_class, compare_wnd_proc, CS_HREDRAW | CS_VREDRAW);
    register_class(&tooltip_class, tooltip_wnd_proc, CS_HREDRAW | CS_VREDRAW);

    let msg_hwnd = create_window(
        0,
        &msg_class,
        "Diptych",
        0,
        0,
        0,
        0,
        0,
        WindowHandle::from_raw(HWND_MESSAGE),
    );
    let init_popup = PopupState {
        lines_per_clip: config.lines_per_clip,
        hide_slot_numbers: !config.show_slot_numbers,
        show_pasted_indicator: config.show_pasted_indicator,
        custom_compact_width: config.popup_width.map_or(0.0, |w| w as f32),
        custom_height: config.popup_height.map_or(0.0, |h| h as f32),
        ..PopupState::default()
    };
    let init_popup_w = init_popup.desired_width() as i32;
    let init_popup_h = init_popup.desired_height() as i32;
    let popup_hwnd = create_window(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        &popup_class,
        "Diptych",
        WS_POPUP,
        100,
        100,
        init_popup_w,
        init_popup_h,
        WindowHandle::NULL,
    );
    accept_file_drops(popup_hwnd);
    set_window_opacity(popup_hwnd, config.popup_opacity_pct);
    let storage_hwnd = create_window(
        0,
        &storage_class,
        "Diptych — Storage Manager",
        WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        STORAGE_WIDTH as i32,
        STORAGE_HEIGHT as i32,
        WindowHandle::NULL,
    );
    let settings_hwnd = create_window(
        0,
        &settings_class,
        "Diptych — Settings",
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        SETTINGS_WIDTH as i32 + 16,
        SETTINGS_HEIGHT as i32 + 39,
        WindowHandle::NULL,
    );
    let props_hwnd = create_window(
        0,
        &props_class,
        "Diptych — Clip Properties",
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        PROPERTIES_WIDTH as i32 + 16,
        PROPERTIES_HEIGHT as i32 + 39,
        WindowHandle::NULL,
    );
    let compare_hwnd = create_window(
        0,
        &compare_class,
        "Diptych — Compare Clips",
        WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        COMPARE_WIDTH as i32 + 16,
        COMPARE_HEIGHT as i32 + 39,
        WindowHandle::NULL,
    );
    let tooltip_hwnd = create_window(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        &tooltip_class,
        "Diptych Preview",
        WS_POPUP,
        0,
        0,
        TOOLTIP_MIN_WIDTH as i32,
        TOOLTIP_MIN_HEIGHT as i32,
        WindowHandle::NULL,
    );

    let theme_mode: ThemeMode = config.theme.into();
    let palette = ThemePalette::resolve(theme_mode, is_system_dark_mode());
    apply_dwm_chrome(popup_hwnd.0, palette.is_dark);
    apply_dwm_chrome(storage_hwnd.0, palette.is_dark);
    apply_dwm_chrome(settings_hwnd.0, palette.is_dark);
    apply_dwm_chrome(props_hwnd.0, palette.is_dark);
    apply_dwm_chrome(compare_hwnd.0, palette.is_dark);
    apply_dwm_chrome(tooltip_hwnd.0, palette.is_dark);

    let popup_rt = d2d
        .create_target(popup_hwnd.0, init_popup_w as u32, init_popup_h as u32)
        .ok();
    let storage_rt = None;
    let settings_rt = None;
    let props_rt = None;
    let compare_rt = None;
    let tooltip_rt = None;

    let _ = add_clipboard_listener(msg_hwnd);
    let taskbar_created_msg = register_taskbar_created_msg();
    let (active_hotkey, hotkey_warning, extra_hotkey_status) =
        register_all_hotkeys(msg_hwnd, &config);

    let icon = load_app_icon();
    let pending_startup_notify = !open_on_start && config.show_startup_notification;
    let tooltip = tray_tooltip(&active_hotkey, hotkey_warning.is_some());
    let tray = TrayIcon::add(msg_hwnd, TRAY_ID, WM_TRAY_CALLBACK, icon, &tooltip).ok();

    let worker = WorkerHandle::spawn(msg_hwnd, db_path, policy, config.retention_policy());
    worker.send(WorkerJob::LoadInitialSummaries);
    worker.send(WorkerJob::LoadGroups);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(AppState {
            config,
            config_path,
            active_hotkey,
            theme_mode,
            paused: false,
            registered,
            msg_hwnd,
            popup_hwnd,
            storage_hwnd,
            settings_hwnd,
            props_hwnd,
            compare_hwnd,
            tooltip_hwnd,
            last_foreground: WindowHandle::NULL,
            d2d,
            popup_rt,
            storage_rt,
            settings_rt,
            props_rt,
            compare_rt,
            tooltip_rt,
            popup_thumbs: HashMap::new(),
            storage_thumbs: HashMap::new(),
            preview_bmp: None,
            tooltip_bmp: None,
            tooltip: TooltipState::default(),
            hover_tooltip_target: None,
            tooltip_generation: 0,
            thumb_inflight: HashSet::new(),
            summaries: HashMap::new(),
            index: SearchIndex::new(),
            fts_generation: 0,
            hotkey_warning,
            popup: init_popup,
            storage: StorageState::default(),
            settings: SettingsState::default(),
            props: PropertiesState::default(),
            compare: CompareState::default(),
            pending_row_drag: None,
            search_dblclk_ms: 0,
            search_dblclk_x: 0.0,
            in_drag: false,
            in_menu: false,
            pending_format_picker: None,
            pending_delete_confirm: false,
            copy_buffers: [None, None, None],
            pending_copy_buffer: None,
            extra_hotkey_status,
            last_capture_ms: 0,
            taskbar_created_msg,
            pending_startup_notify,
            undo: UndoQueue::new(UNDO_GRACE_MS),
            worker,
            tray,
        });
    });

    if open_on_start {
        with_app(|state| show_popup(state, state.config.placement.into()));
    } else if pending_startup_notify {
        with_app(|state| maybe_show_startup_notification(state, icon));
    }

    // Sync logon task off the startup thread so launching the tray stays immediate.
    if let Some(exe) = sync_autostart_exe {
        std::thread::spawn(move || {
            let _ = set_autostart(true, "Diptych", &exe);
        });
    }

    let mut msg = MSG::default();
    // SAFETY: Standard Win32 thread message loop.
    unsafe {
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    APP.with(|cell| {
        if let Some(mut state) = cell.borrow_mut().take() {
            flush_all_pending_deletes(&mut state);
            let _ = state.config.save(&state.config_path);
            unregister_all_hotkeys(state.msg_hwnd);
            remove_clipboard_listener(state.msg_hwnd);
            flush_ole_clipboard();
            state.worker.shutdown();
        }
    });
}

fn print_usage() {
    println!("Diptych {} — MIT Windows Clipboard Manager", env!("CARGO_PKG_VERSION"));
    println!("  diptych                        Start resident tray app (Ctrl+` to open)");
    println!("  diptych --open                 Start and immediately open popup");
    println!("  diptych --stats                Show database clip, group, and size totals");
    println!("  diptych --scan-ditto <path>    Dry-run scan a Ditto.db (read-only)");
    println!("  diptych --import-ditto <path>  Import a Ditto.db losslessly (read-only source)");
    println!("  diptych --bench-synthetic [N]  Run synthetic storage/search/delete benchmark");
}

fn register_class(
    class_name: &[u16],
    wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    style: u32,
) {
    // SAFETY: Current module handle and valid static window procedure.
    let hinstance = unsafe { GetModuleHandleW(ptr::null()) };
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: load_app_icon(),
        hCursor: unsafe { LoadCursorW(ptr::null_mut(), IDC_ARROW) },
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: ptr::null_mut(),
    };
    unsafe {
        RegisterClassExW(&wc);
    }
}

fn load_app_icon() -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    // SAFETY: Attempts to load resource icon #1 embedded by winresource, falling back cleanly.
    unsafe {
        let hinstance = GetModuleHandleW(ptr::null());
        let icon = LoadIconW(hinstance, ptr::without_provenance::<u16>(1));
        if icon.is_null() {
            LoadIconW(ptr::null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn create_window(
    ex_style: u32,
    class_name: &[u16],
    title: &str,
    style: u32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    parent: WindowHandle,
) -> WindowHandle {
    let title_w = to_wide_null(title);
    // SAFETY: Registered class name and NUL-terminated UTF-16 title.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(ptr::null());
        CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            title_w.as_ptr(),
            style,
            x,
            y,
            w,
            h,
            parent.as_raw(),
            ptr::null_mut(),
            hinstance,
            ptr::null(),
        )
    };
    WindowHandle::from_raw(hwnd)
}

fn with_app<F: FnOnce(&mut AppState)>(f: F) {
    APP.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(state) = guard.as_mut()
        {
            f(state);
        }
    });
}

fn active_palette(state: &AppState) -> &'static ThemePalette {
    ThemePalette::resolve(state.theme_mode, is_system_dark_mode())
}

fn refresh_popup_results(state: &mut AppState) {
    state.popup.wheel_accum = 0;
    let effective = state.popup.effective_query();
    let result = state
        .index
        .search_in_group(&effective, state.popup.active_group, 250);
    if result.query.mode == SearchMode::FullText {
        state.fts_generation = state.fts_generation.wrapping_add(1);
        let query = result.query.text;
        state.popup.status_hint = Some("Searching full text (/f)...".to_string());
        state.popup.rows.clear();
        state.worker.send(WorkerJob::SearchFullText {
            generation: state.fts_generation,
            query,
            limit: 250,
        });
        invalidate(state.popup_hwnd);
        return;
    }
    if result.query.mode == SearchMode::Regex {
        state.fts_generation = state.fts_generation.wrapping_add(1);
        let pattern = result.query.text;
        if pattern.is_empty() {
            state.popup.status_hint = Some("Type a regex pattern after /r ".to_string());
            state.popup.rows.clear();
            invalidate(state.popup_hwnd);
            return;
        }
        state.popup.status_hint = Some("Searching regex (/r)...".to_string());
        state.popup.rows.clear();
        state.worker.send(WorkerJob::SearchRegex {
            generation: state.fts_generation,
            pattern,
            group_filter: state.popup.active_group,
            limit: 250,
        });
        invalidate(state.popup_hwnd);
        return;
    }
    state.popup.status_hint = state.hotkey_warning.clone();
    let now = now_unix_ms();
    state.popup.rows = result
        .hits
        .into_iter()
        .filter_map(|hit| {
            let s = state.summaries.get(&hit.id)?;
            Some(PopupRow {
                id: s.id,
                preview: s.preview.clone(),
                source_app: s.source_app.clone().unwrap_or_else(|| "System".to_string()),
                kind: s.kind,
                size_bytes: s.total_size_bytes,
                raw_size_bytes: s.raw_size_bytes,
                age_label: format_age(now, s.last_used_at_ms),
                pinned: s.pinned,
                was_pasted: s.last_used_at_ms > s.created_at_ms,
                group_id: s.group_id,
            })
        })
        .collect();
    if state.config.sort_ascending {
        let first_unpinned = state
            .popup
            .rows
            .iter()
            .position(|r| !r.pinned)
            .unwrap_or(state.popup.rows.len());
        state.popup.rows[first_unpinned..].reverse();
    }
    let (w, h) = client_size(state.popup_hwnd);
    state.popup.clamp_selection(w, h);
    request_selected_preview(state);
    queue_visible_popup_thumbs(state);
    invalidate(state.popup_hwnd);
}

fn queue_visible_popup_thumbs(state: &mut AppState) {
    let (w, h) = client_size(state.popup_hwnd);
    for id in state.popup.visible_thumb_ids(w, h) {
        if state.popup_thumbs.contains_key(&id) || state.thumb_inflight.contains(&id) {
            continue;
        }
        let upgrade_label = state
            .summaries
            .get(&id)
            .is_some_and(|s| is_legacy_dib_label(&s.preview));
        state.thumb_inflight.insert(id);
        state.worker.send(WorkerJob::LoadThumbnail { id, upgrade_label });
    }
}

fn ensure_target(
    slot: &mut Option<ID2D1HwndRenderTarget>,
    d2d: &D2dResources,
    hwnd: WindowHandle,
    default_w: f32,
    default_h: f32,
) {
    if slot.is_some() {
        return;
    }
    let (w, h) = client_size(hwnd);
    let tw = if w >= 1.0 { w.round() as u32 } else { default_w as u32 };
    let th = if h >= 1.0 { h.round() as u32 } else { default_h as u32 };
    *slot = d2d.create_target(hwnd.0, tw.max(1), th.max(1)).ok();
}

fn queue_visible_storage_thumbs(state: &mut AppState) {
    if unsafe { IsWindowVisible(state.storage_hwnd.as_raw()) } == 0 {
        return;
    }
    let (w, h) = client_size(state.storage_hwnd);
    for id in state.storage.visible_thumb_ids(w, h) {
        if state.storage_thumbs.contains_key(&id) || state.thumb_inflight.contains(&id) {
            continue;
        }
        let upgrade_label = state
            .summaries
            .get(&id)
            .is_some_and(|s| is_legacy_dib_label(&s.preview));
        state.thumb_inflight.insert(id);
        state.worker.send(WorkerJob::LoadThumbnail { id, upgrade_label });
    }
}

fn is_legacy_dib_label(label: &str) -> bool {
    matches!(label.trim(), "CF_DIB" | "CF_DIBV5")
}

fn toggle_preview_pane(state: &mut AppState) {
    hide_hover_tooltip(state);
    state.popup.preview_open = !state.popup.preview_open;
    let w = state.popup.desired_width() as i32;
    let h = state.popup.desired_height() as i32;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect(
            state.popup_hwnd.as_raw(),
            &mut rect,
        );
    }
    let (x, y) = clamp_window_to_monitor(rect.left, rect.top, w, h);
    unsafe {
        SetWindowPos(
            state.popup_hwnd.as_raw(),
            ptr::null_mut(),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE,
        );
    }
    if let Some(rt) = &state.popup_rt {
        unsafe {
            let _ = rt.Resize(&D2D_SIZE_U {
                width: w.max(1) as u32,
                height: h.max(1) as u32,
            });
        }
    }
    if state.popup.preview_open {
        state.popup.preview_clip_id = None;
        request_selected_preview(state);
    } else {
        state.popup.clear_preview_data();
        state.preview_bmp = None;
        state.worker.send(WorkerJob::TrimMemory);
    }
    invalidate(state.popup_hwnd);
}

fn request_selected_preview(state: &mut AppState) {
    if !state.popup.preview_open {
        return;
    }
    let next_id = state.popup.selected_row().map(|r| r.id);
    if next_id == state.popup.preview_clip_id {
        return;
    }
    state.popup.clear_preview_data();
    state.preview_bmp = None;
    state.popup.preview_clip_id = next_id;
    if let Some(id) = next_id {
        state.worker.send(WorkerJob::LoadPreview(id));
    }
}

fn try_register_hotkey(msg_hwnd: WindowHandle, spec: &HotkeySpec) -> Option<String> {
    register_global_hotkey(msg_hwnd, HOTKEY_ID, spec.modifiers | MOD_NOREPEAT, u32::from(spec.vk))
        .err()
        .map(|_| format!("{} in use — click tray", spec.label))
}

fn tray_tooltip(spec: &HotkeySpec, conflict: bool) -> String {
    if conflict {
        format!("Diptych — {} in use (click to open)", spec.label)
    } else {
        format!("Diptych — Clipboard Manager ({})", spec.label)
    }
}

fn startup_notification_body(hotkey_label: &str, conflict: bool) -> String {
    if conflict {
        format!("{hotkey_label} is already in use — click the tray icon or rebind in Settings.")
    } else {
        format!("Press {hotkey_label} or click the tray icon to open.")
    }
}

fn maybe_show_startup_notification(
    state: &mut AppState,
    icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON,
) {
    if !state.pending_startup_notify {
        return;
    }
    let body =
        startup_notification_body(&state.active_hotkey.label, state.hotkey_warning.is_some());
    if let Some(tray) = state.tray.as_mut()
        && tray
            .show_balloon("Diptych is running", &body, Some(icon))
            .is_ok()
    {
        state.pending_startup_notify = false;
    }
}

fn open_settings(state: &mut AppState) {
    let active_tab = state.settings.active_tab;
    let extra_activate_hotkeys = [
        state.config.extra_activate_slot(0).unwrap_or("").to_string(),
        state.config.extra_activate_slot(1).unwrap_or("").to_string(),
    ];
    let last_ten_hotkeys: [String; 10] = std::array::from_fn(|i| {
        state.config.last_ten_slot(i).unwrap_or("").to_string()
    });
    let buffer_hotkeys: [[String; 3]; 3] = std::array::from_fn(|b| {
        let cfg = &state.config.copy_buffers[b];
        [
            cfg.copy_hotkey.clone().unwrap_or_default(),
            cfg.paste_hotkey.clone().unwrap_or_default(),
            cfg.cut_hotkey.clone().unwrap_or_default(),
        ]
    });
    let buffer_filled = [
        state.copy_buffers[0].is_some(),
        state.copy_buffers[1].is_some(),
        state.copy_buffers[2].is_some(),
    ];
    let included_apps = if state.config.included_apps.is_empty() {
        "*".to_string()
    } else {
        format_excluded_apps(&state.config.included_apps)
    };
    let active_db_path = state
        .config
        .resolve_db_path(&state.config_path)
        .display()
        .to_string();
    let live_clipboard_formats =
        list_current_clipboard_formats(state.msg_hwnd, state.registered);
    let mut per_app_entries: Vec<(String, String)> = state
        .config
        .per_app_paste
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    per_app_entries.sort_by_key(|(k, _)| k.to_ascii_lowercase());
    state.settings = SettingsState {
        active_tab,
        shortcuts_page: ShortcutsPage::Main,
        hotkey_label: state.active_hotkey.label.clone(),
        extra_activate_hotkeys,
        text_only_paste_hotkey: state.config.text_only_paste_hotkey.clone().unwrap_or_default(),
        save_clipboard_hotkey: state.config.save_clipboard_hotkey.clone().unwrap_or_default(),
        copy_and_save_hotkey: state.config.copy_and_save_hotkey.clone().unwrap_or_default(),
        last_ten_hotkeys,
        last_ten_send_paste: state.config.last_ten_send_paste,
        last_ten_update_order: state.config.last_ten_update_order,
        last_ten_use_active_group: state.config.last_ten_use_active_group,
        per_app_entries,
        per_app_exe_draft: String::new(),
        per_app_combo_draft: String::new(),
        popup_keys: state.config.quick_paste_keys.to_array(),
        show_slot_numbers: state.config.show_slot_numbers,
        enable_ctrl_num_paste: state.config.enable_ctrl_num_paste,
        buffer_hotkeys,
        buffer_filled,
        recording_slot: None,
        recording_live_label: String::new(),
        recording_win: false,
        hotkey_error: state.hotkey_warning.clone(),
        theme: state.theme_mode,
        placement: state.config.placement.into(),
        font_family: state
            .config
            .popup_font_family
            .clone()
            .unwrap_or_else(|| "Segoe UI".to_string()),
        font_size: state.config.popup_font_size.unwrap_or(13.0),
        autostart: state.config.autostart,
        show_in_start_menu: has_start_menu_shortcut("Diptych"),
        hide_on_hotkey_if_visible: state.config.hide_on_hotkey_if_visible,
        paste_after_select: state.config.paste_after_select,
        update_order_on_paste: state.config.update_order_on_paste,
        max_clips: state.config.max_clips,
        max_total_bytes: state.config.max_total_bytes,
        max_age_days: state.config.max_age_days,
        data_dir_override: state
            .config
            .data_dir
            .as_ref()
            .map(|p| p.display().to_string()),
        active_db_path,
        db_dir_changed: false,
        included_apps,
        excluded_apps: format_excluded_apps(&state.config.excluded_apps),
        custom_formats: state.config.custom_format_allowlist.clone(),
        custom_format_draft: String::new(),
        live_clipboard_formats,
        stats_clip_count: state.summaries.len(),
        stats_pinned_count: state.summaries.values().filter(|s| s.pinned).count(),
        stats_group_count: state.popup.groups.len(),
        stats_sqlite_bytes: state.storage.sqlite_bytes,
        stats_external_bytes: state.storage.external_blob_bytes,
        stats_external_files: 0,
        stats_copies: state.config.stats_copies,
        stats_pastes: state.config.stats_pastes,
        stats_trip_copies: state.config.stats_trip_copies,
        stats_trip_pastes: state.config.stats_trip_pastes,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        active_field: None,
        caret_visible: false,
        hovered: None,
        config_path: state.config_path.display().to_string(),
    };
    state.worker.send(WorkerJob::LoadStats);
    ensure_target(
        &mut state.settings_rt,
        &state.d2d,
        state.settings_hwnd,
        SETTINGS_WIDTH,
        SETTINGS_HEIGHT,
    );
    unsafe {
        ShowWindow(state.settings_hwnd.as_raw(), SW_SHOW);
        SetForegroundWindow(state.settings_hwnd.as_raw());
    }
    invalidate(state.settings_hwnd);
}

fn start_hotkey_recording(state: &mut AppState, slot: HotkeySlot, force_win: Option<bool>) {
    if state.settings.recording_slot.is_none() {
        unregister_all_hotkeys(state.msg_hwnd);
    }
    state.settings.recording_win = force_win.unwrap_or_else(|| state.settings.slot_has_win(slot));
    state.settings.recording_slot = Some(slot);
    update_live_hotkey_preview(state);
}

fn stop_hotkey_recording(state: &mut AppState) {
    if state.settings.recording_slot.take().is_some() {
        state.settings.recording_live_label.clear();
        state.settings.recording_win = false;
        let (active, warn, extra) = register_all_hotkeys(state.msg_hwnd, &state.config);
        state.active_hotkey = active;
        state.hotkey_warning = warn;
        state.extra_hotkey_status = extra;
    }
}

const GLOBAL_HOTKEY_SLOTS: [HotkeySlot; 25] = [
    HotkeySlot::PrimaryActivate,
    HotkeySlot::ExtraActivate(0),
    HotkeySlot::ExtraActivate(1),
    HotkeySlot::TextOnlyPaste,
    HotkeySlot::SaveClipboard,
    HotkeySlot::CopyAndSave,
    HotkeySlot::LastTen(0),
    HotkeySlot::LastTen(1),
    HotkeySlot::LastTen(2),
    HotkeySlot::LastTen(3),
    HotkeySlot::LastTen(4),
    HotkeySlot::LastTen(5),
    HotkeySlot::LastTen(6),
    HotkeySlot::LastTen(7),
    HotkeySlot::LastTen(8),
    HotkeySlot::LastTen(9),
    HotkeySlot::BufferCopy(0),
    HotkeySlot::BufferPaste(0),
    HotkeySlot::BufferCut(0),
    HotkeySlot::BufferCopy(1),
    HotkeySlot::BufferPaste(1),
    HotkeySlot::BufferCut(1),
    HotkeySlot::BufferCopy(2),
    HotkeySlot::BufferPaste(2),
    HotkeySlot::BufferCut(2),
];

fn hotkey_slot_label(slot: HotkeySlot) -> &'static str {
    match slot {
        HotkeySlot::PrimaryActivate => "Open Diptych",
        HotkeySlot::ExtraActivate(0) => "Open (Alt 2)",
        HotkeySlot::ExtraActivate(1) => "Open (Alt 3)",
        HotkeySlot::ExtraActivate(_) => "Open (Alt)",
        HotkeySlot::TextOnlyPaste => "Text Only Paste",
        HotkeySlot::SaveClipboard => "Save Clipboard",
        HotkeySlot::CopyAndSave => "Copy & Save",
        HotkeySlot::LastTen(0) => "Pos 1",
        HotkeySlot::LastTen(1) => "Pos 2",
        HotkeySlot::LastTen(2) => "Pos 3",
        HotkeySlot::LastTen(3) => "Pos 4",
        HotkeySlot::LastTen(4) => "Pos 5",
        HotkeySlot::LastTen(5) => "Pos 6",
        HotkeySlot::LastTen(6) => "Pos 7",
        HotkeySlot::LastTen(7) => "Pos 8",
        HotkeySlot::LastTen(8) => "Pos 9",
        HotkeySlot::LastTen(_) => "Pos 10",
        HotkeySlot::BufferCopy(0) => "Buffer 1 Copy",
        HotkeySlot::BufferPaste(0) => "Buffer 1 Paste",
        HotkeySlot::BufferCut(0) => "Buffer 1 Cut",
        HotkeySlot::BufferCopy(1) => "Buffer 2 Copy",
        HotkeySlot::BufferPaste(1) => "Buffer 2 Paste",
        HotkeySlot::BufferCut(1) => "Buffer 2 Cut",
        HotkeySlot::BufferCopy(_) => "Buffer 3 Copy",
        HotkeySlot::BufferPaste(_) => "Buffer 3 Paste",
        HotkeySlot::BufferCut(_) => "Buffer 3 Cut",
        HotkeySlot::PerAppDraft => "Per-App Paste",
        HotkeySlot::PopupKey(i) => POPUP_KEY_LABELS.get(i).copied().unwrap_or("Popup Key"),
    }
}

fn find_hotkey_conflict(
    settings: &SettingsState,
    target: HotkeySlot,
    candidate: &HotkeySpec,
) -> Option<HotkeySlot> {
    if target == HotkeySlot::PerAppDraft {
        return None;
    }
    let matches_other = |other: HotkeySlot| {
        if other == target {
            return false;
        }
        let raw = settings.slot_value(other).trim();
        !raw.is_empty()
            && parse_key_combo(raw)
                .is_some_and(|spec| spec.modifiers == candidate.modifiers && spec.vk == candidate.vk)
    };
    if matches!(target, HotkeySlot::PopupKey(_)) {
        (0..POPUP_KEY_COUNT)
            .map(HotkeySlot::PopupKey)
            .find(|&other| matches_other(other))
    } else {
        GLOBAL_HOTKEY_SLOTS
            .into_iter()
            .find(|&other| matches_other(other))
    }
}

fn find_any_duplicate_hotkey(settings: &SettingsState) -> Option<(HotkeySlot, HotkeySlot, String)> {
    for (idx, &slot) in GLOBAL_HOTKEY_SLOTS.iter().enumerate() {
        let raw = settings.slot_value(slot).trim();
        if raw.is_empty() {
            continue;
        }
        let Some(spec) = parse_key_combo(raw) else {
            continue;
        };
        if let Some(&other) = GLOBAL_HOTKEY_SLOTS[..idx].iter().find(|&&prev| {
            let prev_raw = settings.slot_value(prev).trim();
            !prev_raw.is_empty()
                && parse_key_combo(prev_raw)
                    .is_some_and(|p| p.modifiers == spec.modifiers && p.vk == spec.vk)
        }) {
            return Some((other, slot, spec.label));
        }
    }
    for idx in 0..POPUP_KEY_COUNT {
        let slot = HotkeySlot::PopupKey(idx);
        let raw = settings.slot_value(slot).trim();
        if raw.is_empty() {
            continue;
        }
        let Some(spec) = parse_key_combo(raw) else {
            continue;
        };
        if let Some(prev_idx) = (0..idx).find(|&prev_i| {
            let prev_raw = settings.slot_value(HotkeySlot::PopupKey(prev_i)).trim();
            !prev_raw.is_empty()
                && parse_key_combo(prev_raw)
                    .is_some_and(|p| p.modifiers == spec.modifiers && p.vk == spec.vk)
        }) {
            return Some((HotkeySlot::PopupKey(prev_idx), slot, spec.label));
        }
    }
    None
}

fn toggle_slot_win_modifier(state: &mut AppState, slot: HotkeySlot) {
    if state.settings.recording_slot == Some(slot) {
        state.settings.recording_win = !state.settings.recording_win;
        update_live_hotkey_preview(state);
        return;
    }
    let current = state.settings.slot_value(slot).trim().to_string();
    if current.is_empty() {
        start_hotkey_recording(state, slot, Some(true));
        return;
    }
    let Some(spec) = parse_global_hotkey(&current) else {
        start_hotkey_recording(state, slot, Some(true));
        return;
    };
    let next_mods = spec.modifiers ^ MOD_WIN;
    let is_fn_key = (0x70..=0x7B).contains(&spec.vk);
    if next_mods == 0 && !is_fn_key {
        state.settings.hotkey_error =
            Some("Keep at least one modifier (Ctrl, Shift, Alt, Win) or F1–F12".to_string());
        return;
    }
    if let Some(label) = format_hotkey(next_mods, spec.vk) {
        let candidate = HotkeySpec {
            modifiers: next_mods,
            vk: spec.vk,
            label: label.clone(),
        };
        if let Some(owner) = find_hotkey_conflict(&state.settings, slot, &candidate) {
            state.settings.hotkey_error = Some(format!(
                "{label} is already used by {}",
                hotkey_slot_label(owner)
            ));
            return;
        }
        state.settings.set_slot_value(slot, label);
        state.settings.hotkey_error = None;
    }
}

fn save_settings(state: &mut AppState) {
    state.settings.recording_slot = None;
    state.settings.recording_live_label.clear();
    state.settings.recording_win = false;

    let primary_raw = state.settings.hotkey_label.trim();
    let Some(primary_spec) = parse_global_hotkey(primary_raw) else {
        state.settings.active_tab = SettingsTab::Shortcuts;
        state.settings.shortcuts_page = ShortcutsPage::Main;
        state.settings.hotkey_error = Some("Open Diptych requires a valid global shortcut".to_string());
        invalidate(state.settings_hwnd);
        return;
    };

    if let Some((first, second, label)) = find_any_duplicate_hotkey(&state.settings) {
        match second {
            HotkeySlot::BufferCopy(_) | HotkeySlot::BufferPaste(_) | HotkeySlot::BufferCut(_) => {
                state.settings.active_tab = SettingsTab::CopyBuffers;
            }
            HotkeySlot::PopupKey(_) => {
                state.settings.active_tab = SettingsTab::Shortcuts;
                state.settings.shortcuts_page = ShortcutsPage::QuickPasteKeys;
            }
            _ => {
                state.settings.active_tab = SettingsTab::Shortcuts;
                state.settings.shortcuts_page = ShortcutsPage::Main;
            }
        }
        state.settings.hotkey_error = Some(format!(
            "Duplicate shortcut: {label} is used by {} and {}",
            hotkey_slot_label(first),
            hotkey_slot_label(second)
        ));
        invalidate(state.settings_hwnd);
        return;
    }

    state.config.hotkey = primary_spec.label;
    state.config.activate_hotkeys_extra = state
        .settings
        .extra_activate_hotkeys
        .iter()
        .map(|s| s.trim().to_string())
        .collect();
    let opt_str = |s: &str| {
        let t = s.trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    state.config.text_only_paste_hotkey = opt_str(&state.settings.text_only_paste_hotkey);
    state.config.save_clipboard_hotkey = opt_str(&state.settings.save_clipboard_hotkey);
    state.config.copy_and_save_hotkey = opt_str(&state.settings.copy_and_save_hotkey);
    state.config.last_ten_hotkeys = state
        .settings
        .last_ten_hotkeys
        .iter()
        .map(|s| s.trim().to_string())
        .collect();
    state.config.last_ten_send_paste = state.settings.last_ten_send_paste;
    state.config.last_ten_update_order = state.settings.last_ten_update_order;
    state.config.last_ten_use_active_group = state.settings.last_ten_use_active_group;
    state.config.per_app_paste = state
        .settings
        .per_app_entries
        .iter()
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect();
    state.config.quick_paste_keys = QuickPasteKeys::from_array(&state.settings.popup_keys);
    state.config.show_slot_numbers = state.settings.show_slot_numbers;
    state.config.enable_ctrl_num_paste = state.settings.enable_ctrl_num_paste;
    state.popup.hide_slot_numbers = !state.config.show_slot_numbers;
    for (cfg, hotkeys) in state
        .config
        .copy_buffers
        .iter_mut()
        .zip(state.settings.buffer_hotkeys.iter())
    {
        cfg.copy_hotkey = opt_str(&hotkeys[0]);
        cfg.paste_hotkey = opt_str(&hotkeys[1]);
        cfg.cut_hotkey = opt_str(&hotkeys[2]);
    }

    unregister_all_hotkeys(state.msg_hwnd);
    let (active, warn, extra) = register_all_hotkeys(state.msg_hwnd, &state.config);
    state.active_hotkey = active;
    state.hotkey_warning = warn.clone();
    state.extra_hotkey_status = extra;
    if let Some(tray) = state.tray.as_mut() {
        let _ = tray.set_tooltip(&tray_tooltip(&state.active_hotkey, warn.is_some()));
    }
    if warn.is_none() {
        state.popup.status_hint = None;
    }

    state.theme_mode = state.settings.theme;
    state.config.theme = state.settings.theme.into();
    state.config.placement = state.settings.placement.into();
    let fam = state.settings.font_family.trim();
    state.config.popup_font_family = if fam.is_empty() || fam.eq_ignore_ascii_case("Segoe UI") {
        None
    } else {
        Some(fam.to_string())
    };
    state.config.popup_font_size = if (state.settings.font_size - 13.0).abs() < 0.25 {
        None
    } else {
        Some(state.settings.font_size)
    };
    let _ = state.d2d.set_ui_font(
        state.config.popup_font_family.as_deref(),
        state.config.popup_font_size,
    );
    state.config.data_dir = state
        .settings
        .data_dir_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    state.config.autostart = state.settings.autostart;
    state.config.hide_on_hotkey_if_visible = state.settings.hide_on_hotkey_if_visible;
    state.config.paste_after_select = state.settings.paste_after_select;
    state.config.update_order_on_paste = state.settings.update_order_on_paste;
    state.config.max_clips = state.settings.max_clips;
    state.config.max_total_bytes = state.settings.max_total_bytes;
    state.config.max_age_days = state.settings.max_age_days;
    let parsed_included = parse_excluded_apps(&state.settings.included_apps);
    state.config.included_apps = if parsed_included.iter().all(|s| s == "*") {
        Vec::new()
    } else {
        parsed_included
    };
    state.config.excluded_apps = parse_excluded_apps(&state.settings.excluded_apps);
    state.config.custom_format_allowlist = state.settings.custom_formats.clone();

    if let Ok(exe) = std::env::current_exe() {
        let _ = set_autostart(state.config.autostart, "Diptych", &exe);
        if state.settings.show_in_start_menu != has_start_menu_shortcut("Diptych") {
            let _ = set_start_menu_shortcut(
                state.settings.show_in_start_menu,
                "Diptych",
                &exe,
                "Diptych — Windows Clipboard Manager",
            );
        }
    }
    state.worker.send(WorkerJob::UpdatePolicies {
        format_policy: state.config.format_policy(),
        retention_policy: state.config.retention_policy(),
    });
    let _ = state.config.save(&state.config_path);
    apply_theme_change(state);
    state.settings.active_field = None;
    state.settings.hovered = None;
    sync_caret_timer(state);
    unsafe {
        ShowWindow(state.settings_hwnd.as_raw(), SW_HIDE);
    }
}

fn delete_selected_popup_clip(state: &mut AppState) {
    let ids = state.popup.selected_ids();
    if ids.is_empty() {
        return;
    }
    let total_bytes: u64 = state
        .popup
        .rows
        .iter()
        .filter(|r| ids.contains(&r.id))
        .map(|r| r.size_bytes)
        .sum();
    let count = ids.len();
    state.index.remove_ids(&ids);
    for id in &ids {
        state.summaries.remove(id);
        state.storage.selected.remove(id);
    }
    state.storage.rows.retain(|r| !ids.contains(&r.id));
    state.popup.clear_multi_select();
    state.undo.push(ids, total_bytes, now_unix_ms());
    state.storage.undo_count += count;
    state.storage.undo_bytes += total_bytes;
    refresh_popup_results(state);
    state.popup.status_hint = Some(if count == 1 {
        "Deleted — Ctrl+Z to undo".to_string()
    } else {
        format!("Deleted {count} clips — Ctrl+Z to undo")
    });
    unsafe {
        SetTimer(
            state.msg_hwnd.as_raw(),
            TIMER_UNDO_FLUSH,
            UNDO_GRACE_MS as u32,
            None,
        );
    }
    invalidate(state.popup_hwnd);
    invalidate(state.storage_hwnd);
}

fn undo_last_delete(state: &mut AppState) {
    if let Some(batch) = state.undo.pop_undo(now_unix_ms()) {
        state.storage.undo_count = state.storage.undo_count.saturating_sub(batch.clip_ids.len());
        state.storage.undo_bytes = state
            .storage
            .undo_bytes
            .saturating_sub(batch.reclaimed_bytes);
        state.worker.send(WorkerJob::LoadInitialSummaries);
        request_storage_refresh(state);
        state.popup.status_hint = state.hotkey_warning.clone();
        if state.undo.pending_count() == 0 {
            unsafe {
                KillTimer(state.msg_hwnd.as_raw(), TIMER_UNDO_FLUSH);
            }
        }
        invalidate(state.popup_hwnd);
        invalidate(state.storage_hwnd);
    }
}

fn send_paste_for_target(state: &AppState, target_hwnd: WindowHandle) {
    if !state.config.paste_after_select {
        return;
    }
    if !restore_foreground(target_hwnd) {
        return;
    }
    if let Some(proc_name) = process_name_for_hwnd(target_hwnd)
        && let Some(combo_str) = state
            .config
            .per_app_paste
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&proc_name))
            .map(|(_, v)| v.as_str())
        && let Some(spec) = parse_key_combo(combo_str)
    {
        let _ = send_key_combo(spec.modifiers, spec.vk);
        return;
    }
    let _ = send_ctrl_v();
}

fn show_popup(state: &mut AppState, mode: PopupAnchorMode) {
    // SAFETY: Queries current foreground window before activating Diptych popup.
    let fg = WindowHandle::from_raw(unsafe { GetForegroundWindow() });
    if fg != state.popup_hwnd
        && fg != state.storage_hwnd
        && fg != state.settings_hwnd
        && fg != state.props_hwnd
        && fg != state.compare_hwnd
    {
        state.last_foreground = fg;
    }

    let desired_w = state.popup.desired_width() as i32;
    let desired_h = state.popup.desired_height() as i32;
    let (x, y) =
        position_popup_with_previous(desired_w, desired_h, mode, state.config.popup_previous_pos());
    state.popup.chip = FilterChip::All;
    state.popup.query.clear();
    state.popup.search_edit.clear();
    state.popup.selected = 0;
    state.popup.clear_multi_select();
    state.popup.scroll_offset = 0;
    state.popup.wheel_accum = 0;
    state.popup.scrollbar_dragging = false;
    state.popup.search_focused = true;
    state.popup.caret_visible = true;
    state.popup.hovered = None;
    sync_caret_timer(state);
    refresh_popup_results(state);

    let z_order = if state.popup.always_on_top {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        SetWindowPos(
            state.popup_hwnd.as_raw(),
            z_order,
            x,
            y,
            desired_w,
            desired_h,
            SWP_SHOWWINDOW,
        );
        ShowWindow(state.popup_hwnd.as_raw(), SW_SHOW);
        SetForegroundWindow(state.popup_hwnd.as_raw());
    }
    invalidate(state.popup_hwnd);
}

fn place_tooltip_beside_popup(
    popup_rect: RECT,
    row_top: f32,
    tip_w: i32,
    tip_h: i32,
    prefer_left: bool,
) -> (i32, i32) {
    let row_y = popup_rect.top + row_top.round() as i32;
    let (primary_x, fallback_x) = if prefer_left {
        (popup_rect.left - 8 - tip_w, popup_rect.right + 8)
    } else {
        (popup_rect.right + 8, popup_rect.left - 8 - tip_w)
    };
    let (cx, cy) = clamp_window_to_monitor(primary_x, row_y, tip_w, tip_h);
    if (cx - primary_x).abs() > 2 {
        clamp_window_to_monitor(fallback_x, row_y, tip_w, tip_h)
    } else {
        (cx, cy)
    }
}

fn hide_hover_tooltip(state: &mut AppState) {
    // SAFETY: Harmless if timer is not currently armed.
    unsafe {
        KillTimer(state.msg_hwnd.as_raw(), TIMER_HOVER_TOOLTIP);
        ShowWindow(state.tooltip_hwnd.as_raw(), SW_HIDE);
    }
    state.tooltip_generation = state.tooltip_generation.wrapping_add(1);
    state.hover_tooltip_target = None;
    state.tooltip.clip_id = None;
    state.tooltip.text = None;
    state.tooltip.img_dims = None;
    state.tooltip_bmp = None;
}

fn sync_search_scroll(state: &mut AppState) {
    let (w, _) = client_size(state.popup_hwnd);
    let vr = popup_search_text_rect(
        w,
        !state.popup.query.is_empty(),
        state.popup.always_on_top,
    );
    state.popup.search_edit.clamp(&state.popup.query);
    if state.popup.query.is_empty() {
        state.popup.search_edit.scroll_x = 0.0;
        return;
    }
    let caret_x = caret_x_for_byte(
        &state.d2d,
        &state.popup.query,
        state.popup.search_edit.caret,
        TextStyle::Input,
    );
    let total_w = caret_x_for_byte(
        &state.d2d,
        &state.popup.query,
        state.popup.query.len(),
        TextStyle::Input,
    );
    state
        .popup
        .search_edit
        .ensure_visible(caret_x, vr.width(), total_w);
}

fn search_byte_at_x(state: &AppState, client_x: f32) -> usize {
    let (w, _) = client_size(state.popup_hwnd);
    let vr = popup_search_text_rect(
        w,
        !state.popup.query.is_empty(),
        state.popup.always_on_top,
    );
    let local_x = client_x - vr.left + state.popup.search_edit.scroll_x;
    byte_for_point_x(&state.d2d, &state.popup.query, local_x, TextStyle::Input)
}

fn on_search_query_changed(state: &mut AppState) {
    state.popup.selected = 0;
    state.popup.search_focused = true;
    sync_search_scroll(state);
    reset_caret_blink(state);
    refresh_popup_results(state);
}

fn hide_popup(state: &mut AppState) {
    hide_hover_tooltip(state);
    state.popup.chip = FilterChip::All;
    state.popup.query.clear();
    state.popup.search_edit.clear();
    state.popup.selected = 0;
    state.popup.clear_multi_select();
    state.popup.scroll_offset = 0;
    state.popup.search_focused = false;
    state.popup.caret_visible = false;
    state.popup.hovered = None;
    state.popup.group_prompt = None;
    state.popup.move_picker_open = false;
    state.popup.special_paste_open = false;
    state.popup.wheel_accum = 0;
    state.popup.scrollbar_dragging = false;
    state.popup.clear_preview_data();
    state.preview_bmp = None;
    let (w, h) = client_size(state.popup_hwnd);
    let keep: HashSet<ClipId> = state.popup.visible_thumb_ids(w, h).into_iter().collect();
    state.popup_thumbs.retain(|id, _| keep.contains(id));
    state.popup.thumb_dims.retain(|id, _| keep.contains(id));
    state.worker.send(WorkerJob::TrimMemory);
    sync_caret_timer(state);
    unsafe {
        ShowWindow(state.popup_hwnd.as_raw(), SW_HIDE);
        if IsWindowVisible(state.storage_hwnd.as_raw()) == 0
            && IsWindowVisible(state.settings_hwnd.as_raw()) == 0
            && IsWindowVisible(state.props_hwnd.as_raw()) == 0
            && IsWindowVisible(state.compare_hwnd.as_raw()) == 0
        {
            trim_working_set();
        }
    }
}

fn unregister_all_hotkeys(msg_hwnd: WindowHandle) {
    for id in [
        HOTKEY_ID,
        HOTKEY_ACTIVATE_2,
        HOTKEY_ACTIVATE_3,
        HOTKEY_TEXT_ONLY_PASTE,
        HOTKEY_SAVE_CLIPBOARD,
        HOTKEY_COPY_AND_SAVE,
    ] {
        unregister_global_hotkey(msg_hwnd, id);
    }
    for offset in 0..9 {
        unregister_global_hotkey(msg_hwnd, HOTKEY_BUFFER_BASE + offset);
    }
    for pos in 0..10 {
        unregister_global_hotkey(msg_hwnd, HOTKEY_LAST_TEN_BASE + pos);
    }
}

fn register_optional_hotkey(
    msg_hwnd: WindowHandle,
    id: i32,
    name: &str,
    raw: Option<&str>,
    status: &mut Vec<String>,
) {
    let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    match parse_global_hotkey(text) {
        Some(spec) => {
            let ok = register_global_hotkey(
                msg_hwnd,
                id,
                spec.modifiers | MOD_NOREPEAT,
                u32::from(spec.vk),
            )
            .is_ok();
            status.push(format!(
                "{name}: {} ({})",
                spec.label,
                if ok { "OK" } else { "in use" }
            ));
        }
        None => status.push(format!("{name}: invalid '{text}'")),
    }
}

fn register_all_hotkeys(
    msg_hwnd: WindowHandle,
    config: &AppConfig,
) -> (HotkeySpec, Option<String>, Vec<String>) {
    let primary = parse_global_hotkey(&config.hotkey).unwrap_or_default();
    let warning = try_register_hotkey(msg_hwnd, &primary);
    let mut status = Vec::new();

    register_optional_hotkey(
        msg_hwnd,
        HOTKEY_ACTIVATE_2,
        "Open (Alt 2)",
        config.extra_activate_slot(0),
        &mut status,
    );
    register_optional_hotkey(
        msg_hwnd,
        HOTKEY_ACTIVATE_3,
        "Open (Alt 3)",
        config.extra_activate_slot(1),
        &mut status,
    );
    register_optional_hotkey(
        msg_hwnd,
        HOTKEY_TEXT_ONLY_PASTE,
        "Text Only Paste",
        config.text_only_paste_hotkey.as_deref(),
        &mut status,
    );
    register_optional_hotkey(
        msg_hwnd,
        HOTKEY_SAVE_CLIPBOARD,
        "Save Clipboard",
        config.save_clipboard_hotkey.as_deref(),
        &mut status,
    );
    register_optional_hotkey(
        msg_hwnd,
        HOTKEY_COPY_AND_SAVE,
        "Copy & Save",
        config.copy_and_save_hotkey.as_deref(),
        &mut status,
    );
    for pos in 0..10 {
        let label = format!("Position {}", pos + 1);
        register_optional_hotkey(
            msg_hwnd,
            HOTKEY_LAST_TEN_BASE + pos as i32,
            &label,
            config.last_ten_slot(pos),
            &mut status,
        );
    }
    for (slot, cfg) in config.copy_buffers.iter().enumerate() {
        let ops = [
            ("Copy", cfg.copy_hotkey.as_deref(), 0),
            ("Paste", cfg.paste_hotkey.as_deref(), 1),
            ("Cut", cfg.cut_hotkey.as_deref(), 2),
        ];
        for (op_name, raw, op) in ops {
            let label = format!("Buffer {} {op_name}", slot + 1);
            register_optional_hotkey(
                msg_hwnd,
                HOTKEY_BUFFER_BASE + (slot as i32) * 3 + op,
                &label,
                raw,
                &mut status,
            );
        }
    }
    (primary, warning, status)
}

fn save_current_clipboard(state: &mut AppState) {
    match read_clipboard_clip(
        state.msg_hwnd,
        state.registered,
        now_unix_ms(),
        &state.config.format_policy(),
    ) {
        Ok(Some((raw, privacy))) => {
            state.worker.send(WorkerJob::Capture { raw, privacy });
            state.popup.status_hint = Some("Saved current clipboard".to_string());
        }
        _ => {
            state.popup.status_hint = Some("Clipboard is empty or excluded".to_string());
        }
    }
}

fn build_hotkeys_overview(state: &AppState) -> String {
    let mut lines = Vec::new();
    let main_status = state.hotkey_warning.as_deref().unwrap_or("registered");
    lines.push(format!(
        "Open Popup: {} ({main_status})",
        state.active_hotkey.label
    ));
    lines.push(String::new());
    lines.push("Registered Global Shortcuts & Buffers:".to_string());
    if state.extra_hotkey_status.is_empty() {
        lines.push("  (None set — configure in Settings → Shortcuts / Copy Buffers)".to_string());
    } else {
        for s in &state.extra_hotkey_status {
            lines.push(format!("  {s}"));
        }
    }
    lines.push(String::new());
    lines.push("Copy Buffers:".to_string());
    for (slot, buf) in state.copy_buffers.iter().enumerate() {
        let filled = if buf.is_some() { "filled" } else { "empty" };
        lines.push(format!("  Buffer {}: {filled}", slot + 1));
    }
    lines.push(String::new());
    let pk = &state.config.quick_paste_keys;
    fn show_key(s: &str) -> &str {
        if s.is_empty() { "unbound" } else { s }
    }
    lines.push("Popup Shortcuts:".to_string());
    lines.push("  Ctrl+1..9, 0 — Instant paste slot (Shift = plain)".to_string());
    lines.push(format!(
        "  {} — Preview · {} — Special Paste · {} — Paste Format",
        show_key(&pk.toggle_preview),
        show_key(&pk.special_paste),
        show_key(&pk.paste_format)
    ));
    lines.push(format!(
        "  {} — Compare 2 clips · {} — Properties / Edit",
        show_key(&pk.compare),
        show_key(&pk.properties)
    ));
    lines.push(format!(
        "  {} / {} / {} / {} — Groups, Move, Pin, Export",
        show_key(&pk.toggle_groups),
        show_key(&pk.move_to_group),
        show_key(&pk.toggle_pin),
        show_key(&pk.export_clip)
    ));
    lines.push(format!(
        "  {} / {} — New group · Ctrl+Drag — Upload files only",
        show_key(&pk.new_group_sel),
        show_key(&pk.new_group_empty)
    ));
    lines.push(String::new());
    lines.push(format!("Config: {}", state.config_path.display()));
    lines.join("\n")
}

fn open_group_prompt(state: &mut AppState, assign_clip: Option<ClipId>) {
    state.popup.move_picker_open = false;
    state.popup.group_prompt = Some(GroupPrompt {
        text: String::new(),
        assign_clip,
        rename_group: None,
    });
    state.popup.caret_visible = true;
    sync_caret_timer(state);
    invalidate(state.popup_hwnd);
}

fn open_rename_group_prompt(state: &mut AppState, gid: GroupId) {
    let current = state.popup.group_name(gid).unwrap_or("").to_string();
    state.popup.groups_open = true;
    state.popup.move_picker_open = false;
    state.popup.special_paste_open = false;
    state.popup.group_prompt = Some(GroupPrompt {
        text: current,
        assign_clip: None,
        rename_group: Some(gid),
    });
    state.popup.caret_visible = true;
    sync_caret_timer(state);
    let (w, h) = client_size(state.popup_hwnd);
    state.popup.clamp_selection(w, h);
    invalidate(state.popup_hwnd);
}

fn toggle_selected_pin(state: &mut AppState) {
    let Some(row) = state.popup.selected_row() else {
        return;
    };
    let id = row.id;
    let next = !row.pinned;
    if let Some(s) = state.summaries.get_mut(&id) {
        s.pinned = next;
    }
    state.index.set_pinned(id, next);
    state.worker.send(WorkerJob::SetClipPinned { id, pinned: next });
    refresh_popup_results(state);
    state.popup.status_hint = Some(if next {
        "Pinned to top".to_string()
    } else {
        "Unpinned".to_string()
    });
    invalidate(state.popup_hwnd);
}

fn open_properties_for_selected(state: &mut AppState) {
    let Some(row) = state.popup.selected_row().cloned() else {
        return;
    };
    state.props = PropertiesState {
        clip_id: Some(row.id),
        kind_label: row.kind.badge().to_string(),
        source_app: row.source_app,
        age_label: row.age_label,
        stored_bytes: row.size_bytes,
        raw_bytes: row.raw_size_bytes,
        formats_text: "Loading formats...".to_string(),
        pinned: row.pinned,
        group_id: row.group_id,
        groups: state.popup.groups.clone(),
        editable_text: None,
        editing_text: false,
        caret_visible: false,
        hovered: None,
        status: None,
    };
    state.worker.send(WorkerJob::LoadProperties(row.id));
    ensure_target(
        &mut state.props_rt,
        &state.d2d,
        state.props_hwnd,
        PROPERTIES_WIDTH,
        PROPERTIES_HEIGHT,
    );
    unsafe {
        ShowWindow(state.props_hwnd.as_raw(), SW_SHOW);
        SetForegroundWindow(state.props_hwnd.as_raw());
    }
    invalidate(state.props_hwnd);
}

fn save_properties(state: &mut AppState, paste_after: bool) {
    let Some(id) = state.props.clip_id else {
        return;
    };
    let pinned = state.props.pinned;
    let group_id = state.props.group_id;
    state.worker.send(WorkerJob::SetClipPinned { id, pinned });
    state.worker.send(WorkerJob::SetClipGroup { id, group_id });
    if let Some(s) = state.summaries.get_mut(&id) {
        s.pinned = pinned;
        s.group_id = group_id;
    }
    state.index.set_pinned(id, pinned);
    state.index.set_group(id, group_id);
    if let Some(new_text) = state.props.editable_text.clone() {
        state.worker.send(WorkerJob::UpdateClipText {
            id,
            new_text,
            paste_after,
            target_hwnd: state.last_foreground,
        });
    } else if paste_after {
        state.worker.send(WorkerJob::PreparePaste {
            id,
            plain_text: false,
            transform: None,
            target_hwnd: state.last_foreground,
            update_order: state.config.update_order_on_paste,
        });
    }
    state.props.editing_text = false;
    state.props.caret_visible = false;
    state.props.hovered = None;
    sync_caret_timer(state);
    refresh_popup_results(state);
    unsafe { ShowWindow(state.props_hwnd.as_raw(), SW_HIDE) };
}

fn sync_caret_timer(state: &AppState) {
    let active = state.popup.search_focused
        || state.popup.group_prompt.is_some()
        || state.settings.active_field.is_some()
        || state.storage.search_focused
        || state.props.editing_text;
    // SAFETY: Installs or clears timer on the owned message window.
    unsafe {
        if active {
            SetTimer(
                state.msg_hwnd.as_raw(),
                TIMER_CARET_BLINK,
                CARET_BLINK_MS,
                None,
            );
        } else {
            KillTimer(state.msg_hwnd.as_raw(), TIMER_CARET_BLINK);
        }
    }
}

fn reset_caret_blink(state: &mut AppState) {
    if state.popup.search_focused || state.popup.group_prompt.is_some() {
        state.popup.caret_visible = true;
    }
    if state.settings.active_field.is_some() {
        state.settings.caret_visible = true;
    }
    if state.storage.search_focused {
        state.storage.caret_visible = true;
    }
    if state.props.editing_text {
        state.props.caret_visible = true;
    }
    sync_caret_timer(state);
}

fn held_modifiers() -> u32 {
    let mut mods = 0u32;
    // SAFETY: `GetKeyState` queries the current thread's keyboard state.
    unsafe {
        if GetKeyState(i32::from(VK_CONTROL)) < 0 {
            mods |= MOD_CONTROL;
        }
        if GetKeyState(i32::from(VK_SHIFT)) < 0 {
            mods |= MOD_SHIFT;
        }
        if GetKeyState(i32::from(VK_MENU)) < 0 {
            mods |= MOD_ALT;
        }
        if GetKeyState(i32::from(VK_LWIN)) < 0 || GetKeyState(i32::from(VK_RWIN)) < 0 {
            mods |= MOD_WIN;
        }
    }
    mods
}

fn update_live_hotkey_preview(state: &mut AppState) {
    let mods = held_modifiers() | if state.settings.recording_win { MOD_WIN } else { 0 };
    state.settings.recording_live_label = format_modifier_prefix(mods)
        .unwrap_or_else(|| "Press key...".to_string());
    state.settings.hotkey_error = None;
}

fn cursor_client_point(hwnd: HWND) -> (f32, f32) {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: Valid `POINT` and window handle.
    unsafe {
        GetCursorPos(&mut pt);
        ScreenToClient(hwnd, &mut pt);
    }
    (pt.x as f32, pt.y as f32)
}

fn set_cursor(cursor_id: *const u16) {
    // SAFETY: Standard Win32 predefined cursor resource identifier.
    unsafe {
        let cursor = LoadCursorW(ptr::null_mut(), cursor_id);
        if !cursor.is_null() {
            SetCursor(cursor);
        }
    }
}

fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: `cbSize` matches `TRACKMOUSEEVENT` and `hwnd` is live.
    unsafe {
        TrackMouseEvent(&mut tme);
    }
}

fn show_storage(state: &mut AppState) {
    ensure_target(
        &mut state.storage_rt,
        &state.d2d,
        state.storage_hwnd,
        STORAGE_WIDTH,
        STORAGE_HEIGHT,
    );
    request_storage_refresh(state);
    unsafe {
        ShowWindow(state.storage_hwnd.as_raw(), SW_SHOW);
        SetForegroundWindow(state.storage_hwnd.as_raw());
    }
    invalidate(state.storage_hwnd);
}

fn request_storage_refresh(state: &AppState) {
    let sort = match state.storage.sort {
        StorageSortChoice::SizeDesc => StorageSort::SizeDesc,
        StorageSortChoice::LastUsedDesc => StorageSort::LastUsedDesc,
        StorageSortChoice::CreatedDesc => StorageSort::CreatedDesc,
    };
    let created_before_ms = state
        .storage
        .age_filter
        .older_than_ms()
        .map(|age| now_unix_ms().saturating_sub(age));
    let text_filter = (!state.storage.query.trim().is_empty()).then(|| state.storage.query.clone());
    state.worker.send(WorkerJob::LoadStorage(StorageQuery {
        kind: state.storage.chip.filter_kind(),
        min_size_bytes: state.storage.chip.min_bytes(),
        text_filter,
        created_before_ms,
        sort,
        limit: 500,
        offset: 0,
        ..StorageQuery::default()
    }));
}

fn flush_expired_deletes(state: &mut AppState) {
    let expired = state.undo.drain_expired(now_unix_ms());
    let mut ids = Vec::new();
    for batch in expired {
        ids.extend(batch.clip_ids);
    }
    if !ids.is_empty() {
        state.storage.busy = true;
        state.worker.send(WorkerJob::DeleteClips(ids));
    }
    if state.undo.pending_count() == 0 {
        state.storage.undo_count = 0;
        state.storage.undo_bytes = 0;
        state.popup.status_hint = state.hotkey_warning.clone();
        unsafe {
            KillTimer(state.msg_hwnd.as_raw(), TIMER_UNDO_FLUSH);
        }
        invalidate(state.popup_hwnd);
    }
    invalidate(state.storage_hwnd);
}

fn flush_all_pending_deletes(state: &mut AppState) {
    let expired = state.undo.drain_expired(i64::MAX);
    let mut ids = Vec::new();
    for batch in expired {
        ids.extend(batch.clip_ids);
    }
    if !ids.is_empty() {
        state.worker.send(WorkerJob::DeleteClips(ids));
    }
}

fn handle_worker_events(state: &mut AppState) {
    let events = state.worker.drain_events();
    for evt in events {
        match evt {
            WorkerEvent::InitialSummaries(list) => {
                state.summaries.clear();
                for s in &list {
                    state.summaries.insert(s.id, s.clone());
                }
                state.index.rebuild(&list);
                refresh_popup_results(state);
            }
            WorkerEvent::GroupsLoaded(groups) => {
                state.popup.groups = groups
                    .into_iter()
                    .map(|g| PopupGroup {
                        id: g.id,
                        name: g.name,
                        parent: g.parent,
                    })
                    .collect();
                state.popup.groups_open = state
                    .config
                    .groups_bar_open
                    .unwrap_or(!state.popup.groups.is_empty());
                let (w, h) = client_size(state.popup_hwnd);
                state.popup.clamp_selection(w, h);
                queue_visible_popup_thumbs(state);
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::GroupCreated {
                group,
                assigned_clip,
            } => {
                let name = group.name.clone();
                state.popup.groups.push(PopupGroup {
                    id: group.id,
                    name: group.name,
                    parent: group.parent,
                });
                if let Some(cid) = assigned_clip {
                    if let Some(s) = state.summaries.get_mut(&cid) {
                        s.group_id = Some(group.id);
                    }
                    state.index.set_group(cid, Some(group.id));
                    state.popup.active_group = Some(group.id);
                    state.popup.groups_open = true;
                    state.popup.status_hint = Some(format!("Moved to {name}"));
                } else {
                    state.popup.groups_open = true;
                    state.popup.status_hint = Some(format!("Created group {name}"));
                }
                refresh_popup_results(state);
            }
            WorkerEvent::GroupRenamed { id, name } => {
                if let Some(g) = state.popup.groups.iter_mut().find(|g| g.id == id) {
                    g.name = name.clone();
                }
                state.popup.status_hint = Some(format!("Renamed group to {name}"));
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::GroupDeleted(gid) => {
                let parent = state.popup.parent_of(gid);
                state.popup.groups.retain(|g| g.id != gid);
                for g in &mut state.popup.groups {
                    if g.parent == Some(gid) {
                        g.parent = parent;
                    }
                }
                for s in state.summaries.values_mut() {
                    if s.group_id == Some(gid) {
                        s.group_id = None;
                    }
                }
                state.index.clear_group(gid);
                if state.popup.active_group == Some(gid) {
                    state.popup.active_group = parent;
                }
                if state.popup.groups.is_empty() {
                    // Collapse the strip when the last group is gone so a redundant root pill does not linger.
                    state.popup.groups_open = false;
                    state.config.groups_bar_open = None;
                    let _ = state.config.save(&state.config_path);
                    let (w, h) = client_size(state.popup_hwnd);
                    state.popup.clamp_selection(w, h);
                    queue_visible_popup_thumbs(state);
                }
                refresh_popup_results(state);
                state.popup.status_hint = Some("Group removed (clips kept)".to_string());
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::ClipPinChanged { id, pinned } => {
                if let Some(s) = state.summaries.get_mut(&id) {
                    s.pinned = pinned;
                }
                state.index.set_pinned(id, pinned);
                refresh_popup_results(state);
            }
            WorkerEvent::ClipGroupChanged { id, group_id } => {
                if let Some(s) = state.summaries.get_mut(&id) {
                    s.group_id = group_id;
                }
                state.index.set_group(id, group_id);
                refresh_popup_results(state);
            }
            WorkerEvent::PropertiesLoaded { id, text, formats } => {
                if state.props.clip_id != Some(id) {
                    continue;
                }
                state.props.formats_text = if formats.is_empty() {
                    "None".to_string()
                } else {
                    formats
                        .iter()
                        .map(|f| {
                            format!(
                                "{} ({})",
                                f.format.as_str(),
                                format_bytes(f.stored_size_bytes)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                state.props.editable_text = text;
                state.props.editing_text = state.props.editable_text.is_some();
                if state.props.editing_text {
                    reset_caret_blink(state);
                }
                invalidate(state.props_hwnd);
            }
            WorkerEvent::ClipTextUpdated {
                summary,
                paste_after,
                target_hwnd,
            } => {
                let id = summary.id;
                state.summaries.insert(id, summary);
                let all: Vec<ClipSummary> = state.summaries.values().cloned().collect();
                state.index.rebuild(&all);
                refresh_popup_results(state);
                if paste_after {
                    state.worker.send(WorkerJob::PreparePaste {
                        id,
                        plain_text: true,
                        transform: None,
                        target_hwnd,
                        update_order: state.config.update_order_on_paste,
                    });
                }
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::ClipCaptured {
                summary,
                deduplicated,
                ephemeral_warning,
            } => {
                state.config.stats_copies = state.config.stats_copies.saturating_add(1);
                state.config.stats_trip_copies = state.config.stats_trip_copies.saturating_add(1);
                if deduplicated {
                    state.index.touch_last_used(summary.id, summary.last_used_at_ms);
                } else {
                    state.index.push(&summary);
                }
                state.summaries.insert(summary.id, summary);
                state.popup.status_hint = ephemeral_warning;
                refresh_popup_results(state);
            }
            WorkerEvent::PreviewLoaded {
                id,
                text,
                html,
                rtf,
                png_bytes,
                png_dims,
                formats,
            } => {
                if state.popup.preview_clip_id != Some(id) {
                    continue;
                }
                state.popup.preview_formats = formats
                    .iter()
                    .map(|f| format!("{} ({})", f.format.as_str(), format_bytes(f.stored_size_bytes)))
                    .collect();
                state.popup.preview_text_raw = text;
                state.popup.preview_html = html;
                state.popup.preview_rtf = rtf;
                state.preview_bmp = png_bytes.as_deref().and_then(|png| {
                    state
                        .popup_rt
                        .as_ref()
                        .and_then(|rt| create_bitmap_from_png(rt, png))
                });
                state.popup.preview_img_dims = state.preview_bmp.as_ref().and(png_dims);
                state.popup.apply_preview_mode();
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::TooltipLoaded {
                generation,
                id,
                text,
                png_bytes,
                png_dims,
            } => {
                if generation != state.tooltip_generation {
                    continue;
                }
                if unsafe { IsWindowVisible(state.popup_hwnd.as_raw()) } == 0 {
                    continue;
                }
                let Some((target_id, row_rect)) = state.hover_tooltip_target else {
                    continue;
                };
                if target_id != id || state.in_drag || state.in_menu || state.popup.scrollbar_dragging {
                    continue;
                }
                ensure_target(
                    &mut state.tooltip_rt,
                    &state.d2d,
                    state.tooltip_hwnd,
                    TOOLTIP_MIN_WIDTH,
                    TOOLTIP_MIN_HEIGHT,
                );
                let summary = state.summaries.get(&id);
                let app = summary
                    .and_then(|s| s.source_app.as_deref())
                    .unwrap_or("System");
                let age = summary
                    .map(|s| format_age(now_unix_ms(), s.last_used_at_ms))
                    .unwrap_or_default();
                let sz = summary
                    .map(|s| format_bytes(s.total_size_bytes))
                    .unwrap_or_default();

                let bmp = png_bytes.as_deref().and_then(|png| {
                    state
                        .tooltip_rt
                        .as_ref()
                        .and_then(|rt| create_bitmap_from_png(rt, png))
                });

                let (tip_w, tip_h, footer, body_text) = if let Some(ref b) = bmp {
                    // SAFETY: Valid bitmap created against `tooltip_rt`.
                    let bsz = unsafe { b.GetSize() };
                    let iw = bsz.width.max(1.0);
                    let ih = bsz.height.max(1.0);
                    let scale = (TOOLTIP_MAX_IMAGE_W / iw).min(TOOLTIP_MAX_IMAGE_H / ih).min(1.0);
                    let w = (iw * scale + TOOLTIP_PAD * 2.0 + 4.0)
                        .ceil()
                        .clamp(TOOLTIP_MIN_WIDTH, TOOLTIP_MAX_WIDTH);
                    let h = (ih * scale + TOOLTIP_PAD * 1.6 + 4.0 + TOOLTIP_FOOTER_HEIGHT)
                        .ceil()
                        .clamp(96.0, TOOLTIP_MAX_IMAGE_H + 46.0);
                    let dims_txt = png_dims
                        .map(|(pw, ph)| format!("{pw} × {ph} px · "))
                        .unwrap_or_default();
                    (w, h, format!("{dims_txt}{app} · {age} · {sz}"), None)
                } else {
                    let body = text
                        .or_else(|| summary.map(|s| s.preview.clone()))
                        .unwrap_or_default();
                    if body.is_empty() {
                        continue;
                    }
                    let (tw, th) = measure_wrapped_text_size(
                        &state.d2d,
                        &body,
                        TextStyle::BodyWrap,
                        TOOLTIP_MAX_WIDTH - TOOLTIP_PAD * 2.0,
                        TOOLTIP_MAX_TEXT_H,
                    );
                    let w = (tw + TOOLTIP_PAD * 2.0 + 8.0).clamp(TOOLTIP_MIN_WIDTH, TOOLTIP_MAX_WIDTH);
                    let h = (th + TOOLTIP_PAD * 1.6 + TOOLTIP_FOOTER_HEIGHT)
                        .clamp(TOOLTIP_MIN_HEIGHT, TOOLTIP_MAX_TEXT_H + 48.0);
                    (w, h, format!("{app} · {age} · {sz}"), Some(body))
                };

                state.tooltip_bmp = bmp;
                state.tooltip = TooltipState {
                    clip_id: Some(id),
                    text: body_text,
                    img_dims: png_dims,
                    footer,
                };

                let mut popup_rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                // SAFETY: Valid window handle query for anchor placement.
                unsafe {
                    GetWindowRect(state.popup_hwnd.as_raw(), &mut popup_rect);
                }
                let wi = tip_w.round() as i32;
                let hi = tip_h.round() as i32;
                let (x, y) = place_tooltip_beside_popup(
                    popup_rect,
                    row_rect.top,
                    wi,
                    hi,
                    state.popup.preview_open,
                );

                if let Some(rt) = &state.tooltip_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: wi.max(1) as u32,
                            height: hi.max(1) as u32,
                        });
                    }
                }
                unsafe {
                    SetWindowPos(
                        state.tooltip_hwnd.as_raw(),
                        HWND_TOPMOST,
                        x,
                        y,
                        wi,
                        hi,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    ShowWindow(state.tooltip_hwnd.as_raw(), SW_SHOWNOACTIVATE);
                }
                invalidate(state.tooltip_hwnd);
            }
            WorkerEvent::ThumbnailLoaded {
                id,
                png_bytes,
                upgraded_preview,
            } => {
                state.thumb_inflight.remove(&id);
                let popup_visible = unsafe { IsWindowVisible(state.popup_hwnd.as_raw()) } != 0;
                let storage_visible = unsafe { IsWindowVisible(state.storage_hwnd.as_raw()) } != 0;
                if popup_visible {
                    if state.popup_thumbs.len() >= MAX_POPUP_THUMBS {
                        let (w, h) = client_size(state.popup_hwnd);
                        let keep: HashSet<ClipId> =
                            state.popup.visible_thumb_ids(w, h).into_iter().collect();
                        state.popup_thumbs.retain(|cid, _| keep.contains(cid));
                        state.popup.thumb_dims.retain(|cid, _| keep.contains(cid));
                    }
                    if let Some(rt) = &state.popup_rt
                        && let Some(bmp) = create_bitmap_from_png(rt, &png_bytes)
                    {
                        // SAFETY: Valid bitmap created against `popup_rt`.
                        let sz = unsafe { bmp.GetSize() };
                        state
                            .popup
                            .thumb_dims
                            .insert(id, (sz.width.max(1.0) as u32, sz.height.max(1.0) as u32));
                        state.popup_thumbs.insert(id, bmp);
                    }
                }
                if storage_visible {
                    if state.storage_thumbs.len() >= MAX_STORAGE_THUMBS {
                        let (w, h) = client_size(state.storage_hwnd);
                        let keep: HashSet<ClipId> =
                            state.storage.visible_thumb_ids(w, h).into_iter().collect();
                        state.storage_thumbs.retain(|cid, _| keep.contains(cid));
                    }
                    if let Some(rt) = &state.storage_rt
                        && let Some(bmp) = create_bitmap_from_png(rt, &png_bytes)
                    {
                        state.storage_thumbs.insert(id, bmp);
                    }
                }
                if let Some(new_label) = upgraded_preview {
                    if let Some(s) = state.summaries.get_mut(&id) {
                        s.preview.clone_from(&new_label);
                    }
                    if let Some(r) = state.popup.rows.iter_mut().find(|r| r.id == id) {
                        r.preview.clone_from(&new_label);
                    }
                    if let Some(r) = state.storage.rows.iter_mut().find(|r| r.id == id) {
                        r.preview = new_label;
                    }
                }
                invalidate(state.popup_hwnd);
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::FullTextResults { generation, ids } => {
                if generation != state.fts_generation {
                    continue;
                }
                let now = now_unix_ms();
                state.popup.rows = ids
                    .into_iter()
                    .filter_map(|id| {
                        let s = state.summaries.get(&id)?;
                        Some(PopupRow {
                            id: s.id,
                            preview: s.preview.clone(),
                            source_app: s.source_app.clone().unwrap_or_else(|| "System".to_string()),
                            kind: s.kind,
                            size_bytes: s.total_size_bytes,
                            raw_size_bytes: s.raw_size_bytes,
                            age_label: format_age(now, s.last_used_at_ms),
                            pinned: s.pinned,
                            was_pasted: s.last_used_at_ms > s.created_at_ms,
                            group_id: s.group_id,
                        })
                    })
                    .collect();
                state.popup.selected = 0;
                state.popup.scroll_offset = 0;
                state.popup.status_hint = Some(format!("{} full-text match(es)", state.popup.rows.len()));
                request_selected_preview(state);
                queue_visible_popup_thumbs(state);
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::RegexResults {
                generation,
                ids,
                error,
            } => {
                if generation != state.fts_generation {
                    continue;
                }
                if let Some(err) = error {
                    state.popup.rows.clear();
                    state.popup.status_hint = Some(err);
                    invalidate(state.popup_hwnd);
                    continue;
                }
                let now = now_unix_ms();
                state.popup.rows = ids
                    .into_iter()
                    .filter_map(|id| {
                        let s = state.summaries.get(&id)?;
                        Some(PopupRow {
                            id: s.id,
                            preview: s.preview.clone(),
                            source_app: s.source_app.clone().unwrap_or_else(|| "System".to_string()),
                            kind: s.kind,
                            size_bytes: s.total_size_bytes,
                            raw_size_bytes: s.raw_size_bytes,
                            age_label: format_age(now, s.last_used_at_ms),
                            pinned: s.pinned,
                            was_pasted: s.last_used_at_ms > s.created_at_ms,
                            group_id: s.group_id,
                        })
                    })
                    .collect();
                state.popup.selected = 0;
                state.popup.scroll_offset = 0;
                state.popup.status_hint = Some(format!("{} regex match(es)", state.popup.rows.len()));
                request_selected_preview(state);
                queue_visible_popup_thumbs(state);
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::StorageLoaded { rows, summary } => {
                state.storage.sqlite_bytes = summary.sqlite_bytes;
                state.storage.external_blob_bytes = summary.external_blob_bytes;
                state.storage.total_clips = summary.clip_count;
                let now = now_unix_ms();
                state.storage.rows = rows
                    .into_iter()
                    .map(|r| StorageRow {
                        id: r.id,
                        preview: r.preview,
                        source_app: r.source_app.unwrap_or_else(|| "System".to_string()),
                        kind: r.kind,
                        size_bytes: r.total_size_bytes,
                        raw_size_bytes: r.raw_size_bytes,
                        date_label: format_age(now, r.created_at_ms),
                        pinned: r.pinned,
                    })
                    .collect();
                state.storage.busy = false;
                queue_visible_storage_thumbs(state);
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::FormatsMetaLoaded { id, formats } => {
                if state.storage.expanded == Some(id) {
                    state.storage.expanded_detail = formats
                        .into_iter()
                        .map(|f| {
                            format!(
                                "{} {} ({}{})",
                                f.format.as_str(),
                                format_bytes(f.stored_size_bytes),
                                if f.external { "external" } else { "sqlite" },
                                if matches!(f.codec, diptych_core::StoredCodec::Zstd) {
                                    ", zstd"
                                } else {
                                    ""
                                }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("  ·  ");
                    invalidate(state.storage_hwnd);
                }
            }
            WorkerEvent::PasteReady {
                target_hwnd,
                formats,
            } => {
                state.config.stats_pastes = state.config.stats_pastes.saturating_add(1);
                state.config.stats_trip_pastes = state.config.stats_trip_pastes.saturating_add(1);
                hide_popup(state);
                let _ = write_clipboard_formats(state.msg_hwnd, state.registered, &formats);
                send_paste_for_target(state, target_hwnd);
            }
            WorkerEvent::CopyReady { formats } => {
                let _ = write_clipboard_formats(state.msg_hwnd, state.registered, &formats);
                state.popup.status_hint = Some("Copied to clipboard".to_string());
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::BufferLoaded { slot, formats } => {
                if slot < state.copy_buffers.len() {
                    state.copy_buffers[slot] = Some(formats);
                    state.popup.status_hint = Some(format!("Saved clip to Buffer {}", slot + 1));
                    invalidate(state.popup_hwnd);
                }
            }
            WorkerEvent::CompareLoaded {
                left_id,
                right_id,
                left_text,
                right_text,
            } => {
                let (lines, added, removed) = compute_line_diff(&left_text, &right_text);
                state.compare = CompareState {
                    left_label: format!("#{}", left_id.0),
                    right_label: format!("#{}", right_id.0),
                    lines,
                    added,
                    removed,
                    scroll_px: 0.0,
                };
                ensure_target(
                    &mut state.compare_rt,
                    &state.d2d,
                    state.compare_hwnd,
                    COMPARE_WIDTH,
                    COMPARE_HEIGHT,
                );
                unsafe {
                    ShowWindow(state.compare_hwnd.as_raw(), SW_SHOW);
                    SetForegroundWindow(state.compare_hwnd.as_raw());
                }
                invalidate(state.compare_hwnd);
            }
            WorkerEvent::DeleteComplete { report, summary } => {
                state.storage.busy = false;
                state.storage.sqlite_bytes = summary.sqlite_bytes;
                state.storage.external_blob_bytes = summary.external_blob_bytes;
                state.storage.total_clips = summary.clip_count;
                state.storage.status_message = Some(format!(
                    "Deleted {} clip(s); freed {} external blob(s)",
                    report.deleted_clips,
                    report.pending_external_paths.len()
                ));
                request_storage_refresh(state);
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::PasteFormatsLoaded {
                id,
                formats,
                has_synthesized_dib,
            } => {
                let mut choices: Vec<(FormatId, String)> = formats
                    .into_iter()
                    .map(|m| {
                        let label = format!(
                            "{} ({})",
                            m.format.as_str(),
                            format_bytes(m.stored_size_bytes)
                        );
                        (m.format, label)
                    })
                    .collect();
                if has_synthesized_dib {
                    choices.push((
                        FormatId::new(FormatId::DIB),
                        "CF_DIB (synthesized from PNG)".to_string(),
                    ));
                }
                if choices.is_empty() {
                    state.popup.status_hint = Some("No stored formats available".to_string());
                    invalidate(state.popup_hwnd);
                } else {
                    state.pending_format_picker = Some((id, choices));
                }
            }
            WorkerEvent::DatabaseRestored(msg) => {
                hide_hover_tooltip(state);
                state.popup_thumbs.clear();
                state.storage_thumbs.clear();
                state.preview_bmp = None;
                state.thumb_inflight.clear();
                state.popup.clear_multi_select();
                state.popup.status_hint = Some(msg.clone());
                state.storage.status_message = Some(msg);
                invalidate(state.popup_hwnd);
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::StatsLoaded {
                clip_count,
                pinned_count,
                group_count,
                sqlite_bytes,
                external_blob_bytes,
                external_blob_count,
            } => {
                state.settings.stats_clip_count = clip_count;
                state.settings.stats_pinned_count = pinned_count;
                state.settings.stats_group_count = group_count;
                state.settings.stats_sqlite_bytes = sqlite_bytes;
                state.settings.stats_external_bytes = external_blob_bytes;
                state.settings.stats_external_files = external_blob_count;
                state.settings.stats_copies = state.config.stats_copies;
                state.settings.stats_pastes = state.config.stats_pastes;
                state.settings.stats_trip_copies = state.config.stats_trip_copies;
                state.settings.stats_trip_pastes = state.config.stats_trip_pastes;
                invalidate(state.settings_hwnd);
            }
            WorkerEvent::Status(msg) => {
                state.popup.status_hint = Some(msg.clone());
                state.storage.status_message = Some(msg);
                invalidate(state.popup_hwnd);
                invalidate(state.storage_hwnd);
            }
            WorkerEvent::Error(err) => {
                state.popup.status_hint = Some(err.clone());
                state.storage.status_message = Some(err);
                state.storage.busy = false;
                invalidate(state.popup_hwnd);
                invalidate(state.storage_hwnd);
            }
        }
    }
}

fn track_row_context_menu(
    hwnd: HWND,
    snap: &RowMenuSnapshot,
) -> Option<RowMenuAction> {
    // SAFETY: Standard Win32 menu construction; attached submenus are freed with `menu`.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        let add = |target, id: usize, text: &str, flags: u32| {
            let wide = to_wide_null(text);
            AppendMenuW(target, flags, id, wide.as_ptr());
        };
        let add_sub = |parent, sub, text: &str| {
            let wide = to_wide_null(text);
            AppendMenuW(parent, MF_POPUP, sub as usize, wide.as_ptr());
        };

        let count = snap.ids.len();
        if count > 0 {
            let single = count == 1;
            let paste_label = if single {
                "Paste\tEnter".to_string()
            } else {
                format!("Paste {count} Selected (Joined)\tEnter")
            };
            add(menu, ROW_MENU_PASTE, &paste_label, MF_STRING);
            add(
                menu,
                ROW_MENU_PASTE_PLAIN,
                "Paste Plain Text\tShift+Enter",
                MF_STRING | if single { 0 } else { MF_GRAYED },
            );

            let special = CreatePopupMenu();
            if !special.is_null() {
                for (idx, (label, _)) in MENU_TRANSFORMS.iter().enumerate() {
                    add(
                        special,
                        ROW_MENU_TRANSFORM_BASE + idx,
                        label,
                        MF_STRING | if single { 0 } else { MF_GRAYED },
                    );
                }
                AppendMenuW(special, MF_SEPARATOR, 0, ptr::null());
                add(
                    special,
                    ROW_MENU_HTML_PLAIN,
                    "HTML as Plain Text",
                    MF_STRING | if single { 0 } else { MF_GRAYED },
                );
                add(
                    special,
                    ROW_MENU_IMG_HTML,
                    "Image as HTML <img>",
                    MF_STRING | if single { 0 } else { MF_GRAYED },
                );
                add(
                    special,
                    ROW_MENU_STITCH_H,
                    "Stitch Images Horizontally",
                    MF_STRING | if count >= 2 { 0 } else { MF_GRAYED },
                );
                add(
                    special,
                    ROW_MENU_STITCH_V,
                    "Stitch Images Vertically",
                    MF_STRING | if count >= 2 { 0 } else { MF_GRAYED },
                );
                add_sub(menu, special, "Special Paste");
            }
            add(
                menu,
                ROW_MENU_PASTE_FORMAT,
                "Paste Format...\tAlt+F",
                MF_STRING | if single { 0 } else { MF_GRAYED },
            );
            add(
                menu,
                ROW_MENU_COPY,
                "Copy to Clipboard\tCtrl+C",
                MF_STRING | if single { 0 } else { MF_GRAYED },
            );
            let buffers = CreatePopupMenu();
            if !buffers.is_null() {
                for slot in 0..3 {
                    add(
                        buffers,
                        ROW_MENU_BUF_SAVE_BASE + slot,
                        &format!("Save to Buffer {}", slot + 1),
                        MF_STRING | if single { 0 } else { MF_GRAYED },
                    );
                }
                AppendMenuW(buffers, MF_SEPARATOR, 0, ptr::null());
                for (slot, &filled) in snap.buffers_populated.iter().enumerate() {
                    let label = if filled {
                        format!("Paste Buffer {}", slot + 1)
                    } else {
                        format!("Paste Buffer {} (empty)", slot + 1)
                    };
                    add(
                        buffers,
                        ROW_MENU_BUF_PASTE_BASE + slot,
                        &label,
                        MF_STRING | if filled { 0 } else { MF_GRAYED },
                    );
                }
                add_sub(menu, buffers, "Copy Buffers");
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(
                menu,
                ROW_MENU_PIN,
                if snap.pinned {
                    "Unpin\tCtrl+P"
                } else {
                    "Pin to Top\tCtrl+P"
                },
                MF_STRING
                    | if !single {
                        MF_GRAYED
                    } else if snap.pinned {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
            );

            let groups = CreatePopupMenu();
            if !groups.is_null() {
                add(
                    groups,
                    ROW_MENU_VIEW_GROUPS,
                    "View Groups\tCtrl+G",
                    MF_STRING
                        | if snap.groups_open {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        },
                );
                add(
                    groups,
                    ROW_MENU_NEW_GROUP_SEL,
                    "New Group from Selection...\tF7",
                    MF_STRING | if single { 0 } else { MF_GRAYED },
                );
                let rename_target = snap
                    .active_group
                    .or(if single { snap.current_group } else { None });
                add(
                    groups,
                    ROW_MENU_RENAME_GROUP,
                    "Rename Group...",
                    MF_STRING | if rename_target.is_some() { 0 } else { MF_GRAYED },
                );
                if single && !snap.groups.is_empty() {
                    AppendMenuW(groups, MF_SEPARATOR, 0, ptr::null());
                    if snap.current_group.is_some() {
                        add(groups, ROW_MENU_REMOVE_GROUP, "Remove from Group", MF_STRING);
                    }
                    for (idx, g) in snap.groups.iter().enumerate() {
                        let checked = if snap.current_group == Some(g.id) {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                        add(
                            groups,
                            ROW_MENU_GROUP_BASE + idx,
                            &format!("Move to: {}", g.name),
                            MF_STRING | checked,
                        );
                    }
                }
                add_sub(menu, groups, "Groups");
            }

            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(
                menu,
                ROW_MENU_COMPARE,
                "Compare Selected\tAlt+D",
                MF_STRING | if count >= 2 { 0 } else { MF_GRAYED },
            );
            add(
                menu,
                ROW_MENU_PROPERTIES,
                "Properties / Edit...\tAlt+Enter",
                MF_STRING | if single { 0 } else { MF_GRAYED },
            );
            add(
                menu,
                ROW_MENU_EXPORT,
                "Export to Downloads\tCtrl+S",
                MF_STRING | if single { 0 } else { MF_GRAYED },
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            let del_label = if single {
                "Delete\tDel".to_string()
            } else {
                format!("Delete {count} Selected\tDel")
            };
            add(menu, ROW_MENU_DELETE, &del_label, MF_STRING);
        } else {
            add(
                menu,
                ROW_MENU_VIEW_GROUPS,
                "Show Groups\tCtrl+G",
                MF_STRING
                    | if snap.groups_open {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
            );
            add(
                menu,
                ROW_MENU_NEW_GROUP_EMPTY,
                "New Empty Group...\tCtrl+F7",
                MF_STRING,
            );
            add(
                menu,
                ROW_MENU_TOGGLE_PREVIEW,
                if snap.preview_open {
                    "Hide Preview\tF3"
                } else {
                    "Show Preview\tF3"
                },
                MF_STRING,
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
            add(menu, ROW_MENU_STORAGE, "Storage Manager...", MF_STRING);
            add(menu, ROW_MENU_SETTINGS, "Settings...", MF_STRING);
        }

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        DestroyMenu(menu);

        match cmd {
            0 => None,
            ROW_MENU_PASTE => Some(RowMenuAction::Paste),
            ROW_MENU_PASTE_PLAIN => Some(RowMenuAction::PastePlain),
            ROW_MENU_PASTE_FORMAT => Some(RowMenuAction::PasteFormat),
            ROW_MENU_HTML_PLAIN => Some(RowMenuAction::SpecialMode(SpecialPasteMode::HtmlAsPlainText)),
            ROW_MENU_IMG_HTML => Some(RowMenuAction::SpecialMode(SpecialPasteMode::ImageAsHtmlImg)),
            ROW_MENU_STITCH_H => Some(RowMenuAction::SpecialMode(SpecialPasteMode::StitchHorizontal)),
            ROW_MENU_STITCH_V => Some(RowMenuAction::SpecialMode(SpecialPasteMode::StitchVertical)),
            ROW_MENU_COPY => Some(RowMenuAction::CopyOnly),
            ROW_MENU_PIN => Some(RowMenuAction::TogglePin),
            ROW_MENU_VIEW_GROUPS => Some(RowMenuAction::ToggleGroupsBar),
            ROW_MENU_NEW_GROUP_SEL => Some(RowMenuAction::NewGroupFromSelection),
            ROW_MENU_NEW_GROUP_EMPTY => Some(RowMenuAction::NewEmptyGroup),
            ROW_MENU_RENAME_GROUP => snap
                .active_group
                .or(if snap.ids.len() == 1 {
                    snap.current_group
                } else {
                    None
                })
                .map(RowMenuAction::RenameGroup),
            ROW_MENU_REMOVE_GROUP => Some(RowMenuAction::SetGroup(None)),
            id if (ROW_MENU_BUF_SAVE_BASE..ROW_MENU_BUF_SAVE_BASE + 3).contains(&id) => {
                Some(RowMenuAction::SaveToBuffer(id - ROW_MENU_BUF_SAVE_BASE))
            }
            id if (ROW_MENU_BUF_PASTE_BASE..ROW_MENU_BUF_PASTE_BASE + 3).contains(&id) => {
                Some(RowMenuAction::PasteFromBuffer(id - ROW_MENU_BUF_PASTE_BASE))
            }
            ROW_MENU_COMPARE => Some(RowMenuAction::Compare),
            ROW_MENU_PROPERTIES => Some(RowMenuAction::Properties),
            ROW_MENU_EXPORT => Some(RowMenuAction::Export),
            ROW_MENU_DELETE => Some(RowMenuAction::Delete),
            ROW_MENU_TOGGLE_PREVIEW => Some(RowMenuAction::TogglePreview),
            ROW_MENU_STORAGE => Some(RowMenuAction::OpenStorage),
            ROW_MENU_SETTINGS => Some(RowMenuAction::OpenSettings),
            id if (ROW_MENU_TRANSFORM_BASE..ROW_MENU_TRANSFORM_BASE + MENU_TRANSFORMS.len())
                .contains(&id) =>
            {
                let (_, transform) = MENU_TRANSFORMS[id - ROW_MENU_TRANSFORM_BASE];
                Some(RowMenuAction::SpecialPaste(transform))
            }
            id if (ROW_MENU_GROUP_BASE..ROW_MENU_GROUP_BASE + snap.groups.len()).contains(&id) => {
                Some(RowMenuAction::SetGroup(Some(
                    snap.groups[id - ROW_MENU_GROUP_BASE].id,
                )))
            }
            _ => None,
        }
    }
}

fn execute_row_menu_action(state: &mut AppState, action: RowMenuAction, snap: &RowMenuSnapshot) {
    match action {
        RowMenuAction::Paste => {
            if snap.ids.len() >= 2 {
                state.worker.send(WorkerJob::PrepareMultiPaste {
                    ids: snap.ids.clone(),
                    separator: state.config.resolved_multi_paste_separator(),
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            } else if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::PreparePaste {
                    id,
                    plain_text: false,
                    transform: None,
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            }
        }
        RowMenuAction::PastePlain => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::PreparePaste {
                    id,
                    plain_text: true,
                    transform: None,
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            }
        }
        RowMenuAction::PasteFormat => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::LoadPasteFormats(id));
            }
        }
        RowMenuAction::SpecialPaste(transform) => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::PreparePaste {
                    id,
                    plain_text: true,
                    transform: Some(transform),
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            }
        }
        RowMenuAction::SpecialMode(mode) => {
            if !snap.ids.is_empty() {
                state.worker.send(WorkerJob::PrepareSpecialPaste {
                    ids: snap.ids.clone(),
                    mode,
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            }
        }
        RowMenuAction::CopyOnly => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::CopyOnly { id });
            }
        }
        RowMenuAction::SaveToBuffer(slot) => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::CopyToBuffer { id, slot });
            }
        }
        RowMenuAction::PasteFromBuffer(slot) => {
            if let Some(formats) = state.copy_buffers.get(slot).and_then(Clone::clone) {
                let target = state.last_foreground;
                let _ = write_clipboard_formats(state.msg_hwnd, state.registered, &formats);
                send_paste_for_target(state, target);
            }
        }
        RowMenuAction::TogglePin => toggle_selected_pin(state),
        RowMenuAction::ToggleGroupsBar => {
            state.popup.groups_open = !state.popup.groups_open;
            state.config.groups_bar_open = Some(state.popup.groups_open);
            let _ = state.config.save(&state.config_path);
            state.popup.move_picker_open = false;
            state.popup.group_prompt = None;
            let (w, h) = client_size(state.popup_hwnd);
            state.popup.clamp_selection(w, h);
            queue_visible_popup_thumbs(state);
            invalidate(state.popup_hwnd);
        }
        RowMenuAction::NewGroupFromSelection => open_group_prompt(state, snap.primary_id),
        RowMenuAction::NewEmptyGroup => open_group_prompt(state, None),
        RowMenuAction::RenameGroup(gid) => open_rename_group_prompt(state, gid),
        RowMenuAction::SetGroup(gid) => {
            if let Some(cid) = snap.primary_id {
                state.worker.send(WorkerJob::SetClipGroup {
                    id: cid,
                    group_id: gid,
                });
                let msg = match gid.and_then(|id| state.popup.group_name(id)) {
                    Some(name) => format!("Moved to {name}"),
                    None => "Removed from group".to_string(),
                };
                state.popup.status_hint = Some(msg);
                invalidate(state.popup_hwnd);
            }
        }
        RowMenuAction::Compare => {
            if snap.ids.len() >= 2 {
                state.worker.send(WorkerJob::LoadCompare {
                    left: snap.ids[0],
                    right: snap.ids[1],
                });
            }
        }
        RowMenuAction::Properties => open_properties_for_selected(state),
        RowMenuAction::Export => {
            if let Some(id) = snap.primary_id {
                state.worker.send(WorkerJob::ExportClip(id));
            }
        }
        RowMenuAction::Delete => {
            if state.config.confirm_delete {
                state.pending_delete_confirm = true;
            } else {
                delete_selected_popup_clip(state);
            }
        }
        RowMenuAction::TogglePreview => toggle_preview_pane(state),
        RowMenuAction::OpenStorage => show_storage(state),
        RowMenuAction::OpenSettings => open_settings(state),
    }
}

fn track_group_pill_menu(hwnd: HWND, name: &str) -> Option<bool> {
    // SAFETY: Standard Win32 popup menu construction and cleanup. Returns `Some(true)` to rename, `Some(false)` to delete.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        let rename_w = to_wide_null(&format!("Rename \"{name}\"..."));
        let delete_w = to_wide_null(&format!("Delete \"{name}\""));
        AppendMenuW(menu, MF_STRING, 1, rename_w.as_ptr());
        AppendMenuW(menu, MF_STRING, 2, delete_w.as_ptr());
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        DestroyMenu(menu);
        match cmd {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }
}

fn track_format_picker_menu(hwnd: HWND, choices: &[(FormatId, String)]) -> Option<FormatId> {
    // SAFETY: Standard Win32 popup menu construction and cleanup.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (idx, (_, label)) in choices.iter().enumerate() {
            let wide = to_wide_null(label);
            AppendMenuW(menu, MF_STRING, idx + 1, wide.as_ptr());
        }
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        ) as usize;
        DestroyMenu(menu);
        (cmd >= 1 && cmd <= choices.len()).then(|| choices[cmd - 1].0.clone())
    }
}

fn show_tray_menu(state: &mut AppState) {
    // SAFETY: Standard Win32 popup menu construction and cleanup.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, text: &str, flags: u32| {
            let wide = to_wide_null(text);
            AppendMenuW(menu, flags, id, wide.as_ptr());
        };
        let open_label = format!("Open Diptych ({})", state.active_hotkey.label);
        add(MENU_OPEN, &open_label, MF_STRING);
        add(MENU_STORAGE, "Storage Manager...", MF_STRING);
        add(MENU_SETTINGS, "Settings...", MF_STRING);
        add(MENU_HOTKEYS, "Global Hotkeys...", MF_STRING);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(
            MENU_PAUSE,
            "Pause Capture",
            MF_STRING | if state.paused { MF_CHECKED } else { MF_UNCHECKED },
        );
        add(MENU_SAVE_CURRENT, "Save Current Clipboard", MF_STRING);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(
            MENU_THEME_SYSTEM,
            "Theme: System",
            MF_STRING
                | if state.theme_mode == ThemeMode::System {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
        );
        add(
            MENU_THEME_DARK,
            "Theme: Dark",
            MF_STRING
                | if state.theme_mode == ThemeMode::Dark {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
        );
        add(
            MENU_THEME_LIGHT,
            "Theme: Light",
            MF_STRING
                | if state.theme_mode == ThemeMode::Light {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
        );
        add(MENU_RETENTION, "Run Retention Now", MF_STRING);
        add(MENU_DELETE_UNUSED, "Delete Unused Clips", MF_STRING);
        add(MENU_BACKUP_DB, "Backup Database", MF_STRING);
        add(MENU_RESTORE_DB, "Restore Database...", MF_STRING);
        add(MENU_COMPACT_DB, "Compact Database", MF_STRING);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(MENU_QUIT, "Quit", MF_STRING);

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(state.msg_hwnd.as_raw());
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            state.msg_hwnd.as_raw(),
            ptr::null(),
        );
        DestroyMenu(menu);
    }
}

fn apply_theme_change(state: &AppState) {
    let dark = active_palette(state).is_dark;
    apply_dwm_chrome(state.popup_hwnd.0, dark);
    apply_dwm_chrome(state.storage_hwnd.0, dark);
    apply_dwm_chrome(state.settings_hwnd.0, dark);
    apply_dwm_chrome(state.props_hwnd.0, dark);
    apply_dwm_chrome(state.compare_hwnd.0, dark);
    apply_dwm_chrome(state.tooltip_hwnd.0, dark);
    invalidate(state.popup_hwnd);
    invalidate(state.storage_hwnd);
    invalidate(state.settings_hwnd);
    invalidate(state.props_hwnd);
    invalidate(state.compare_hwnd);
    invalidate(state.tooltip_hwnd);
}

fn client_size(hwnd: WindowHandle) -> (f32, f32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClientRect(hwnd.as_raw(), &mut rect);
    }
    ((rect.right - rect.left).max(1) as f32, (rect.bottom - rect.top).max(1) as f32)
}

fn invalidate(hwnd: WindowHandle) {
    if !hwnd.is_null() {
        unsafe {
            InvalidateRect(hwnd.as_raw(), ptr::null(), 0);
        }
    }
}

fn format_age(now_ms: i64, then_ms: i64) -> String {
    let diff_s = (now_ms - then_ms).max(0) / 1000;
    if diff_s < 60 {
        "now".to_string()
    } else if diff_s < 3600 {
        format!("{}m", diff_s / 60)
    } else if diff_s < 86_400 {
        format!("{}h", diff_s / 3600)
    } else {
        format!("{}d", diff_s / 86_400)
    }
}

fn lparam_point(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam as u32 & 0xffff) as i16;
    let y = ((lparam as u32 >> 16) & 0xffff) as i16;
    (f32::from(x), f32::from(y))
}

unsafe extern "system" fn msg_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            with_app(|state| {
                let pending_slot = state.pending_copy_buffer.take();
                if state.paused && pending_slot.is_none() {
                    return;
                }
                let now = now_unix_ms();
                if pending_slot.is_none()
                    && state.config.ignore_debounce_ms > 0
                    && now.saturating_sub(state.last_capture_ms)
                        < state.config.ignore_debounce_ms as i64
                {
                    return;
                }
                if let Ok(Some((raw, privacy))) = read_clipboard_clip(
                    state.msg_hwnd,
                    state.registered,
                    now,
                    &state.config.format_policy(),
                ) {
                    state.last_capture_ms = now;
                    if let Some(slot) = pending_slot
                        && slot < state.copy_buffers.len()
                    {
                        let copied: Vec<(FormatId, Vec<u8>)> = raw
                            .formats
                            .iter()
                            .map(|f| (f.format.clone(), f.data.clone()))
                            .collect();
                        if !copied.is_empty() {
                            state.copy_buffers[slot] = Some(copied);
                            state.popup.status_hint =
                                Some(format!("Copied to Buffer {}", slot + 1));
                            invalidate(state.popup_hwnd);
                        }
                    }
                    if !state.paused {
                        state.worker.send(WorkerJob::Capture { raw, privacy });
                    }
                }
            });
            0
        }
        WM_POWERBROADCAST => {
            let ev = wparam as u32;
            if ev == PBT_APMRESUMEAUTOMATIC || ev == PBT_APMRESUMESUSPEND {
                with_app(|state| {
                    remove_clipboard_listener(state.msg_hwnd);
                    let _ = add_clipboard_listener(state.msg_hwnd);
                });
            }
            1
        }
        WM_HOTKEY => {
            let hk_id = wparam as i32;
            if matches!(hk_id, HOTKEY_ID | HOTKEY_ACTIVATE_2 | HOTKEY_ACTIVATE_3) {
                with_app(|state| {
                    if state.settings.is_recording() {
                        return;
                    }
                    // SAFETY: Pure visibility query on owned popup window.
                    let visible = unsafe { IsWindowVisible(state.popup_hwnd.as_raw()) } != 0;
                    if state.config.hide_on_hotkey_if_visible && visible {
                        hide_popup(state);
                    } else {
                        show_popup(state, state.config.placement.into());
                    }
                });
            } else if hk_id == HOTKEY_TEXT_ONLY_PASTE {
                with_app(|state| {
                    if state.settings.is_recording() {
                        return;
                    }
                    let target = WindowHandle::from_raw(unsafe { GetForegroundWindow() });
                    if let Ok(Some((raw, _))) = read_clipboard_clip(
                        state.msg_hwnd,
                        state.registered,
                        now_unix_ms(),
                        &state.config.format_policy(),
                    ) && let Some(uni) = raw
                        .formats
                        .into_iter()
                        .find(|f| f.format.as_str() == FormatId::UNICODE_TEXT)
                    {
                        let plain = vec![(FormatId::new(FormatId::UNICODE_TEXT), uni.data)];
                        let _ = write_clipboard_formats(state.msg_hwnd, state.registered, &plain);
                        state.config.stats_pastes = state.config.stats_pastes.saturating_add(1);
                        state.config.stats_trip_pastes =
                            state.config.stats_trip_pastes.saturating_add(1);
                        send_paste_for_target(state, target);
                    }
                });
            } else if hk_id == HOTKEY_SAVE_CLIPBOARD {
                with_app(|state| {
                    if !state.settings.is_recording() {
                        save_current_clipboard(state);
                        invalidate(state.popup_hwnd);
                    }
                });
            } else if hk_id == HOTKEY_COPY_AND_SAVE {
                with_app(|state| {
                    if state.settings.is_recording() {
                        return;
                    }
                    if let Some(spec) = parse_key_combo("Ctrl+C") {
                        let _ = send_key_combo(spec.modifiers, spec.vk);
                    }
                    unsafe {
                        SetTimer(
                            state.msg_hwnd.as_raw(),
                            TIMER_COPY_AND_SAVE,
                            COPY_AND_SAVE_DELAY_MS,
                            None,
                        );
                    }
                });
            } else if (HOTKEY_LAST_TEN_BASE..HOTKEY_LAST_TEN_BASE + 10).contains(&hk_id) {
                let pos = (hk_id - HOTKEY_LAST_TEN_BASE) as usize;
                with_app(|state| {
                    if state.settings.is_recording() {
                        return;
                    }
                    let target = WindowHandle::from_raw(unsafe { GetForegroundWindow() });
                    let group = if state.config.last_ten_use_active_group {
                        state.popup.active_group
                    } else {
                        None
                    };
                    let hits = state.index.search_in_group("", group, 10);
                    let Some(id) = hits.hits.get(pos).map(|h| h.id) else {
                        return;
                    };
                    if state.config.last_ten_send_paste {
                        state.worker.send(WorkerJob::PreparePaste {
                            id,
                            plain_text: false,
                            transform: None,
                            target_hwnd: target,
                            update_order: state.config.last_ten_update_order,
                        });
                    } else {
                        state.worker.send(WorkerJob::CopyOnly { id });
                        if state.config.last_ten_update_order {
                            state.worker.send(WorkerJob::TouchClips(vec![id]));
                        }
                    }
                });
            } else if (HOTKEY_BUFFER_BASE..HOTKEY_BUFFER_BASE + 9).contains(&hk_id) {
                let idx = (hk_id - HOTKEY_BUFFER_BASE) as usize;
                let slot = idx / 3;
                let op = idx % 3;
                with_app(|state| {
                    if state.settings.is_recording() {
                        return;
                    }
                    let fg = unsafe { GetForegroundWindow() };
                    let target = WindowHandle::from_raw(fg);
                    match op {
                        0 | 2 => {
                            state.pending_copy_buffer = Some(slot);
                            let combo = if op == 0 { "Ctrl+C" } else { "Ctrl+X" };
                            if let Some(spec) = parse_key_combo(combo) {
                                let _ = send_key_combo(spec.modifiers, spec.vk);
                            }
                        }
                        1 => {
                            if let Some(formats) = state.copy_buffers[slot].clone() {
                                let _ = write_clipboard_formats(
                                    state.msg_hwnd,
                                    state.registered,
                                    &formats,
                                );
                                send_paste_for_target(state, target);
                            }
                        }
                        _ => {}
                    }
                });
            }
            0
        }
        WM_APP_WORKER_DONE => {
            let mut picker = None;
            let mut popup_raw = ptr::null_mut();
            with_app(|state| {
                handle_worker_events(state);
                if let Some(pending) = state.pending_format_picker.take() {
                    state.in_menu = true;
                    popup_raw = state.popup_hwnd.as_raw();
                    picker = Some(pending);
                }
            });
            if let Some((id, choices)) = picker {
                // Run TrackPopupMenu outside `with_app` so nested messages never re-borrow `APP`.
                let picked = track_format_picker_menu(popup_raw, &choices);
                with_app(|state| {
                    state.in_menu = false;
                    if let Some(format) = picked {
                        state.worker.send(WorkerJob::PrepareSingleFormatPaste {
                            id,
                            format,
                            target_hwnd: state.last_foreground,
                            update_order: state.config.update_order_on_paste,
                        });
                    }
                });
            }
            0
        }
        WM_APP_SHOW_POPUP => {
            with_app(|state| show_popup(state, state.config.placement.into()));
            0
        }
        WM_SETTINGCHANGE => {
            with_app(|state| apply_theme_change(state));
            0
        }
        WM_TIMER => {
            if wparam == TIMER_UNDO_FLUSH {
                with_app(flush_expired_deletes);
            } else if wparam == TIMER_DRAG_HIDE {
                unsafe { KillTimer(hwnd, TIMER_DRAG_HIDE) };
                with_app(|state| {
                    if state.in_drag && !state.popup.always_on_top {
                        unsafe {
                            KillTimer(state.msg_hwnd.as_raw(), TIMER_CARET_BLINK);
                            ShowWindow(state.popup_hwnd.as_raw(), SW_HIDE);
                        }
                    }
                });
            } else if wparam == TIMER_COPY_AND_SAVE {
                unsafe { KillTimer(hwnd, TIMER_COPY_AND_SAVE) };
                with_app(|state| {
                    save_current_clipboard(state);
                    invalidate(state.popup_hwnd);
                });
            } else if wparam == TIMER_HOVER_TOOLTIP {
                unsafe { KillTimer(hwnd, TIMER_HOVER_TOOLTIP) };
                with_app(|state| {
                    if !state.config.show_hover_tooltip
                        || state.in_drag
                        || state.in_menu
                        || state.popup.scrollbar_dragging
                        || unsafe { IsWindowVisible(state.popup_hwnd.as_raw()) } == 0
                    {
                        return;
                    }
                    if let Some((id, _)) = state.hover_tooltip_target {
                        state.tooltip_generation = state.tooltip_generation.wrapping_add(1);
                        state.worker.send(WorkerJob::LoadTooltip {
                            generation: state.tooltip_generation,
                            id,
                        });
                    }
                });
            } else if wparam == TIMER_CARET_BLINK {
                with_app(|state| {
                    if state.popup.search_focused || state.popup.group_prompt.is_some() {
                        state.popup.caret_visible = !state.popup.caret_visible;
                        invalidate(state.popup_hwnd);
                    }
                    if state.settings.active_field.is_some() {
                        state.settings.caret_visible = !state.settings.caret_visible;
                        invalidate(state.settings_hwnd);
                    }
                    if state.storage.search_focused {
                        state.storage.caret_visible = !state.storage.caret_visible;
                        invalidate(state.storage_hwnd);
                    }
                    if state.props.editing_text {
                        state.props.caret_visible = !state.props.caret_visible;
                        invalidate(state.props_hwnd);
                    }
                });
            }
            0
        }
        WM_TRAY_CALLBACK => {
            let ev = (lparam as u32) & 0xffff;
            if ev == WM_RBUTTONUP {
                with_app(show_tray_menu);
            } else if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK || ev == TRAY_BALLOON_CLICK {
                with_app(|state| show_popup(state, PopupAnchorMode::Cursor));
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xffff;
            if cmd == MENU_HOTKEYS {
                let mut text = String::new();
                let mut owner = ptr::null_mut();
                with_app(|state| {
                    text = build_hotkeys_overview(state);
                    owner = state.msg_hwnd.as_raw();
                });
                let body = to_wide_null(&text);
                let title = to_wide_null("Diptych — Global Hotkeys");
                // SAFETY: Runs modal MessageBox outside `with_app` so nested messages never re-borrow `APP`.
                unsafe {
                    MessageBoxW(owner, body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION);
                }
                return 0;
            }
            if cmd == MENU_RESTORE_DB {
                let mut dialog_ctx = None;
                with_app(|state| {
                    let initial_dir = state
                        .config
                        .resolve_db_path(&state.config_path)
                        .parent()
                        .map(|p| p.join("backups"));
                    dialog_ctx = Some((state.msg_hwnd, initial_dir));
                });
                if let Some((owner, initial_dir)) = dialog_ctx
                    && let Some(chosen) = pick_open_file(
                        owner,
                        "Restore Diptych Database",
                        initial_dir.as_deref(),
                        "SQLite Database (*.db)",
                        "*.db",
                    )
                {
                    with_app(|state| {
                        state.popup.status_hint = Some("Restoring database...".to_string());
                        state.storage.status_message = Some("Restoring database...".to_string());
                        state.worker.send(WorkerJob::RestoreDatabase(chosen));
                    });
                }
                return 0;
            }
            with_app(|state| match cmd {
                MENU_OPEN => show_popup(state, PopupAnchorMode::Cursor),
                MENU_STORAGE => show_storage(state),
                MENU_SETTINGS => open_settings(state),
                MENU_PAUSE => state.paused = !state.paused,
                MENU_SAVE_CURRENT => {
                    save_current_clipboard(state);
                    invalidate(state.popup_hwnd);
                }
                MENU_THEME_SYSTEM => {
                    state.theme_mode = ThemeMode::System;
                    apply_theme_change(state);
                }
                MENU_THEME_DARK => {
                    state.theme_mode = ThemeMode::Dark;
                    apply_theme_change(state);
                }
                MENU_THEME_LIGHT => {
                    state.theme_mode = ThemeMode::Light;
                    apply_theme_change(state);
                }
                MENU_RETENTION => state.worker.send(WorkerJob::RunRetention),
                MENU_DELETE_UNUSED => state.worker.send(WorkerJob::DeleteUnusedClips),
                MENU_BACKUP_DB => {
                    state.popup.status_hint = Some("Backing up database...".to_string());
                    state.storage.status_message = Some("Backing up database...".to_string());
                    state.worker.send(WorkerJob::BackupDatabase);
                }
                MENU_RESTORE_DB => {}
                MENU_COMPACT_DB => {
                    state.popup.status_hint = Some("Compacting database...".to_string());
                    state.storage.status_message = Some("Compacting database...".to_string());
                    state.worker.send(WorkerJob::CompactDatabase);
                }
                MENU_QUIT => unsafe { PostQuitMessage(0) },
                _ => {}
            });
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        other => {
            let mut handled = false;
            with_app(|state| {
                if state.taskbar_created_msg != 0 && other == state.taskbar_created_msg {
                    remove_clipboard_listener(state.msg_hwnd);
                    let _ = add_clipboard_listener(state.msg_hwnd);
                    let icon = load_app_icon();
                    let tooltip =
                        tray_tooltip(&state.active_hotkey, state.hotkey_warning.is_some());
                    state.tray =
                        TrayIcon::add(state.msg_hwnd, TRAY_ID, WM_TRAY_CALLBACK, icon, &tooltip)
                            .ok();
                    maybe_show_startup_notification(state, icon);
                    handled = true;
                }
            });
            if handled {
                0
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }
}

fn key_matches_spec(raw: &str, held_mods: u32, vk: u16) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    parse_key_combo(trimmed).is_some_and(|spec| spec.modifiers == held_mods && spec.vk == vk)
}

#[derive(Debug, Clone, Copy)]
enum PopupKeyAction {
    TogglePreview,
    PastePlain,
    SpecialPaste,
    PasteFormat,
    Compare,
    Properties,
    ToggleGroups,
    MoveToGroup,
    NewGroupSel,
    NewGroupEmpty,
    TogglePin,
    ExportClip,
    CopyOnly,
    SelectAll,
    UndoDelete,
    DeleteClip,
    KeepOnTop,
    OpenStorage,
}

fn match_popup_key_action(keys: &QuickPasteKeys, mods: u32, vk: u16) -> Option<PopupKeyAction> {
    let checks: [(&str, PopupKeyAction); 18] = [
        (&keys.toggle_preview, PopupKeyAction::TogglePreview),
        (&keys.paste_plain, PopupKeyAction::PastePlain),
        (&keys.special_paste, PopupKeyAction::SpecialPaste),
        (&keys.paste_format, PopupKeyAction::PasteFormat),
        (&keys.compare, PopupKeyAction::Compare),
        (&keys.properties, PopupKeyAction::Properties),
        (&keys.toggle_groups, PopupKeyAction::ToggleGroups),
        (&keys.move_to_group, PopupKeyAction::MoveToGroup),
        (&keys.new_group_sel, PopupKeyAction::NewGroupSel),
        (&keys.new_group_empty, PopupKeyAction::NewGroupEmpty),
        (&keys.toggle_pin, PopupKeyAction::TogglePin),
        (&keys.export_clip, PopupKeyAction::ExportClip),
        (&keys.copy_only, PopupKeyAction::CopyOnly),
        (&keys.select_all, PopupKeyAction::SelectAll),
        (&keys.undo_delete, PopupKeyAction::UndoDelete),
        (&keys.delete_clip, PopupKeyAction::DeleteClip),
        (&keys.keep_on_top, PopupKeyAction::KeepOnTop),
        (&keys.open_storage, PopupKeyAction::OpenStorage),
    ];
    for (spec, action) in checks {
        if key_matches_spec(spec, mods, vk) {
            return Some(action);
        }
    }
    None
}

fn execute_popup_key_action(state: &mut AppState, action: PopupKeyAction) -> bool {
    match action {
        PopupKeyAction::TogglePreview => toggle_preview_pane(state),
        PopupKeyAction::PastePlain => {
            if let Some(id) = state.popup.selected_row().map(|r| r.id) {
                state.worker.send(WorkerJob::PreparePaste {
                    id,
                    plain_text: true,
                    transform: None,
                    target_hwnd: state.last_foreground,
                    update_order: state.config.update_order_on_paste,
                });
            }
        }
        PopupKeyAction::SpecialPaste => {
            state.popup.special_paste_open = !state.popup.special_paste_open;
            state.popup.move_picker_open = false;
            state.popup.group_prompt = None;
            let (w, h) = client_size(state.popup_hwnd);
            state.popup.clamp_selection(w, h);
            queue_visible_popup_thumbs(state);
            invalidate(state.popup_hwnd);
        }
        PopupKeyAction::PasteFormat => {
            if let Some(id) = state.popup.selected_row().map(|r| r.id) {
                state.worker.send(WorkerJob::LoadPasteFormats(id));
            }
        }
        PopupKeyAction::Compare => {
            let ids = state.popup.selected_ids();
            if ids.len() >= 2 {
                state.worker.send(WorkerJob::LoadCompare {
                    left: ids[0],
                    right: ids[1],
                });
            } else {
                state.popup.status_hint =
                    Some("Select 2 clips (Shift+Click / Ctrl+Click), then Compare".to_string());
                invalidate(state.popup_hwnd);
            }
        }
        PopupKeyAction::Properties => open_properties_for_selected(state),
        PopupKeyAction::ToggleGroups => {
            state.popup.groups_open = !state.popup.groups_open;
            state.config.groups_bar_open = Some(state.popup.groups_open);
            let _ = state.config.save(&state.config_path);
            state.popup.move_picker_open = false;
            state.popup.group_prompt = None;
            let (w, h) = client_size(state.popup_hwnd);
            state.popup.clamp_selection(w, h);
            queue_visible_popup_thumbs(state);
            invalidate(state.popup_hwnd);
        }
        PopupKeyAction::MoveToGroup => {
            if state.popup.selected_row().is_some() {
                state.popup.move_picker_open = !state.popup.move_picker_open;
                if state.popup.move_picker_open && state.popup.groups.is_empty() {
                    state.popup.status_hint =
                        Some("No groups yet — press New Group to create".to_string());
                }
                invalidate(state.popup_hwnd);
            }
        }
        PopupKeyAction::NewGroupSel => {
            let assign_clip = state.popup.selected_row().map(|r| r.id);
            open_group_prompt(state, assign_clip);
        }
        PopupKeyAction::NewGroupEmpty => open_group_prompt(state, None),
        PopupKeyAction::TogglePin => toggle_selected_pin(state),
        PopupKeyAction::ExportClip => {
            if let Some(id) = state.popup.selected_row().map(|r| r.id) {
                state.worker.send(WorkerJob::ExportClip(id));
            }
        }
        PopupKeyAction::CopyOnly => {
            if let Some(row) = state.popup.selected_row() {
                state.worker.send(WorkerJob::CopyOnly { id: row.id });
            }
        }
        PopupKeyAction::SelectAll => {
            if !state.popup.query.is_empty() {
                return false;
            }
            state.popup.select_all();
            invalidate(state.popup_hwnd);
        }
        PopupKeyAction::UndoDelete => undo_last_delete(state),
        PopupKeyAction::DeleteClip => {
            if state.config.confirm_delete {
                state.pending_delete_confirm = true;
            } else {
                delete_selected_popup_clip(state);
            }
        }
        PopupKeyAction::KeepOnTop => {
            state.popup.always_on_top = !state.popup.always_on_top;
            let z = if state.popup.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            unsafe {
                SetWindowPos(
                    state.popup_hwnd.as_raw(),
                    z,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            invalidate(state.popup_hwnd);
        }
        PopupKeyAction::OpenStorage => show_storage(state),
    }
    true
}

fn confirm_and_delete_popup_if_pending(hwnd: HWND) {
    let mut info = None;
    with_app(|state| {
        if state.pending_delete_confirm {
            state.pending_delete_confirm = false;
            let count = state.popup.selected_ids().len();
            if count > 0 {
                info = Some(count);
                state.in_menu = true;
            }
        }
    });
    if let Some(count) = info {
        let prompt = if count == 1 {
            "Delete the selected clip?".to_string()
        } else {
            format!("Delete {count} selected clips?")
        };
        let body = to_wide_null(&prompt);
        let title = to_wide_null("Diptych — Confirm Delete");
        // SAFETY: Runs modal confirmation outside `with_app` so nested messages never re-borrow `APP`.
        let yes = unsafe { MessageBoxW(hwnd, body.as_ptr(), title.as_ptr(), MB_YESNO | MB_ICONQUESTION) }
            == IDYES;
        with_app(|state| {
            state.in_menu = false;
            if yes {
                delete_selected_popup_clip(state);
            }
        });
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            if lparam != 0 {
                let mut min_w = POPUP_MIN_WIDTH as i32;
                let mut max_w = POPUP_MAX_WIDTH as i32;
                with_app(|state| {
                    if state.popup.preview_open {
                        min_w += POPUP_PREVIEW_EXTRA as i32;
                        max_w += POPUP_PREVIEW_EXTRA as i32;
                    }
                });
                // SAFETY: Windows passes a valid mutable `MINMAXINFO` pointer for `WM_GETMINMAXINFO`.
                unsafe {
                    let info = &mut *(lparam as *mut MINMAXINFO);
                    info.ptMinTrackSize.x = min_w;
                    info.ptMinTrackSize.y = POPUP_MIN_HEIGHT as i32;
                    info.ptMaxTrackSize.x = max_w;
                    info.ptMaxTrackSize.y = POPUP_MAX_HEIGHT as i32;
                }
            }
            0
        }
        WM_NCHITTEST => {
            let (x, y) = cursor_client_point(hwnd);
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            let near_left = x <= 4.0;
            let near_right = x >= w - 4.0;
            let near_bottom = y >= h - 5.0;
            if x >= w - 9.0 && y >= h - 9.0 {
                HTBOTTOMRIGHT as LRESULT
            } else if x <= 9.0 && y >= h - 9.0 {
                HTBOTTOMLEFT as LRESULT
            } else if near_bottom {
                HTBOTTOM as LRESULT
            } else if near_left {
                HTLEFT as LRESULT
            } else if near_right {
                HTRIGHT as LRESULT
            } else {
                HTCLIENT as LRESULT
            }
        }
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.popup_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(hwnd, &mut ps);
            }
            with_app(|state| {
                let (w, h) = client_size(state.popup_hwnd);
                let palette = active_palette(state);
                if let Some(rt) = &state.popup_rt {
                    render_popup(
                        rt,
                        &state.d2d,
                        palette,
                        &state.popup,
                        &state.popup_thumbs,
                        state.preview_bmp.as_ref(),
                        w,
                        h,
                    );
                }
            });
            unsafe {
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xffff) == WA_INACTIVE as usize {
                with_app(|state| {
                    if !state.popup.always_on_top && !state.in_drag && !state.in_menu {
                        hide_popup(state);
                    }
                });
            }
            0
        }
        WM_SYSKEYDOWN => {
            with_app(hide_hover_tooltip);
            let vk = wparam as u16;
            let mods = held_modifiers() & !MOD_WIN;
            let mut handled = false;
            with_app(|state| {
                if state.popup.group_prompt.is_some() {
                    return;
                }
                if let Some(action) =
                    match_popup_key_action(&state.config.quick_paste_keys, mods, vk)
                {
                    handled = execute_popup_key_action(state, action);
                }
            });
            confirm_and_delete_popup_if_pending(hwnd);
            if handled {
                0
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_KEYDOWN => {
            with_app(hide_hover_tooltip);
            let vk = wparam as u16;
            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0;
            let mods = held_modifiers() & !MOD_WIN;
            with_app(|state| {
                if state.popup.group_prompt.is_some() {
                    match vk {
                        VK_ESCAPE => {
                            state.popup.group_prompt = None;
                            sync_caret_timer(state);
                            invalidate(state.popup_hwnd);
                        }
                        VK_BACK => {
                            if let Some(p) = state.popup.group_prompt.as_mut() {
                                p.text.pop();
                            }
                            reset_caret_blink(state);
                            invalidate(state.popup_hwnd);
                        }
                        VK_RETURN => {
                            if let Some(prompt) = state.popup.group_prompt.take() {
                                let name = prompt.text.trim().to_string();
                                if !name.is_empty() {
                                    if let Some(gid) = prompt.rename_group {
                                        state.worker.send(WorkerJob::RenameGroup { id: gid, name });
                                    } else {
                                        state.worker.send(WorkerJob::CreateGroup {
                                            name,
                                            parent: state.popup.active_group,
                                            assign_clip: prompt.assign_clip,
                                        });
                                    }
                                } else {
                                    state.popup.status_hint =
                                        Some("Group name cannot be empty".to_string());
                                }
                            }
                            sync_caret_timer(state);
                            invalidate(state.popup_hwnd);
                        }
                        _ => {}
                    }
                    return;
                }
                if ctrl && (mods & !MOD_CONTROL & !MOD_SHIFT) == 0 {
                    match vk {
                        VK_A if !state.popup.query.is_empty() => {
                            state.popup.search_edit.select_all(&state.popup.query);
                            sync_search_scroll(state);
                            reset_caret_blink(state);
                            invalidate(state.popup_hwnd);
                            return;
                        }
                        VK_C if state.popup.search_edit.has_selection(&state.popup.query) => {
                            if let Some(sel) =
                                state.popup.search_edit.selected_text(&state.popup.query)
                            {
                                let _ = write_clipboard_text(state.msg_hwnd, state.registered, sel);
                            }
                            return;
                        }
                        VK_X => {
                            if let Some(sel) = state
                                .popup
                                .search_edit
                                .selected_text(&state.popup.query)
                                .map(str::to_owned)
                            {
                                let _ =
                                    write_clipboard_text(state.msg_hwnd, state.registered, &sel);
                                state
                                    .popup
                                    .search_edit
                                    .delete_selection(&mut state.popup.query);
                                on_search_query_changed(state);
                            }
                            return;
                        }
                        VK_V => {
                            if let Ok(Some(pasted)) = read_clipboard_text(state.msg_hwnd)
                                && state
                                    .popup
                                    .search_edit
                                    .insert_text(&mut state.popup.query, &pasted)
                            {
                                on_search_query_changed(state);
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                if vk == VK_DELETE
                    && (mods & MOD_ALT) == 0
                    && (state.popup.search_edit.has_selection(&state.popup.query)
                        || (!state.popup.query.is_empty()
                            && (ctrl || state.popup.search_edit.caret < state.popup.query.len())))
                {
                    if state.popup.search_edit.delete(&mut state.popup.query, ctrl) {
                        on_search_query_changed(state);
                    }
                    return;
                }
                if let Some(action) =
                    match_popup_key_action(&state.config.quick_paste_keys, mods, vk)
                    && execute_popup_key_action(state, action)
                {
                    return;
                }
                match vk {
                VK_ESCAPE => {
                    if state.popup.special_paste_open {
                        state.popup.special_paste_open = false;
                        invalidate(state.popup_hwnd);
                    } else if state.popup.move_picker_open {
                        state.popup.move_picker_open = false;
                        invalidate(state.popup_hwnd);
                    } else if !state.popup.query.is_empty() {
                        state.popup.query.clear();
                        state.popup.search_edit.clear();
                        state.popup.selected = 0;
                        state.popup.search_focused = true;
                        reset_caret_blink(state);
                        refresh_popup_results(state);
                    } else {
                        hide_popup(state);
                    }
                }
                VK_LEFT if (mods & MOD_ALT) == 0 && !state.popup.query.is_empty() => {
                    state
                        .popup
                        .search_edit
                        .move_left(&state.popup.query, ctrl, shift);
                    sync_search_scroll(state);
                    reset_caret_blink(state);
                    invalidate(state.popup_hwnd);
                }
                VK_RIGHT if (mods & MOD_ALT) == 0 && !state.popup.query.is_empty() => {
                    state
                        .popup
                        .search_edit
                        .move_right(&state.popup.query, ctrl, shift);
                    sync_search_scroll(state);
                    reset_caret_blink(state);
                    invalidate(state.popup_hwnd);
                }
                VK_HOME if !ctrl && !state.popup.query.is_empty() => {
                    state.popup.search_edit.move_home(&state.popup.query, shift);
                    sync_search_scroll(state);
                    reset_caret_blink(state);
                    invalidate(state.popup_hwnd);
                }
                VK_END if !ctrl && !state.popup.query.is_empty() => {
                    state.popup.search_edit.move_end(&state.popup.query, shift);
                    sync_search_scroll(state);
                    reset_caret_blink(state);
                    invalidate(state.popup_hwnd);
                }
                VK_UP => {
                    let (w, h) = client_size(state.popup_hwnd);
                    if shift {
                        state.popup.extend_selection(-1, w, h);
                    } else {
                        state.popup.clear_multi_select();
                        state.popup.move_selection(-1, w, h);
                    }
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_DOWN => {
                    let (w, h) = client_size(state.popup_hwnd);
                    if shift {
                        state.popup.extend_selection(1, w, h);
                    } else {
                        state.popup.clear_multi_select();
                        state.popup.move_selection(1, w, h);
                    }
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_PRIOR => {
                    let (w, h) = client_size(state.popup_hwnd);
                    state.popup.move_selection(-6, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_NEXT => {
                    let (w, h) = client_size(state.popup_hwnd);
                    state.popup.move_selection(6, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_HOME if ctrl || state.popup.query.is_empty() => {
                    let (w, h) = client_size(state.popup_hwnd);
                    let delta = -(state.popup.selected as isize);
                    state.popup.move_selection(delta, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_END if ctrl || state.popup.query.is_empty() => {
                    let (w, h) = client_size(state.popup_hwnd);
                    let last = state.popup.rows.len().saturating_sub(1);
                    let delta = last as isize - state.popup.selected as isize;
                    state.popup.move_selection(delta, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_RETURN => {
                    let ids = state.popup.selected_ids();
                    if ids.len() >= 2 {
                        state.worker.send(WorkerJob::PrepareMultiPaste {
                            ids,
                            separator: state.config.resolved_multi_paste_separator(),
                            target_hwnd: state.last_foreground,
                            update_order: state.config.update_order_on_paste,
                        });
                    } else if let Some(id) = ids.into_iter().next() {
                        state.worker.send(WorkerJob::PreparePaste {
                            id,
                            plain_text: shift,
                            transform: None,
                            target_hwnd: state.last_foreground,
                            update_order: state.config.update_order_on_paste,
                        });
                    }
                }
                key if ctrl
                    && state.config.enable_ctrl_num_paste
                    && state.popup.should_show_slots()
                    && quick_slot_index_for_vk(key).is_some() =>
                {
                    if let Some(slot_idx) = quick_slot_index_for_vk(key)
                        && let Some(row) = state.popup.rows.get(slot_idx)
                    {
                        state.worker.send(WorkerJob::PreparePaste {
                            id: row.id,
                            plain_text: shift,
                            transform: None,
                            target_hwnd: state.last_foreground,
                            update_order: state.config.update_order_on_paste,
                        });
                    }
                }
                VK_BACK => {
                    if state.popup.query.is_empty()
                        && let Some(gid) = state.popup.active_group
                    {
                        state.popup.active_group = state.popup.parent_of(gid);
                        state.popup.selected = 0;
                        state.popup.scroll_offset = 0;
                        refresh_popup_results(state);
                    } else if state
                        .popup
                        .search_edit
                        .backspace(&mut state.popup.query, ctrl)
                    {
                        on_search_query_changed(state);
                    }
                }
                _ => {}
                }
            });
            confirm_and_delete_popup_if_pending(hwnd);
            0
        }
        WM_CHAR => {
            let unit = wparam as u32;
            if let Some(ch) = char::from_u32(unit)
                && !ch.is_control()
            {
                with_app(|state| {
                    if let Some(prompt) = state.popup.group_prompt.as_mut() {
                        prompt.text.push(ch);
                        reset_caret_blink(state);
                        invalidate(state.popup_hwnd);
                    } else {
                        state
                            .popup
                            .search_edit
                            .insert_char(&mut state.popup.query, ch);
                        on_search_query_changed(state);
                    }
                });
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam as u32 & 0xffff) == HTCLIENT {
                let (x, y) = cursor_client_point(hwnd);
                let mut cursor = IDC_ARROW;
                with_app(|state| {
                    let (w, h) = client_size(state.popup_hwnd);
                    cursor = match state.popup.hit_test(w, h, x, y) {
                        Some(PopupHit::SearchBox | PopupHit::GroupPromptInput) => IDC_IBEAM,
                        Some(
                            PopupHit::SearchClear
                            | PopupHit::FilterChip(_)
                            | PopupHit::GroupBack
                            | PopupHit::GroupChip(_)
                            | PopupHit::GroupAdd
                            | PopupHit::GroupDelete(_)
                            | PopupHit::MoveTarget(_)
                            | PopupHit::SpecialPaste(_)
                            | PopupHit::ScrollbarThumb
                            | PopupHit::ScrollbarTrack
                            | PopupHit::PasteButton
                            | PopupHit::PreviewToggle
                            | PopupHit::PreviewMode(_)
                            | PopupHit::StorageLink,
                        ) => IDC_HAND,
                        None if is_popup_header_drag(w, x, y) => IDC_SIZEALL,
                        _ => IDC_ARROW,
                    };
                });
                set_cursor(cursor);
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x, y) = lparam_point(lparam);
            let mut drag_req = None;
            with_app(|state| {
                let (w, h) = client_size(state.popup_hwnd);
                if state.popup.search_edit.dragging {
                    let pos = search_byte_at_x(state, x);
                    state
                        .popup
                        .search_edit
                        .set_caret(&state.popup.query, pos, true);
                    sync_search_scroll(state);
                    reset_caret_blink(state);
                    invalidate(state.popup_hwnd);
                    return;
                }
                if state.popup.scrollbar_dragging {
                    if let Some((track, thumb)) = state.popup.scrollbar_metrics(w, h) {
                        let span = (track.height() - thumb.height()).max(1.0);
                        let ratio = (y - state.popup.scrollbar_drag_offset_y - track.top) / span;
                        if state.popup.scroll_to_ratio(ratio, w, h) {
                            queue_visible_popup_thumbs(state);
                            invalidate(state.popup_hwnd);
                        }
                    }
                    return;
                }
                if let Some(pending) = state.pending_row_drag {
                    let (dx, dy) = drag_threshold();
                    if !pending.shift
                        && ((x - pending.start_x).abs() >= dx || (y - pending.start_y).abs() >= dy)
                    {
                        state.pending_row_drag = None;
                        if !pending.started_on_selected {
                            state.popup.clear_multi_select();
                            state.popup.selected = pending.idx;
                            state.popup.selection_anchor = Some(pending.idx);
                        }
                        let ids = state.popup.selected_ids();
                        let clips: Vec<(ClipId, String)> = ids
                            .iter()
                            .filter_map(|id| {
                                state
                                    .summaries
                                    .get(id)
                                    .map(|s| (*id, s.preview.clone()))
                                    .or_else(|| Some((*id, String::new())))
                            })
                            .collect();
                        if !clips.is_empty() {
                            let files_only = pending.ctrl
                                || unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0;
                            let (tx, rx) = mpsc::sync_channel(1);
                            state.worker.send(WorkerJob::PrepareDrag {
                                clips,
                                files_only,
                                separator: state.config.resolved_multi_paste_separator(),
                                reply: tx,
                            });
                            drag_req = Some((rx, ids));
                        }
                    }
                    return;
                }
                let next = state.popup.hit_test(w, h, x, y);
                if next != state.popup.hovered {
                    state.popup.hovered = next;
                    invalidate(state.popup_hwnd);
                }
                let hover_row = if state.config.show_hover_tooltip
                    && !state.in_drag
                    && !state.in_menu
                    && let Some(PopupHit::Row(idx)) = next
                    && !(state.popup.preview_open && idx == state.popup.selected)
                {
                    state.popup.visible_layout(w, h).into_iter().find_map(|(i, rect)| {
                        (i == idx)
                            .then(|| state.popup.rows.get(idx).map(|r| (r.id, rect)))
                            .flatten()
                    })
                } else {
                    None
                };
                match hover_row {
                    Some((cid, rect)) => {
                        if state.hover_tooltip_target.map(|(t, _)| t) != Some(cid) {
                            hide_hover_tooltip(state);
                            state.hover_tooltip_target = Some((cid, rect));
                            unsafe {
                                SetTimer(
                                    state.msg_hwnd.as_raw(),
                                    TIMER_HOVER_TOOLTIP,
                                    HOVER_TOOLTIP_DELAY_MS,
                                    None,
                                );
                            }
                        }
                    }
                    None => {
                        if state.hover_tooltip_target.is_some() {
                            hide_hover_tooltip(state);
                        }
                    }
                }
            });
            if let Some((rx, ids)) = drag_req {
                unsafe { ReleaseCapture() };
                match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(Ok(payload)) => {
                        let mut win32_formats: Vec<(u16, Vec<u8>)> = Vec::new();
                        let mut msg_hwnd = WindowHandle::NULL;
                        let mut hide_after = false;
                        with_app(|state| {
                            for (fmt, bytes) in payload.formats {
                                if let Some(cf) = resolve_write_format_id(fmt.as_str(), state.registered)
                                    && let Ok(cf16) = u16::try_from(cf)
                                {
                                    win32_formats.push((cf16, bytes));
                                }
                            }
                            if !win32_formats.is_empty() {
                                state.in_drag = true;
                                msg_hwnd = state.msg_hwnd;
                                hide_after = !state.popup.always_on_top;
                                state.popup.status_hint = Some(if payload.file_count > 1 {
                                    format!("Dragging {} files...", payload.file_count)
                                } else {
                                    "Dragging clip...".to_string()
                                });
                                invalidate(state.popup_hwnd);
                            }
                        });
                        if !win32_formats.is_empty() {
                            if hide_after {
                                unsafe {
                                    SetTimer(
                                        msg_hwnd.as_raw(),
                                        TIMER_DRAG_HIDE,
                                        DRAG_HIDE_DELAY_MS,
                                        None,
                                    );
                                }
                            }
                            // Run DoDragDrop outside `with_app` so nested OLE messages never re-borrow `APP`.
                            let drag_res = start_ole_drag(win32_formats);
                            unsafe { KillTimer(msg_hwnd.as_raw(), TIMER_DRAG_HIDE) };
                            with_app(|state| {
                                state.in_drag = false;
                                match drag_res {
                                    Ok(true) => {
                                        if state.config.update_order_on_paste {
                                            state.worker.send(WorkerJob::TouchClips(ids));
                                        }
                                        state.popup.status_hint = Some(if payload.clip_count > 1 {
                                            format!("Dropped {} clips", payload.clip_count)
                                        } else {
                                            "Dropped clip".to_string()
                                        });
                                    }
                                    Ok(false) => {
                                        state.popup.status_hint = Some("Drag cancelled".to_string());
                                    }
                                    Err(err) => {
                                        state.popup.status_hint = Some(err.to_string());
                                    }
                                }
                                if state.popup.always_on_top {
                                    unsafe {
                                        ShowWindow(state.popup_hwnd.as_raw(), SW_SHOW);
                                    }
                                }
                                invalidate(state.popup_hwnd);
                            });
                        }
                    }
                    Ok(Err(err)) => with_app(|state| {
                        state.popup.status_hint = Some(err);
                        invalidate(state.popup_hwnd);
                    }),
                    Err(_) => with_app(|state| {
                        state.popup.status_hint = Some("Timed out preparing drag".to_string());
                        invalidate(state.popup_hwnd);
                    }),
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let mut release = false;
            with_app(|state| {
                if state.popup.search_edit.dragging {
                    state.popup.search_edit.dragging = false;
                    release = true;
                    invalidate(state.popup_hwnd);
                } else if state.popup.scrollbar_dragging {
                    state.popup.scrollbar_dragging = false;
                    release = true;
                    invalidate(state.popup_hwnd);
                } else if let Some(pending) = state.pending_row_drag.take() {
                    release = true;
                    state.popup.search_focused = true;
                    if pending.shift {
                        state.popup.select_range_to(pending.idx);
                    } else if pending.ctrl {
                        state.popup.toggle_multi_select(pending.idx);
                    } else {
                        state.popup.clear_multi_select();
                        state.popup.selected = pending.idx;
                        state.popup.selection_anchor = Some(pending.idx);
                    }
                    request_selected_preview(state);
                    invalidate(state.popup_hwnd);
                }
            });
            if release {
                unsafe { ReleaseCapture() };
            }
            0
        }
        WM_CAPTURECHANGED => {
            with_app(|state| {
                state.pending_row_drag = None;
                state.popup.search_edit.dragging = false;
                if state.popup.scrollbar_dragging {
                    state.popup.scrollbar_dragging = false;
                    invalidate(state.popup_hwnd);
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            with_app(|state| {
                hide_hover_tooltip(state);
                if !state.popup.scrollbar_dragging && state.popup.hovered.take().is_some() {
                    invalidate(state.popup_hwnd);
                }
            });
            0
        }
        WM_MOUSEWHEEL => {
            let raw_delta = ((wparam >> 16) as i16) as i32;
            with_app(|state| {
                hide_hover_tooltip(state);
                state.popup.wheel_accum += raw_delta;
                let steps = state.popup.wheel_accum / 60;
                if steps != 0 {
                    state.popup.wheel_accum -= steps * 60;
                    let (w, h) = client_size(state.popup_hwnd);
                    if state.popup.scroll_by(-steps as isize, w, h) {
                        queue_visible_popup_thumbs(state);
                        invalidate(state.popup_hwnd);
                    }
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            let mut start_drag = false;
            let mut capture_scrollbar = false;
            with_app(|state| {
                hide_hover_tooltip(state);
                let (w, h) = client_size(state.popup_hwnd);
                if let Some(hit) = state.popup.hit_test(w, h, x, y) {
                    match hit {
                        PopupHit::SearchBox => {
                            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                            state.popup.search_focused = true;
                            let now = now_unix_ms();
                            if !state.popup.query.is_empty()
                                && now - state.search_dblclk_ms <= 450
                                && (x - state.search_dblclk_x).abs() <= 4.0
                            {
                                state.popup.search_edit.select_all(&state.popup.query);
                                state.popup.search_edit.dragging = false;
                                state.search_dblclk_ms = 0;
                            } else {
                                let pos = search_byte_at_x(state, x);
                                state
                                    .popup
                                    .search_edit
                                    .set_caret(&state.popup.query, pos, shift);
                                state.popup.search_edit.dragging = true;
                                capture_scrollbar = true;
                            }
                            sync_search_scroll(state);
                            reset_caret_blink(state);
                            invalidate(state.popup_hwnd);
                        }
                        PopupHit::SearchClear => {
                            state.popup.query.clear();
                            state.popup.search_edit.clear();
                            state.popup.selected = 0;
                            state.popup.search_focused = true;
                            reset_caret_blink(state);
                            refresh_popup_results(state);
                        }
                        PopupHit::FilterChip(chip) => {
                            state.popup.search_focused = true;
                            state.popup.chip = if state.popup.chip == chip {
                                FilterChip::All
                            } else {
                                chip
                            };
                            state.popup.selected = 0;
                            refresh_popup_results(state);
                        }
                        PopupHit::GroupBack => {
                            if let Some(gid) = state.popup.active_group {
                                state.popup.active_group = state.popup.parent_of(gid);
                                state.popup.selected = 0;
                                state.popup.scroll_offset = 0;
                                refresh_popup_results(state);
                            }
                        }
                        PopupHit::GroupChip(gid) => {
                            state.popup.active_group = if state.popup.active_group == gid {
                                None
                            } else {
                                gid
                            };
                            state.popup.selected = 0;
                            state.popup.scroll_offset = 0;
                            refresh_popup_results(state);
                        }
                        PopupHit::GroupAdd => {
                            let assign = state.popup.selected_row().map(|r| r.id);
                            open_group_prompt(state, assign);
                        }
                        PopupHit::GroupDelete(gid) => {
                            state.worker.send(WorkerJob::DeleteGroup(gid));
                        }
                        PopupHit::GroupPromptInput => {
                            reset_caret_blink(state);
                            invalidate(state.popup_hwnd);
                        }
                        PopupHit::MoveTarget(gid) => {
                            if let Some(row) = state.popup.selected_row() {
                                let cid = row.id;
                                state.worker.send(WorkerJob::SetClipGroup {
                                    id: cid,
                                    group_id: gid,
                                });
                                let msg = match gid.and_then(|id| state.popup.group_name(id)) {
                                    Some(name) => format!("Moved to {name}"),
                                    None => "Removed from group".to_string(),
                                };
                                state.popup.move_picker_open = false;
                                state.popup.status_hint = Some(msg);
                                invalidate(state.popup_hwnd);
                            }
                        }
                        PopupHit::SpecialPaste(transform) => {
                            if let Some(id) = state.popup.selected_row().map(|r| r.id) {
                                state.popup.special_paste_open = false;
                                state.worker.send(WorkerJob::PreparePaste {
                                    id,
                                    plain_text: true,
                                    transform: Some(transform),
                                    target_hwnd: state.last_foreground,
                                    update_order: state.config.update_order_on_paste,
                                });
                            }
                        }
                        PopupHit::ScrollbarThumb => {
                            if let Some((_, thumb)) = state.popup.scrollbar_metrics(w, h) {
                                state.popup.scrollbar_dragging = true;
                                state.popup.scrollbar_drag_offset_y = y - thumb.top;
                                capture_scrollbar = true;
                                invalidate(state.popup_hwnd);
                            }
                        }
                        PopupHit::ScrollbarTrack => {
                            if let Some((track, thumb)) = state.popup.scrollbar_metrics(w, h) {
                                let span = (track.height() - thumb.height()).max(1.0);
                                let ratio = (y - track.top - thumb.height() * 0.5) / span;
                                state.popup.scroll_to_ratio(ratio, w, h);
                                state.popup.scrollbar_dragging = true;
                                state.popup.scrollbar_drag_offset_y = thumb.height() * 0.5;
                                capture_scrollbar = true;
                                queue_visible_popup_thumbs(state);
                                invalidate(state.popup_hwnd);
                            }
                        }
                        PopupHit::Row(idx) => {
                            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0;
                            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                            let selected_ids = state.popup.selected_ids();
                            let started_on_selected = state
                                .popup
                                .rows
                                .get(idx)
                                .is_some_and(|r| selected_ids.contains(&r.id));
                            state.pending_row_drag = Some(PendingRowDrag {
                                idx,
                                start_x: x,
                                start_y: y,
                                ctrl,
                                shift,
                                started_on_selected,
                            });
                            capture_scrollbar = true;
                        }
                        PopupHit::PasteButton => {
                            let ids = state.popup.selected_ids();
                            if ids.len() >= 2 {
                                state.worker.send(WorkerJob::PrepareMultiPaste {
                                    ids,
                                    separator: state.config.resolved_multi_paste_separator(),
                                    target_hwnd: state.last_foreground,
                                    update_order: state.config.update_order_on_paste,
                                });
                            } else if let Some(id) = ids.into_iter().next() {
                                state.worker.send(WorkerJob::PreparePaste {
                                    id,
                                    plain_text: false,
                                    transform: None,
                                    target_hwnd: state.last_foreground,
                                    update_order: state.config.update_order_on_paste,
                                });
                            }
                        }
                        PopupHit::PreviewToggle => toggle_preview_pane(state),
                        PopupHit::PreviewMode(mode) => {
                            state.popup.preview_mode = mode;
                            state.popup.apply_preview_mode();
                            invalidate(state.popup_hwnd);
                        }
                        PopupHit::StorageLink => show_storage(state),
                    }
                } else if is_popup_header_drag(w, x, y) {
                    start_drag = true;
                }
            });
            if capture_scrollbar {
                // SAFETY: Captures mouse drag events for scrollbar scrubbing until button release.
                unsafe {
                    SetCapture(hwnd);
                }
            } else if start_drag {
                // SAFETY: Transfers mouse capture to Windows caption drag loop for `hwnd`.
                unsafe {
                    ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            0
        }
        WM_EXITSIZEMOVE => {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            unsafe {
                GetWindowRect(hwnd, &mut rect);
            }
            with_app(|state| {
                hide_hover_tooltip(state);
                let raw_w = (rect.right - rect.left) as f32;
                let raw_h = (rect.bottom - rect.top) as f32;
                let compact_w = if state.popup.preview_open {
                    raw_w - POPUP_PREVIEW_EXTRA
                } else {
                    raw_w
                }
                .clamp(POPUP_MIN_WIDTH, POPUP_MAX_WIDTH);
                let clamped_h = raw_h.clamp(POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT);
                state.popup.custom_compact_width = compact_w;
                state.popup.custom_height = clamped_h;
                state.config.popup_x = Some(rect.left);
                state.config.popup_y = Some(rect.top);
                state.config.popup_width = Some(compact_w.round() as i32);
                state.config.popup_height = Some(clamped_h.round() as i32);
                let _ = state.config.save(&state.config_path);
            });
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                hide_hover_tooltip(state);
                let (w, h) = client_size(state.popup_hwnd);
                match state.popup.hit_test(w, h, x, y) {
                    Some(PopupHit::SearchBox) => {
                        state.popup.search_focused = true;
                        let pos = search_byte_at_x(state, x);
                        state
                            .popup
                            .search_edit
                            .select_word_at(&state.popup.query, pos);
                        state.popup.search_edit.dragging = false;
                        state.search_dblclk_ms = now_unix_ms();
                        state.search_dblclk_x = x;
                        sync_search_scroll(state);
                        reset_caret_blink(state);
                        invalidate(state.popup_hwnd);
                    }
                    Some(PopupHit::Row(idx)) => {
                        if let Some(row) = state.popup.rows.get(idx) {
                            state.worker.send(WorkerJob::PreparePaste {
                                id: row.id,
                                plain_text: false,
                                transform: None,
                                target_hwnd: state.last_foreground,
                                update_order: state.config.update_order_on_paste,
                            });
                        }
                    }
                    _ => {}
                }
            });
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = lparam_point(lparam);
            let mut snap: Option<RowMenuSnapshot> = None;
            let mut pill_target: Option<(GroupId, String)> = None;
            with_app(|state| {
                hide_hover_tooltip(state);
                let (w, h) = client_size(state.popup_hwnd);
                let hit = state.popup.hit_test(w, h, x, y);
                if let Some(PopupHit::GroupChip(Some(gid))) = hit {
                    let name = state.popup.group_name(gid).unwrap_or("group").to_string();
                    pill_target = Some((gid, name));
                    state.in_menu = true;
                    return;
                }
                if let Some(PopupHit::Row(idx)) = hit {
                    let row_id = state.popup.rows.get(idx).map(|r| r.id);
                    if let Some(id) = row_id
                        && !state.popup.selected_ids().contains(&id)
                    {
                        state.popup.clear_multi_select();
                        state.popup.selected = idx;
                        state.popup.selection_anchor = Some(idx);
                        request_selected_preview(state);
                        invalidate(state.popup_hwnd);
                    }
                    let primary = state.popup.selected_row();
                    snap = Some(RowMenuSnapshot {
                        ids: state.popup.selected_ids(),
                        primary_id: primary.map(|r| r.id),
                        pinned: primary.is_some_and(|r| r.pinned),
                        current_group: primary.and_then(|r| r.group_id),
                        groups: state.popup.groups.clone(),
                        groups_open: state.popup.groups_open,
                        active_group: state.popup.active_group,
                        preview_open: state.popup.preview_open,
                        buffers_populated: [
                            state.copy_buffers[0].is_some(),
                            state.copy_buffers[1].is_some(),
                            state.copy_buffers[2].is_some(),
                        ],
                    });
                } else {
                    snap = Some(RowMenuSnapshot {
                        ids: Vec::new(),
                        primary_id: None,
                        pinned: false,
                        current_group: None,
                        groups: Vec::new(),
                        groups_open: state.popup.groups_open,
                        active_group: state.popup.active_group,
                        preview_open: state.popup.preview_open,
                        buffers_populated: [false, false, false],
                    });
                }
                state.in_menu = true;
            });
            if let Some((gid, name)) = pill_target {
                let choice = track_group_pill_menu(hwnd, &name);
                with_app(|state| {
                    state.in_menu = false;
                    match choice {
                        Some(true) => open_rename_group_prompt(state, gid),
                        Some(false) => state.worker.send(WorkerJob::DeleteGroup(gid)),
                        None => {}
                    }
                });
                return 0;
            }
            if let Some(snapshot) = snap {
                // Run TrackPopupMenu outside `with_app` so nested messages never re-borrow `APP`.
                let action = track_row_context_menu(hwnd, &snapshot);
                with_app(|state| {
                    state.in_menu = false;
                    if let Some(act) = action {
                        execute_row_menu_action(state, act, &snapshot);
                    }
                });
                confirm_and_delete_popup_if_pending(hwnd);
            }
            0
        }
        WM_DROPFILES => {
            let paths = extract_dropped_files(wparam as *mut core::ffi::c_void);
            with_app(|state| {
                if state.in_drag || paths.is_empty() {
                    return;
                }
                let hdrop = build_hdrop_bytes(&paths);
                if hdrop.is_empty() {
                    return;
                }
                let raw = RawClip {
                    formats: vec![RawFormat {
                        format: FormatId::new(FormatId::HDROP),
                        data: hdrop,
                    }],
                    source_app: Some("Drag & Drop".to_string()),
                    captured_at_ms: now_unix_ms(),
                };
                state.worker.send(WorkerJob::Capture {
                    raw,
                    privacy: PrivacyFlags::default(),
                });
                state.popup.status_hint = Some(if paths.len() == 1 {
                    "Added 1 file".to_string()
                } else {
                    format!("Added {} files", paths.len())
                });
                invalidate(state.popup_hwnd);
            });
            0
        }
        WM_CLOSE => {
            with_app(hide_popup);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn storage_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.storage_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(hwnd, &mut ps);
            }
            with_app(|state| {
                let (w, h) = client_size(state.storage_hwnd);
                let palette = active_palette(state);
                if unsafe { IsWindowVisible(hwnd) } != 0 {
                    ensure_target(
                        &mut state.storage_rt,
                        &state.d2d,
                        state.storage_hwnd,
                        STORAGE_WIDTH,
                        STORAGE_HEIGHT,
                    );
                }
                if let Some(rt) = &state.storage_rt {
                    render_storage(
                        rt,
                        &state.d2d,
                        palette,
                        &state.storage,
                        &state.storage_thumbs,
                        w,
                        h,
                    );
                }
            });
            unsafe {
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as f32 / 120.0;
            with_app(|state| {
                let (_, h) = client_size(state.storage_hwnd);
                let max_px = state.storage.max_scroll_px(h);
                state.storage.scroll_px = (state.storage.scroll_px - delta * 58.0).clamp(0.0, max_px);
                queue_visible_storage_thumbs(state);
                invalidate(state.storage_hwnd);
            });
            0
        }
        WM_SETCURSOR => {
            if (lparam as u32 & 0xffff) == HTCLIENT {
                let (x, y) = cursor_client_point(hwnd);
                let mut cursor = IDC_ARROW;
                with_app(|state| {
                    let (w, h) = client_size(state.storage_hwnd);
                    cursor = match state.storage.hit_test(w, h, x, y) {
                        Some(StorageHit::SearchBox) => IDC_IBEAM,
                        Some(_) => IDC_HAND,
                        None => IDC_ARROW,
                    };
                });
                set_cursor(cursor);
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.storage_hwnd);
                if state.storage.scrollbar_dragging {
                    if let Some((track, thumb)) = state.storage.scrollbar_metrics(w, h) {
                        let span = (track.height() - thumb.height()).max(1.0);
                        let ratio = (y - state.storage.scrollbar_drag_offset_y - track.top) / span;
                        if state.storage.scroll_to_ratio(ratio, h) {
                            queue_visible_storage_thumbs(state);
                            invalidate(state.storage_hwnd);
                        }
                    }
                    return;
                }
                let next = state.storage.hit_test(w, h, x, y);
                if next != state.storage.hovered {
                    state.storage.hovered = next;
                    invalidate(state.storage_hwnd);
                }
            });
            0
        }
        WM_LBUTTONUP => {
            let mut release = false;
            with_app(|state| {
                if state.storage.scrollbar_dragging {
                    state.storage.scrollbar_dragging = false;
                    release = true;
                    invalidate(state.storage_hwnd);
                }
            });
            if release {
                unsafe { ReleaseCapture() };
            }
            0
        }
        WM_CAPTURECHANGED => {
            with_app(|state| {
                if state.storage.scrollbar_dragging {
                    state.storage.scrollbar_dragging = false;
                    invalidate(state.storage_hwnd);
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            with_app(|state| {
                if !state.storage.scrollbar_dragging && state.storage.hovered.take().is_some() {
                    invalidate(state.storage_hwnd);
                }
            });
            0
        }
        WM_KEYDOWN => {
            with_app(hide_hover_tooltip);
            let vk = wparam as u16;
            with_app(|state| {
                if state.storage.search_focused {
                    if vk == VK_BACK {
                        state.storage.query.pop();
                        state.storage.scroll_px = 0.0;
                        reset_caret_blink(state);
                        request_storage_refresh(state);
                        invalidate(state.storage_hwnd);
                    } else if vk == VK_ESCAPE {
                        if !state.storage.query.is_empty() {
                            state.storage.query.clear();
                            state.storage.scroll_px = 0.0;
                            reset_caret_blink(state);
                            request_storage_refresh(state);
                        } else {
                            state.storage.search_focused = false;
                            sync_caret_timer(state);
                        }
                        invalidate(state.storage_hwnd);
                    }
                } else if vk == VK_ESCAPE {
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                }
            });
            0
        }
        WM_CHAR => {
            let unit = wparam as u32;
            if let Some(ch) = char::from_u32(unit)
                && !ch.is_control()
            {
                with_app(|state| {
                    if state.storage.search_focused {
                        state.storage.query.push(ch);
                        state.storage.scroll_px = 0.0;
                        reset_caret_blink(state);
                        request_storage_refresh(state);
                        invalidate(state.storage_hwnd);
                    }
                });
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            let mut capture_sb = false;
            with_app(|state| {
                let (w, h) = client_size(state.storage_hwnd);
                state.storage.search_focused = false;
                if let Some(hit) = state.storage.hit_test(w, h, x, y) {
                    match hit {
                        StorageHit::FilterChip(chip) => {
                            state.storage.chip = chip;
                            state.storage.scroll_px = 0.0;
                            state.storage.selected.clear();
                            request_storage_refresh(state);
                        }
                        StorageHit::SearchBox => {
                            state.storage.search_focused = true;
                            reset_caret_blink(state);
                        }
                        StorageHit::SearchClear => {
                            state.storage.query.clear();
                            state.storage.scroll_px = 0.0;
                            state.storage.search_focused = true;
                            reset_caret_blink(state);
                            request_storage_refresh(state);
                        }
                        StorageHit::CycleAge => {
                            state.storage.age_filter = state.storage.age_filter.next();
                            state.storage.scroll_px = 0.0;
                            request_storage_refresh(state);
                        }
                        StorageHit::CycleSort => {
                            state.storage.sort = state.storage.sort.next();
                            state.storage.scroll_px = 0.0;
                            request_storage_refresh(state);
                        }
                        StorageHit::ScrollbarThumb => {
                            if let Some((_, thumb)) = state.storage.scrollbar_metrics(w, h) {
                                state.storage.scrollbar_dragging = true;
                                state.storage.scrollbar_drag_offset_y = y - thumb.top;
                                capture_sb = true;
                            }
                        }
                        StorageHit::ScrollbarTrack => {
                            if let Some((track, thumb)) = state.storage.scrollbar_metrics(w, h) {
                                let span = (track.height() - thumb.height()).max(1.0);
                                let ratio = (y - track.top - thumb.height() * 0.5) / span;
                                state.storage.scroll_to_ratio(ratio, h);
                                state.storage.scrollbar_dragging = true;
                                state.storage.scrollbar_drag_offset_y = thumb.height() * 0.5;
                                capture_sb = true;
                                queue_visible_storage_thumbs(state);
                            }
                        }
                        StorageHit::Checkbox(id) => {
                            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
                            if shift {
                                state.storage.select_range_to(id);
                            } else {
                                state.storage.toggle_select(id);
                            }
                        }
                        StorageHit::InspectFormats(id) => {
                            if state.storage.expanded == Some(id) {
                                state.storage.expanded = None;
                                state.storage.expanded_detail.clear();
                            } else {
                                state.storage.expanded = Some(id);
                                state.storage.expanded_detail = "Loading...".to_string();
                                state.worker.send(WorkerJob::LoadFormatsMeta(id));
                            }
                        }
                        StorageHit::SelectVisible => {
                            state.storage.toggle_visible();
                        }
                        StorageHit::DeleteSelected => {
                            let ids: Vec<ClipId> = state
                                .storage
                                .rows
                                .iter()
                                .filter(|r| state.storage.selected.contains(&r.id))
                                .map(|r| r.id)
                                .collect();
                            let bytes: u64 = state
                                .storage
                                .rows
                                .iter()
                                .filter(|r| state.storage.selected.contains(&r.id))
                                .map(|r| r.size_bytes)
                                .sum();
                            if !ids.is_empty() {
                                state.index.remove_ids(&ids);
                                for id in &ids {
                                    state.summaries.remove(id);
                                }
                                state.storage.rows.retain(|r| !state.storage.selected.contains(&r.id));
                                state.storage.selected.clear();
                                state.undo.push(ids.clone(), bytes, now_unix_ms());
                                state.storage.undo_count += ids.len();
                                state.storage.undo_bytes += bytes;
                                refresh_popup_results(state);
                                unsafe {
                                    SetTimer(
                                        state.msg_hwnd.as_raw(),
                                        TIMER_UNDO_FLUSH,
                                        UNDO_GRACE_MS as u32,
                                        None,
                                    );
                                }
                            }
                        }
                        StorageHit::Undo => undo_last_delete(state),
                    }
                }
                sync_caret_timer(state);
                invalidate(state.storage_hwnd);
            });
            if capture_sb {
                unsafe { SetCapture(hwnd) };
            }
            0
        }
        WM_CLOSE => {
            with_app(|state| {
                state.storage.search_focused = false;
                state.storage.scrollbar_dragging = false;
                state.storage.hovered = None;
                state.storage.rows.clear();
                state.storage_thumbs.clear();
                state.worker.send(WorkerJob::TrimMemory);
                sync_caret_timer(state);
            });
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
                with_app(|state| {
                    if IsWindowVisible(state.popup_hwnd.as_raw()) == 0
                        && IsWindowVisible(state.settings_hwnd.as_raw()) == 0
                        && IsWindowVisible(state.props_hwnd.as_raw()) == 0
                        && IsWindowVisible(state.compare_hwnd.as_raw()) == 0
                    {
                        trim_working_set();
                    }
                });
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.settings_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe {
                BeginPaint(hwnd, &mut ps);
            }
            with_app(|state| {
                let (w, h) = client_size(state.settings_hwnd);
                let palette = active_palette(state);
                if unsafe { IsWindowVisible(hwnd) } != 0 {
                    ensure_target(
                        &mut state.settings_rt,
                        &state.d2d,
                        state.settings_hwnd,
                        SETTINGS_WIDTH,
                        SETTINGS_HEIGHT,
                    );
                }
                if let Some(rt) = &state.settings_rt {
                    render_settings(rt, &state.d2d, palette, &state.settings, w, h);
                }
            });
            unsafe {
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_SETCURSOR => {
            if (lparam as u32 & 0xffff) == HTCLIENT {
                let (x, y) = cursor_client_point(hwnd);
                let mut cursor = IDC_ARROW;
                with_app(|state| {
                    let (w, h) = client_size(state.settings_hwnd);
                    cursor = match state.settings.hit_test(w, h, x, y) {
                        Some(
                            SettingsHit::IncludedAppsInput
                            | SettingsHit::ExcludedAppsInput
                            | SettingsHit::CustomFormatInput
                            | SettingsHit::PerAppExeInput,
                        ) => IDC_IBEAM,
                        Some(_) => IDC_HAND,
                        None => IDC_ARROW,
                    };
                });
                set_cursor(cursor);
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.settings_hwnd);
                let next = state.settings.hit_test(w, h, x, y);
                if next != state.settings.hovered {
                    state.settings.hovered = next;
                    invalidate(state.settings_hwnd);
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            with_app(|state| {
                if state.settings.hovered.take().is_some() {
                    invalidate(state.settings_hwnd);
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            let mut browse_db_ctx: Option<(WindowHandle, Option<PathBuf>)> = None;
            with_app(|state| {
                let (w, h) = client_size(state.settings_hwnd);
                let prev_recording = state.settings.recording_slot;
                state.settings.active_field = None;
                state.settings.caret_visible = false;
                let clicked = state.settings.hit_test(w, h, x, y);
                let keep_recording = match (prev_recording, clicked) {
                    (Some(s), Some(SettingsHit::HotkeySlot(c) | SettingsHit::HotkeyWin(c))) => {
                        s == c
                    }
                    _ => false,
                };
                if prev_recording.is_some() && !keep_recording {
                    stop_hotkey_recording(state);
                }
                if let Some(hit) = clicked {
                    match hit {
                        SettingsHit::Tab(tab) => {
                            state.settings.active_tab = tab;
                            if tab == SettingsTab::Shortcuts {
                                state.settings.shortcuts_page = ShortcutsPage::Main;
                            }
                            state.settings.hotkey_error = None;
                            if tab == SettingsTab::Types {
                                state.settings.live_clipboard_formats =
                                    list_current_clipboard_formats(
                                        state.msg_hwnd,
                                        state.registered,
                                    );
                            } else if tab == SettingsTab::StatsAbout {
                                state.worker.send(WorkerJob::LoadStats);
                            }
                        }
                        SettingsHit::HotkeySlot(slot) => {
                            start_hotkey_recording(state, slot, None);
                        }
                        SettingsHit::HotkeyWin(slot) => {
                            toggle_slot_win_modifier(state, slot);
                        }
                        SettingsHit::Theme(mode) => {
                            state.settings.theme = mode;
                        }
                        SettingsHit::Placement(choice) => {
                            state.settings.placement = choice;
                        }
                        SettingsHit::CycleFontFamily => state.settings.cycle_font_family(),
                        SettingsHit::CycleFontSize => state.settings.cycle_font_size(),
                        SettingsHit::ResetFont => state.settings.reset_font(),
                        SettingsHit::ToggleAutostart => {
                            state.settings.autostart = !state.settings.autostart;
                        }
                        SettingsHit::ToggleStartMenu => {
                            state.settings.show_in_start_menu = !state.settings.show_in_start_menu;
                        }
                        SettingsHit::ToggleHideOnHotkey => {
                            state.settings.hide_on_hotkey_if_visible =
                                !state.settings.hide_on_hotkey_if_visible;
                        }
                        SettingsHit::TogglePasteAfterSelect => {
                            state.settings.paste_after_select = !state.settings.paste_after_select;
                        }
                        SettingsHit::ToggleUpdateOrderOnPaste => {
                            state.settings.update_order_on_paste =
                                !state.settings.update_order_on_paste;
                        }
                        SettingsHit::ToggleLastTenSendPaste => {
                            state.settings.last_ten_send_paste =
                                !state.settings.last_ten_send_paste;
                        }
                        SettingsHit::ToggleLastTenUpdateOrder => {
                            state.settings.last_ten_update_order =
                                !state.settings.last_ten_update_order;
                        }
                        SettingsHit::ToggleLastTenUseGroup => {
                            state.settings.last_ten_use_active_group =
                                !state.settings.last_ten_use_active_group;
                        }
                        SettingsHit::OpenPerAppPaste => {
                            state.settings.shortcuts_page = ShortcutsPage::PerAppPaste;
                            state.settings.hotkey_error = None;
                        }
                        SettingsHit::OpenQuickPasteKeys => {
                            state.settings.shortcuts_page = ShortcutsPage::QuickPasteKeys;
                            state.settings.hotkey_error = None;
                        }
                        SettingsHit::BackToShortcuts => {
                            state.settings.shortcuts_page = ShortcutsPage::Main;
                            state.settings.hotkey_error = None;
                        }
                        SettingsHit::PerAppExeInput => {
                            state.settings.active_field = Some(SettingsField::PerAppExe);
                            reset_caret_blink(state);
                        }
                        SettingsHit::AddPerAppPaste => {
                            let exe = state.settings.per_app_exe_draft.clone();
                            let combo = state.settings.per_app_combo_draft.clone();
                            if parse_key_combo(combo.trim()).is_some()
                                && state.settings.upsert_per_app_paste(&exe, &combo)
                            {
                                state.settings.per_app_exe_draft.clear();
                                state.settings.per_app_combo_draft.clear();
                                state.settings.hotkey_error = None;
                            } else {
                                state.settings.hotkey_error = Some(
                                    "Enter an executable name and record a paste shortcut."
                                        .to_string(),
                                );
                            }
                        }
                        SettingsHit::RemovePerAppPaste(idx) => {
                            if idx < state.settings.per_app_entries.len() {
                                state.settings.per_app_entries.remove(idx);
                            }
                        }
                        SettingsHit::ApplyPerAppPreset(idx) => {
                            if let Some(&(exe, combo)) = PER_APP_PRESETS.get(idx) {
                                state.settings.upsert_per_app_paste(exe, combo);
                                state.settings.hotkey_error = None;
                            }
                        }
                        SettingsHit::ToggleShowSlotNumbers => {
                            state.settings.show_slot_numbers = !state.settings.show_slot_numbers;
                        }
                        SettingsHit::ToggleEnableCtrlNumPaste => {
                            state.settings.enable_ctrl_num_paste =
                                !state.settings.enable_ctrl_num_paste;
                        }
                        SettingsHit::ResetQuickPasteKeys => {
                            state.settings.reset_popup_keys();
                            state.settings.hotkey_error = None;
                        }
                        SettingsHit::CycleMaxClips => state.settings.cycle_max_clips(),
                        SettingsHit::CycleMaxBytes => state.settings.cycle_max_bytes(),
                        SettingsHit::CycleMaxAge => state.settings.cycle_max_age(),
                        SettingsHit::BrowseDbFolder => {
                            let init = state
                                .settings
                                .data_dir_override
                                .as_deref()
                                .map(PathBuf::from)
                                .or_else(|| {
                                    state
                                        .config
                                        .resolve_db_path(&state.config_path)
                                        .parent()
                                        .map(std::path::Path::to_path_buf)
                                });
                            browse_db_ctx = Some((state.settings_hwnd, init));
                        }
                        SettingsHit::ResetDbFolder => {
                            if state.settings.data_dir_override.take().is_some() {
                                state.settings.db_dir_changed = true;
                            }
                        }
                        SettingsHit::IncludedAppsInput => {
                            state.settings.active_field = Some(SettingsField::IncludedApps);
                            reset_caret_blink(state);
                        }
                        SettingsHit::ExcludedAppsInput => {
                            state.settings.active_field = Some(SettingsField::ExcludedApps);
                            reset_caret_blink(state);
                        }
                        SettingsHit::CustomFormatInput => {
                            state.settings.active_field = Some(SettingsField::CustomFormat);
                            reset_caret_blink(state);
                        }
                        SettingsHit::AddCustomFormat => {
                            let draft = state.settings.custom_format_draft.clone();
                            if state.settings.add_custom_format(&draft) {
                                state.settings.custom_format_draft.clear();
                            }
                        }
                        SettingsHit::RemoveCustomFormat(idx) => {
                            if idx < state.settings.custom_formats.len() {
                                state.settings.custom_formats.remove(idx);
                            }
                        }
                        SettingsHit::RefreshClipboardFormats => {
                            state.settings.live_clipboard_formats =
                                list_current_clipboard_formats(state.msg_hwnd, state.registered);
                        }
                        SettingsHit::AddClipboardFormat(idx) => {
                            if let Some(name) =
                                state.settings.live_clipboard_formats.get(idx).cloned()
                            {
                                let _ = state.settings.add_custom_format(&name);
                            }
                        }
                        SettingsHit::RefreshStats => {
                            state.worker.send(WorkerJob::LoadStats);
                        }
                        SettingsHit::ResetTripOdometer => {
                            state.config.stats_trip_copies = 0;
                            state.config.stats_trip_pastes = 0;
                            state.settings.stats_trip_copies = 0;
                            state.settings.stats_trip_pastes = 0;
                            let _ = state.config.save(&state.config_path);
                        }
                        SettingsHit::Cancel => {
                            stop_hotkey_recording(state);
                            state.settings.hovered = None;
                            unsafe { ShowWindow(hwnd, SW_HIDE) };
                        }
                        SettingsHit::Save => save_settings(state),
                    }
                }
                sync_caret_timer(state);
                invalidate(state.settings_hwnd);
            });
            if let Some((owner, init_dir)) = browse_db_ctx {
                // Run modal folder picker outside `with_app` so nested messages never re-borrow `APP`.
                if let Some(chosen) =
                    pick_folder(owner, "Select Diptych Database Folder", init_dir.as_deref())
                {
                    with_app(|state| {
                        state.settings.data_dir_override = Some(chosen.display().to_string());
                        state.settings.db_dir_changed = true;
                        invalidate(state.settings_hwnd);
                    });
                }
            }
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam as u16;
            let mut handled = false;
            with_app(|state| {
                if let Some(slot) = state.settings.recording_slot {
                    handled = true;
                    if vk == VK_ESCAPE {
                        stop_hotkey_recording(state);
                        invalidate(state.settings_hwnd);
                        return;
                    }
                    let held = held_modifiers();
                    if (vk == VK_DELETE || vk == VK_BACK)
                        && held == 0
                        && slot != HotkeySlot::PrimaryActivate
                    {
                        state.settings.set_slot_value(slot, String::new());
                        state.settings.hotkey_error = None;
                        stop_hotkey_recording(state);
                        invalidate(state.settings_hwnd);
                        return;
                    }
                    let mods = held | if state.settings.recording_win { MOD_WIN } else { 0 };
                    let is_local_slot =
                        matches!(slot, HotkeySlot::PerAppDraft | HotkeySlot::PopupKey(_));
                    if let Some(label) = format_hotkey(mods, vk) {
                        let is_fn_key = (0x70..=0x7B).contains(&vk);
                        let is_safe_bare = matches!(vk, VK_DELETE | VK_INSERT);
                        let valid = mods != 0 || is_fn_key || (is_local_slot && is_safe_bare);
                        if valid {
                            let candidate = HotkeySpec {
                                modifiers: mods,
                                vk,
                                label: label.clone(),
                            };
                            if let Some(owner) =
                                find_hotkey_conflict(&state.settings, slot, &candidate)
                            {
                                // Stop recording so the subsequent WM_KEYUP does not clear the conflict error.
                                stop_hotkey_recording(state);
                                state.settings.hotkey_error = Some(format!(
                                    "{label} is already used by {}",
                                    hotkey_slot_label(owner)
                                ));
                            } else {
                                state.settings.set_slot_value(slot, label);
                                state.settings.hotkey_error = None;
                                stop_hotkey_recording(state);
                            }
                        } else {
                            state.settings.hotkey_error = Some(if is_local_slot {
                                "Use Ctrl, Shift, Alt, F1–F12, Insert, or Delete".to_string()
                            } else {
                                "Use Ctrl, Shift, Alt, Win, or F1–F12".to_string()
                            });
                        }
                    } else {
                        update_live_hotkey_preview(state);
                    }
                    invalidate(state.settings_hwnd);
                } else if msg == WM_KEYDOWN
                    && vk == VK_RETURN
                    && state.settings.active_field == Some(SettingsField::PerAppExe)
                {
                    handled = true;
                    let exe = state.settings.per_app_exe_draft.clone();
                    let combo = state.settings.per_app_combo_draft.clone();
                    if !exe.trim().is_empty() && combo.trim().is_empty() {
                        state.settings.active_field = None;
                        start_hotkey_recording(state, HotkeySlot::PerAppDraft, Some(false));
                    } else if parse_key_combo(combo.trim()).is_some()
                        && state.settings.upsert_per_app_paste(&exe, &combo)
                    {
                        state.settings.per_app_exe_draft.clear();
                        state.settings.per_app_combo_draft.clear();
                        state.settings.hotkey_error = None;
                    }
                    reset_caret_blink(state);
                    invalidate(state.settings_hwnd);
                } else if msg == WM_KEYDOWN && vk == VK_RETURN
                    && state.settings.active_field == Some(SettingsField::CustomFormat)
                {
                    handled = true;
                    let draft = state.settings.custom_format_draft.clone();
                    if state.settings.add_custom_format(&draft) {
                        state.settings.custom_format_draft.clear();
                    }
                    reset_caret_blink(state);
                    invalidate(state.settings_hwnd);
                } else if msg == WM_KEYDOWN && vk == VK_BACK {
                    if let Some(field) = state.settings.active_field {
                        handled = true;
                        match field {
                            SettingsField::IncludedApps => {
                                state.settings.included_apps.pop();
                            }
                            SettingsField::ExcludedApps => {
                                state.settings.excluded_apps.pop();
                            }
                            SettingsField::CustomFormat => {
                                state.settings.custom_format_draft.pop();
                            }
                            SettingsField::PerAppExe => {
                                state.settings.per_app_exe_draft.pop();
                            }
                        }
                        reset_caret_blink(state);
                        invalidate(state.settings_hwnd);
                    }
                } else if msg == WM_KEYDOWN && vk == VK_ESCAPE {
                    handled = true;
                    if state.settings.active_tab == SettingsTab::Shortcuts
                        && state.settings.shortcuts_page != ShortcutsPage::Main
                    {
                        state.settings.shortcuts_page = ShortcutsPage::Main;
                        state.settings.active_field = None;
                        state.settings.hotkey_error = None;
                        sync_caret_timer(state);
                        invalidate(state.settings_hwnd);
                    } else {
                        state.settings.active_field = None;
                        state.settings.hovered = None;
                        sync_caret_timer(state);
                        unsafe { ShowWindow(hwnd, SW_HIDE) };
                    }
                }
            });
            if handled {
                0
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let mut handled = false;
            with_app(|state| {
                if state.settings.is_recording() {
                    handled = true;
                    update_live_hotkey_preview(state);
                    invalidate(state.settings_hwnd);
                }
            });
            if handled {
                0
            } else {
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
        WM_CHAR => {
            let unit = wparam as u32;
            if let Some(ch) = char::from_u32(unit)
                && !ch.is_control()
            {
                with_app(|state| {
                    if !state.settings.is_recording()
                        && let Some(field) = state.settings.active_field
                    {
                        match field {
                            SettingsField::IncludedApps => state.settings.included_apps.push(ch),
                            SettingsField::ExcludedApps => state.settings.excluded_apps.push(ch),
                            SettingsField::CustomFormat => {
                                state.settings.custom_format_draft.push(ch);
                            }
                            SettingsField::PerAppExe => {
                                state.settings.per_app_exe_draft.push(ch);
                            }
                        }
                        reset_caret_blink(state);
                        invalidate(state.settings_hwnd);
                    }
                });
            }
            0
        }
        WM_CLOSE => {
            with_app(|state| {
                stop_hotkey_recording(state);
                state.settings.active_field = None;
                state.settings.hovered = None;
                sync_caret_timer(state);
            });
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn props_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.props_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            with_app(|state| {
                let (w, h) = client_size(state.props_hwnd);
                let palette = active_palette(state);
                if unsafe { IsWindowVisible(hwnd) } != 0 {
                    ensure_target(
                        &mut state.props_rt,
                        &state.d2d,
                        state.props_hwnd,
                        PROPERTIES_WIDTH,
                        PROPERTIES_HEIGHT,
                    );
                }
                if let Some(rt) = &state.props_rt {
                    render_properties(rt, &state.d2d, palette, &state.props, w, h);
                }
            });
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_SETCURSOR => {
            if (lparam as u32 & 0xffff) == HTCLIENT {
                let (x, y) = cursor_client_point(hwnd);
                let mut cursor = IDC_ARROW;
                with_app(|state| {
                    let (w, h) = client_size(state.props_hwnd);
                    cursor = match state.props.hit_test(w, h, x, y) {
                        Some(PropertiesHit::TextInput) => IDC_IBEAM,
                        Some(_) => IDC_HAND,
                        None => IDC_ARROW,
                    };
                });
                set_cursor(cursor);
                return 1;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.props_hwnd);
                let next = state.props.hit_test(w, h, x, y);
                if next != state.props.hovered {
                    state.props.hovered = next;
                    invalidate(state.props_hwnd);
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            with_app(|state| {
                if state.props.hovered.take().is_some() {
                    invalidate(state.props_hwnd);
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.props_hwnd);
                state.props.editing_text = false;
                if let Some(hit) = state.props.hit_test(w, h, x, y) {
                    match hit {
                        PropertiesHit::TogglePin => state.props.pinned = !state.props.pinned,
                        PropertiesHit::CycleGroup => state.props.cycle_group(),
                        PropertiesHit::TextInput => {
                            state.props.editing_text = true;
                            reset_caret_blink(state);
                        }
                        PropertiesHit::Cancel => {
                            state.props.hovered = None;
                            unsafe { ShowWindow(hwnd, SW_HIDE) };
                        }
                        PropertiesHit::Save => save_properties(state, false),
                        PropertiesHit::SaveAndPaste => save_properties(state, true),
                    }
                }
                sync_caret_timer(state);
                invalidate(state.props_hwnd);
            });
            0
        }
        WM_KEYDOWN => {
            with_app(hide_hover_tooltip);
            let vk = wparam as u16;
            with_app(|state| match vk {
                VK_ESCAPE => {
                    state.props.editing_text = false;
                    state.props.hovered = None;
                    sync_caret_timer(state);
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                }
                VK_BACK if state.props.editing_text => {
                    if let Some(body) = state.props.editable_text.as_mut() {
                        body.pop();
                    }
                    reset_caret_blink(state);
                    invalidate(state.props_hwnd);
                }
                VK_RETURN if state.props.editing_text => {
                    if let Some(body) = state.props.editable_text.as_mut() {
                        body.push('\n');
                    }
                    reset_caret_blink(state);
                    invalidate(state.props_hwnd);
                }
                _ => {}
            });
            0
        }
        WM_CHAR => {
            let unit = wparam as u32;
            if let Some(ch) = char::from_u32(unit)
                && !ch.is_control()
            {
                with_app(|state| {
                    if state.props.editing_text
                        && let Some(body) = state.props.editable_text.as_mut()
                    {
                        body.push(ch);
                        reset_caret_blink(state);
                        invalidate(state.props_hwnd);
                    }
                });
            }
            0
        }
        WM_CLOSE => {
            with_app(|state| {
                state.props.editing_text = false;
                state.props.hovered = None;
                sync_caret_timer(state);
            });
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn compare_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.compare_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            with_app(|state| {
                let (w, h) = client_size(state.compare_hwnd);
                let palette = active_palette(state);
                if unsafe { IsWindowVisible(hwnd) } != 0 {
                    ensure_target(
                        &mut state.compare_rt,
                        &state.d2d,
                        state.compare_hwnd,
                        COMPARE_WIDTH,
                        COMPARE_HEIGHT,
                    );
                }
                if let Some(rt) = &state.compare_rt {
                    render_compare(rt, &state.d2d, palette, &state.compare, w, h);
                }
            });
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) as f32 / 120.0;
            with_app(|state| {
                let (_, h) = client_size(state.compare_hwnd);
                let visible_h = (h - 46.0).max(COMPARE_LINE_HEIGHT);
                let max_px = (state.compare.lines.len() as f32 * COMPARE_LINE_HEIGHT - visible_h)
                    .max(0.0);
                state.compare.scroll_px = (state.compare.scroll_px - delta * 60.0).clamp(0.0, max_px);
                invalidate(state.compare_hwnd);
            });
            0
        }
        WM_KEYDOWN if wparam as u16 == VK_ESCAPE => {
            with_app(|state| {
                state.compare.lines.clear();
            });
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        WM_CLOSE => {
            with_app(|state| {
                state.compare.lines.clear();
            });
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn tooltip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SIZE => {
            let (w, h) = client_size(WindowHandle::from_raw(hwnd));
            with_app(|state| {
                if let Some(rt) = &state.tooltip_rt {
                    unsafe {
                        let _ = rt.Resize(&D2D_SIZE_U {
                            width: w as u32,
                            height: h as u32,
                        });
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(hwnd, &mut ps) };
            with_app(|state| {
                let (w, h) = client_size(state.tooltip_hwnd);
                let palette = active_palette(state);
                if unsafe { IsWindowVisible(hwnd) } != 0 {
                    ensure_target(
                        &mut state.tooltip_rt,
                        &state.d2d,
                        state.tooltip_hwnd,
                        TOOLTIP_MIN_WIDTH,
                        TOOLTIP_MIN_HEIGHT,
                    );
                }
                if let Some(rt) = &state.tooltip_rt {
                    render_tooltip(
                        rt,
                        &state.d2d,
                        palette,
                        &state.tooltip,
                        state.tooltip_bmp.as_ref(),
                        w,
                        h,
                    );
                }
            });
            unsafe { EndPaint(hwnd, &ps) };
            0
        }
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod hotkey_conflict_tests {
    use super::*;

    #[test]
    fn detects_global_conflicts_across_tabs_and_normalizes_order() {
        let mut s = SettingsState {
            hotkey_label: "Ctrl+/".to_string(),
            ..SettingsState::default()
        };
        s.last_ten_hotkeys[0] = "shift+ctrl+f1".to_string();
        s.buffer_hotkeys[1][0] = "Ctrl+Alt+B".to_string();

        let dup_pos2 = parse_key_combo("Ctrl+Shift+F1").unwrap();
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::LastTen(1), &dup_pos2),
            Some(HotkeySlot::LastTen(0))
        );
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::LastTen(0), &dup_pos2),
            None
        );
        let dup_buf = parse_key_combo("Ctrl+Alt+B").unwrap();
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::LastTen(2), &dup_buf),
            Some(HotkeySlot::BufferCopy(1))
        );
        assert!(find_any_duplicate_hotkey(&s).is_none());

        s.last_ten_hotkeys[1] = "Ctrl+Shift+F1".to_string();
        let (a, b, label) = find_any_duplicate_hotkey(&s).unwrap();
        assert_eq!((a, b, label.as_str()), (HotkeySlot::LastTen(0), HotkeySlot::LastTen(1), "Ctrl+Shift+F1"));
    }

    #[test]
    fn separates_global_popup_and_per_app_scopes() {
        let mut s = SettingsState {
            hotkey_label: "Ctrl+`".to_string(),
            ..SettingsState::default()
        };
        s.popup_keys[0] = "F3".to_string();
        s.popup_keys[1] = "Shift+Enter".to_string();

        let f3 = parse_key_combo("F3").unwrap();
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::PopupKey(2), &f3),
            Some(HotkeySlot::PopupKey(0))
        );
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::LastTen(0), &f3),
            None
        );
        assert_eq!(
            find_hotkey_conflict(&s, HotkeySlot::PerAppDraft, &f3),
            None
        );
        assert!(find_any_duplicate_hotkey(&s).is_none());

        s.popup_keys[2] = "F3".to_string();
        let (a, b, label) = find_any_duplicate_hotkey(&s).unwrap();
        assert_eq!((a, b, label.as_str()), (HotkeySlot::PopupKey(0), HotkeySlot::PopupKey(2), "F3"));
    }
}
