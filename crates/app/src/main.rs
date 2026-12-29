mod cli;
mod config;
mod worker;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::ptr;

use diptych_core::{ClipId, ClipSummary, SearchIndex, SearchMode, UndoQueue, format_bytes};
use diptych_platform_win32::{
    PopupAnchorMode, RegisteredFormats, SingleInstanceGuard, TrayIcon, WindowHandle,
    add_clipboard_listener, clamp_window_to_monitor, flush_ole_clipboard, is_system_dark_mode,
    position_popup_smart, read_clipboard_clip, register_global_hotkey, remove_clipboard_listener,
    restore_foreground, send_ctrl_v, set_autostart, to_wide_null, unregister_global_hotkey,
    write_clipboard_formats,
};
use diptych_store::{StorageQuery, StorageSort};
use diptych_ui::{
    D2dResources, FilterChip, POPUP_COMPACT_WIDTH, POPUP_HEIGHT, PopupHit, PopupRow, PopupState,
    PreviewContent, STORAGE_HEIGHT, STORAGE_WIDTH, StorageHit, StorageRow, StorageState, ThemeMode,
    ThemePalette, apply_dwm_chrome, create_bitmap_from_png, decode_png_premul_bgra,
    quick_slot_index_for_vk, render_popup, render_storage,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_CONTROL, MOD_NOREPEAT, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_F3,
    VK_OEM_3, VK_RETURN, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, FindWindowW, GetClientRect,
    GetCursorPos, GetForegroundWindow, GetMessageW, HWND_MESSAGE, HWND_NOTOPMOST, HWND_TOPMOST,
    IDC_ARROW, IDI_APPLICATION, KillTimer, LoadCursorW, LoadIconW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SW_HIDE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu,
    TranslateMessage, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLIPBOARDUPDATE, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
};

use crate::config::AppConfig;
use crate::worker::{WM_APP_WORKER_DONE, WorkerEvent, WorkerHandle, WorkerJob, now_unix_ms};

const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 2;
const WM_APP_SHOW_POPUP: u32 = WM_APP + 3;
const TIMER_UNDO_FLUSH: usize = 1;
const UNDO_GRACE_MS: i64 = 5_000;
const MAX_CACHED_THUMBS: usize = 256;

const MENU_OPEN: usize = 1001;
const MENU_STORAGE: usize = 1002;
const MENU_PAUSE: usize = 1003;
const MENU_THEME_SYSTEM: usize = 1004;
const MENU_THEME_DARK: usize = 1005;
const MENU_THEME_LIGHT: usize = 1006;
const MENU_RETENTION: usize = 1007;
const MENU_QUIT: usize = 1008;

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

struct AppState {
    config: AppConfig,
    theme_mode: ThemeMode,
    paused: bool,
    registered: RegisteredFormats,
    msg_hwnd: WindowHandle,
    popup_hwnd: WindowHandle,
    storage_hwnd: WindowHandle,
    last_foreground: WindowHandle,
    d2d: D2dResources,
    popup_rt: Option<ID2D1HwndRenderTarget>,
    storage_rt: Option<ID2D1HwndRenderTarget>,
    popup_thumbs: HashMap<ClipId, ID2D1Bitmap>,
    storage_thumbs: HashMap<ClipId, ID2D1Bitmap>,
    thumb_inflight: HashSet<ClipId>,
    summaries: HashMap<ClipId, ClipSummary>,
    index: SearchIndex,
    fts_generation: u64,
    hotkey_warning: Option<String>,
    popup: PopupState,
    storage: StorageState,
    undo: UndoQueue,
    worker: WorkerHandle,
    _tray: Option<TrayIcon>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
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
        if open_on_start {
            let class_w = to_wide_null("DiptychMsgWnd");
            // SAFETY: Static NUL-terminated class name lookup; `PostMessageW` is thread-safe.
            unsafe {
                let existing = FindWindowW(class_w.as_ptr(), ptr::null());
                if !existing.is_null() {
                    PostMessageW(existing, WM_APP_SHOW_POPUP, 0, 0);
                }
            }
        } else {
            eprintln!("Diptych is already running.");
        }
        return;
    };

    if config.autostart
        && let Ok(exe) = std::env::current_exe()
    {
        let _ = set_autostart(true, "Diptych", &exe);
    }

    let registered = match RegisteredFormats::register() {
        Ok(r) => r,
        Err(err) => {
            eprintln!("failed to register clipboard formats: {err}");
            std::process::exit(1);
        }
    };
    let d2d = match D2dResources::new() {
        Ok(d) => d,
        Err(err) => {
            eprintln!("failed to initialize Direct2D: {err}");
            std::process::exit(1);
        }
    };

    let msg_class = to_wide_null("DiptychMsgWnd");
    let popup_class = to_wide_null("DiptychPopupWnd");
    let storage_class = to_wide_null("DiptychStorageWnd");
    register_class(&msg_class, msg_wnd_proc, 0);
    register_class(&popup_class, popup_wnd_proc, CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS);
    register_class(&storage_class, storage_wnd_proc, CS_HREDRAW | CS_VREDRAW);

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
    let popup_hwnd = create_window(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
        &popup_class,
        "Diptych",
        WS_POPUP,
        100,
        100,
        POPUP_COMPACT_WIDTH as i32,
        POPUP_HEIGHT as i32,
        WindowHandle::NULL,
    );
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

    let theme_mode: ThemeMode = config.theme.into();
    let palette = ThemePalette::resolve(theme_mode, is_system_dark_mode());
    apply_dwm_chrome(popup_hwnd.0, palette.is_dark);
    apply_dwm_chrome(storage_hwnd.0, palette.is_dark);

    let popup_rt = d2d
        .create_target(popup_hwnd.0, POPUP_COMPACT_WIDTH as u32, POPUP_HEIGHT as u32)
        .ok();
    let storage_rt = d2d
        .create_target(storage_hwnd.0, STORAGE_WIDTH as u32, STORAGE_HEIGHT as u32)
        .ok();

    let _ = add_clipboard_listener(msg_hwnd);
    let hotkey_warning = register_global_hotkey(
        msg_hwnd,
        HOTKEY_ID,
        MOD_CONTROL | MOD_NOREPEAT,
        u32::from(VK_OEM_3),
    )
    .err()
    .map(|_| "Ctrl+` in use by another app — click tray icon to open".to_string());

    let icon = load_app_icon();
    let tooltip = if hotkey_warning.is_some() {
        "Diptych — Ctrl+` in use (click to open)"
    } else {
        "Diptych — Clipboard Manager (Ctrl+`)"
    };
    let tray = TrayIcon::add(msg_hwnd, TRAY_ID, WM_TRAY_CALLBACK, icon, tooltip).ok();

    let worker = WorkerHandle::spawn(msg_hwnd, db_path, policy, config.retention_policy());
    worker.send(WorkerJob::LoadInitialSummaries);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(AppState {
            config,
            theme_mode,
            paused: false,
            registered,
            msg_hwnd,
            popup_hwnd,
            storage_hwnd,
            last_foreground: WindowHandle::NULL,
            d2d,
            popup_rt,
            storage_rt,
            popup_thumbs: HashMap::new(),
            storage_thumbs: HashMap::new(),
            thumb_inflight: HashSet::new(),
            summaries: HashMap::new(),
            index: SearchIndex::new(),
            fts_generation: 0,
            hotkey_warning,
            popup: PopupState::default(),
            storage: StorageState::default(),
            undo: UndoQueue::new(UNDO_GRACE_MS),
            worker,
            _tray: tray,
        });
    });

    if open_on_start {
        with_app(|state| show_popup(state, state.config.placement.into()));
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
            unregister_global_hotkey(state.msg_hwnd, HOTKEY_ID);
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
    let effective = state.popup.effective_query();
    let result = state.index.search(&effective, 250);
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
            })
        })
        .collect();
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

fn queue_visible_storage_thumbs(state: &mut AppState) {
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
    state.popup.preview_open = !state.popup.preview_open;
    let w = state.popup.desired_width() as i32;
    let h = POPUP_HEIGHT as i32;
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
    }
    invalidate(state.popup_hwnd);
}

fn request_selected_preview(state: &mut AppState) {
    let next_id = state.popup.selected_row().map(|r| r.id);
    if next_id == state.popup.preview_clip_id {
        return;
    }
    state.popup.preview_clip_id = next_id;
    state.popup.preview = PreviewContent::Empty;
    state.popup.preview_formats.clear();
    if let Some(id) = next_id {
        state.worker.send(WorkerJob::LoadPreview(id));
    }
}

fn show_popup(state: &mut AppState, mode: PopupAnchorMode) {
    // SAFETY: Queries current foreground window before activating Diptych popup.
    let fg = WindowHandle::from_raw(unsafe { GetForegroundWindow() });
    if fg != state.popup_hwnd && fg != state.storage_hwnd {
        state.last_foreground = fg;
    }

    let desired_w = state.popup.desired_width() as i32;
    let desired_h = POPUP_HEIGHT as i32;
    let (x, y) = position_popup_smart(desired_w, desired_h, mode);
    state.popup.chip = FilterChip::All;
    state.popup.query.clear();
    state.popup.selected = 0;
    state.popup.scroll_offset = 0;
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

fn hide_popup(state: &mut AppState) {
    state.popup.chip = FilterChip::All;
    state.popup.query.clear();
    state.popup.selected = 0;
    state.popup.scroll_offset = 0;
    unsafe {
        ShowWindow(state.popup_hwnd.as_raw(), SW_HIDE);
    }
}

fn show_storage(state: &mut AppState) {
    request_storage_refresh(state);
    unsafe {
        ShowWindow(state.storage_hwnd.as_raw(), SW_SHOW);
        SetForegroundWindow(state.storage_hwnd.as_raw());
    }
    invalidate(state.storage_hwnd);
}

fn request_storage_refresh(state: &AppState) {
    state.worker.send(WorkerJob::LoadStorage(StorageQuery {
        kind: state.storage.chip.filter_kind(),
        min_size_bytes: state.storage.chip.min_bytes(),
        sort: StorageSort::SizeDesc,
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
        unsafe {
            KillTimer(state.msg_hwnd.as_raw(), TIMER_UNDO_FLUSH);
        }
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
            WorkerEvent::ClipCaptured {
                summary,
                deduplicated,
                ephemeral_warning,
            } => {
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
                png_bytes,
                formats,
            } => {
                if state.popup.preview_clip_id != Some(id) {
                    continue;
                }
                state.popup.preview_formats = formats
                    .iter()
                    .map(|f| format!("{} ({})", f.format.as_str(), format_bytes(f.stored_size_bytes)))
                    .collect();
                state.popup.preview = if let Some(png) = png_bytes
                    && let Some((w, h, _)) = decode_png_premul_bgra(&png)
                {
                    PreviewContent::ImageMeta {
                        width: w,
                        height: h,
                        png_bytes: png,
                    }
                } else if let Some(t) = text {
                    PreviewContent::Text(t)
                } else {
                    PreviewContent::Note("No inline preview available.".to_string())
                };
                invalidate(state.popup_hwnd);
            }
            WorkerEvent::ThumbnailLoaded {
                id,
                png_bytes,
                upgraded_preview,
            } => {
                state.thumb_inflight.remove(&id);
                if state.popup_thumbs.len() >= MAX_CACHED_THUMBS {
                    state.popup_thumbs.clear();
                    state.popup.thumb_dims.clear();
                }
                if state.storage_thumbs.len() >= MAX_CACHED_THUMBS {
                    state.storage_thumbs.clear();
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
                if let Some(rt) = &state.storage_rt
                    && let Some(bmp) = create_bitmap_from_png(rt, &png_bytes)
                {
                    state.storage_thumbs.insert(id, bmp);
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
                        })
                    })
                    .collect();
                state.popup.selected = 0;
                state.popup.scroll_offset = 0;
                state.popup.status_hint = Some(format!("{} full-text match(es)", state.popup.rows.len()));
                request_selected_preview(state);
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
                hide_popup(state);
                let _ = write_clipboard_formats(state.msg_hwnd, state.registered, &formats);
                if restore_foreground(target_hwnd) {
                    let _ = send_ctrl_v();
                }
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
            WorkerEvent::Status(msg) => {
                state.storage.status_message = Some(msg);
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
        add(MENU_OPEN, "Open Diptych (Ctrl+`)", MF_STRING);
        add(MENU_STORAGE, "Storage Manager...", MF_STRING);
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(
            MENU_PAUSE,
            "Pause Capture",
            MF_STRING | if state.paused { MF_CHECKED } else { MF_UNCHECKED },
        );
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
    invalidate(state.popup_hwnd);
    invalidate(state.storage_hwnd);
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
                if state.paused {
                    return;
                }
                if let Ok(Some((raw, privacy))) = read_clipboard_clip(
                    state.msg_hwnd,
                    state.registered,
                    now_unix_ms(),
                    &state.config.format_policy(),
                ) {
                    state.worker.send(WorkerJob::Capture { raw, privacy });
                }
            });
            0
        }
        WM_HOTKEY => {
            if wparam as i32 == HOTKEY_ID {
                with_app(|state| show_popup(state, state.config.placement.into()));
            }
            0
        }
        WM_APP_WORKER_DONE => {
            with_app(handle_worker_events);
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
            }
            0
        }
        WM_TRAY_CALLBACK => {
            let ev = (lparam as u32) & 0xffff;
            if ev == WM_RBUTTONUP {
                with_app(show_tray_menu);
            } else if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                with_app(|state| show_popup(state, PopupAnchorMode::Cursor));
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xffff;
            with_app(|state| match cmd {
                MENU_OPEN => show_popup(state, PopupAnchorMode::Cursor),
                MENU_STORAGE => show_storage(state),
                MENU_PAUSE => state.paused = !state.paused,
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
                MENU_QUIT => unsafe { PostQuitMessage(0) },
                _ => {}
            });
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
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
                    if !state.popup.always_on_top {
                        hide_popup(state);
                    }
                });
            }
            0
        }
        WM_KEYDOWN => {
            let vk = wparam as u16;
            let shift = unsafe { GetKeyState(i32::from(VK_SHIFT)) } < 0;
            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL)) } < 0;
            with_app(|state| match vk {
                VK_ESCAPE => hide_popup(state),
                VK_F3 => toggle_preview_pane(state),
                VK_UP => {
                    let (w, h) = client_size(state.popup_hwnd);
                    state.popup.move_selection(-1, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_DOWN => {
                    let (w, h) = client_size(state.popup_hwnd);
                    state.popup.move_selection(1, w, h);
                    request_selected_preview(state);
                    queue_visible_popup_thumbs(state);
                    invalidate(state.popup_hwnd);
                }
                VK_RETURN => {
                    if let Some(row) = state.popup.selected_row() {
                        state.worker.send(WorkerJob::PreparePaste {
                            id: row.id,
                            plain_text: shift,
                            target_hwnd: state.last_foreground,
                        });
                    }
                }
                key if ctrl
                    && state.popup.should_show_slots()
                    && quick_slot_index_for_vk(key).is_some() =>
                {
                    if let Some(slot_idx) = quick_slot_index_for_vk(key)
                        && let Some(row) = state.popup.rows.get(slot_idx)
                    {
                        state.worker.send(WorkerJob::PreparePaste {
                            id: row.id,
                            plain_text: shift,
                            target_hwnd: state.last_foreground,
                        });
                    }
                }
                VK_SPACE if ctrl => {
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
                VK_BACK => {
                    state.popup.query.pop();
                    state.popup.selected = 0;
                    refresh_popup_results(state);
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
                    state.popup.query.push(ch);
                    state.popup.selected = 0;
                    refresh_popup_results(state);
                });
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) as i16) / 120;
            with_app(|state| {
                let (w, h) = client_size(state.popup_hwnd);
                state.popup.move_selection(-isize::from(delta), w, h);
                request_selected_preview(state);
                queue_visible_popup_thumbs(state);
                invalidate(state.popup_hwnd);
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.popup_hwnd);
                if let Some(hit) = state.popup.hit_test(w, h, x, y) {
                    match hit {
                        PopupHit::FilterChip(chip) => {
                            state.popup.chip = if state.popup.chip == chip {
                                FilterChip::All
                            } else {
                                chip
                            };
                            state.popup.selected = 0;
                            refresh_popup_results(state);
                        }
                        PopupHit::Row(idx) => {
                            state.popup.selected = idx;
                            request_selected_preview(state);
                            invalidate(state.popup_hwnd);
                        }
                        PopupHit::PasteButton => {
                            if let Some(row) = state.popup.selected_row() {
                                state.worker.send(WorkerJob::PreparePaste {
                                    id: row.id,
                                    plain_text: false,
                                    target_hwnd: state.last_foreground,
                                });
                            }
                        }
                        PopupHit::PreviewToggle => toggle_preview_pane(state),
                        PopupHit::StorageLink => show_storage(state),
                    }
                }
            });
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.popup_hwnd);
                if let Some(PopupHit::Row(idx)) = state.popup.hit_test(w, h, x, y)
                    && let Some(row) = state.popup.rows.get(idx)
                {
                    state.worker.send(WorkerJob::PreparePaste {
                        id: row.id,
                        plain_text: false,
                        target_hwnd: state.last_foreground,
                    });
                }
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
                state.storage.scroll_px = (state.storage.scroll_px - delta * 58.0).max(0.0);
                queue_visible_storage_thumbs(state);
                invalidate(state.storage_hwnd);
            });
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_point(lparam);
            with_app(|state| {
                let (w, h) = client_size(state.storage_hwnd);
                if let Some(hit) = state.storage.hit_test(w, h, x, y) {
                    match hit {
                        StorageHit::FilterChip(chip) => {
                            state.storage.chip = chip;
                            state.storage.scroll_px = 0.0;
                            state.storage.selected.clear();
                            request_storage_refresh(state);
                        }
                        StorageHit::Checkbox(id) => {
                            state.storage.toggle_select(id);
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
                        StorageHit::Undo => {
                            if let Some(batch) = state.undo.pop_undo(now_unix_ms()) {
                                state.storage.undo_count =
                                    state.storage.undo_count.saturating_sub(batch.clip_ids.len());
                                state.storage.undo_bytes =
                                    state.storage.undo_bytes.saturating_sub(batch.reclaimed_bytes);
                                state.worker.send(WorkerJob::LoadInitialSummaries);
                                request_storage_refresh(state);
                                if state.undo.pending_count() == 0 {
                                    unsafe {
                                        KillTimer(state.msg_hwnd.as_raw(), TIMER_UNDO_FLUSH);
                                    }
                                }
                            }
                        }
                    }
                    invalidate(state.storage_hwnd);
                }
            });
            0
        }
        WM_CLOSE => {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
