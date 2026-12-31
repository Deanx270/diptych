use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use diptych_core::format_policy::{
    DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES, DEFAULT_ZSTD_THRESHOLD_BYTES,
};
use diptych_core::{FormatPolicy, RetentionPolicy};
use diptych_platform_win32::PopupAnchorMode;
use diptych_ui::{DEFAULT_POPUP_KEYS, POPUP_KEY_COUNT, PlacementChoice, ThemeMode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigPlacement {
    #[default]
    Caret,
    Cursor,
    Center,
    Previous,
}

impl From<ConfigPlacement> for PopupAnchorMode {
    fn from(value: ConfigPlacement) -> Self {
        match value {
            ConfigPlacement::Caret => Self::Caret,
            ConfigPlacement::Cursor => Self::Cursor,
            ConfigPlacement::Center => Self::Center,
            ConfigPlacement::Previous => Self::Previous,
        }
    }
}

impl From<ConfigPlacement> for PlacementChoice {
    fn from(value: ConfigPlacement) -> Self {
        match value {
            ConfigPlacement::Caret => Self::Caret,
            ConfigPlacement::Cursor => Self::Cursor,
            ConfigPlacement::Center => Self::Center,
            ConfigPlacement::Previous => Self::Previous,
        }
    }
}

impl From<PlacementChoice> for ConfigPlacement {
    fn from(value: PlacementChoice) -> Self {
        match value {
            PlacementChoice::Caret => Self::Caret,
            PlacementChoice::Cursor => Self::Cursor,
            PlacementChoice::Center => Self::Center,
            PlacementChoice::Previous => Self::Previous,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigTheme {
    #[default]
    System,
    Dark,
    Light,
}

impl From<ConfigTheme> for ThemeMode {
    fn from(value: ConfigTheme) -> Self {
        match value {
            ConfigTheme::System => Self::System,
            ConfigTheme::Dark => Self::Dark,
            ConfigTheme::Light => Self::Light,
        }
    }
}

impl From<ThemeMode> for ConfigTheme {
    fn from(value: ThemeMode) -> Self {
        match value {
            ThemeMode::System => Self::System,
            ThemeMode::Dark => Self::Dark,
            ThemeMode::Light => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CopyBufferConfig {
    pub copy_hotkey: Option<String>,
    pub paste_hotkey: Option<String>,
    pub cut_hotkey: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickPasteKeys {
    pub toggle_preview: String,
    pub paste_plain: String,
    pub special_paste: String,
    pub paste_format: String,
    pub compare: String,
    pub properties: String,
    pub toggle_groups: String,
    pub move_to_group: String,
    pub new_group_sel: String,
    pub new_group_empty: String,
    pub toggle_pin: String,
    pub export_clip: String,
    pub copy_only: String,
    pub select_all: String,
    pub undo_delete: String,
    pub delete_clip: String,
    pub keep_on_top: String,
    pub open_storage: String,
}

impl Default for QuickPasteKeys {
    fn default() -> Self {
        Self::from_array(&std::array::from_fn(|i| DEFAULT_POPUP_KEYS[i].to_string()))
    }
}

impl QuickPasteKeys {
    #[must_use]
    pub fn to_array(&self) -> [String; POPUP_KEY_COUNT] {
        [
            self.toggle_preview.clone(),
            self.paste_plain.clone(),
            self.special_paste.clone(),
            self.paste_format.clone(),
            self.compare.clone(),
            self.properties.clone(),
            self.toggle_groups.clone(),
            self.move_to_group.clone(),
            self.new_group_sel.clone(),
            self.new_group_empty.clone(),
            self.toggle_pin.clone(),
            self.export_clip.clone(),
            self.copy_only.clone(),
            self.select_all.clone(),
            self.undo_delete.clone(),
            self.delete_clip.clone(),
            self.keep_on_top.clone(),
            self.open_storage.clone(),
        ]
    }

    #[must_use]
    pub fn from_array(a: &[String; POPUP_KEY_COUNT]) -> Self {
        let g = |i: usize| a[i].trim().to_string();
        Self {
            toggle_preview: g(0),
            paste_plain: g(1),
            special_paste: g(2),
            paste_format: g(3),
            compare: g(4),
            properties: g(5),
            toggle_groups: g(6),
            move_to_group: g(7),
            new_group_sel: g(8),
            new_group_empty: g(9),
            toggle_pin: g(10),
            export_clip: g(11),
            copy_only: g(12),
            select_all: g(13),
            undo_delete: g(14),
            delete_clip: g(15),
            keep_on_top: g(16),
            open_storage: g(17),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub theme: ConfigTheme,
    pub placement: ConfigPlacement,
    pub popup_x: Option<i32>,
    pub popup_y: Option<i32>,
    pub popup_width: Option<i32>,
    pub popup_height: Option<i32>,
    pub confirm_delete: bool,
    pub hide_on_hotkey_if_visible: bool,
    pub paste_after_select: bool,
    pub update_order_on_paste: bool,
    pub multi_paste_separator: String,
    pub data_dir: Option<PathBuf>,
    pub max_total_bytes: Option<u64>,
    pub max_clips: Option<usize>,
    pub max_age_days: Option<u64>,
    pub autostart: bool,
    pub keep_rtf_when_html_present: bool,
    pub external_blob_threshold_bytes: u64,
    pub zstd_threshold_bytes: u64,
    pub included_apps: Vec<String>,
    pub excluded_apps: Vec<String>,
    pub custom_format_allowlist: Vec<String>,
    pub per_app_paste: HashMap<String, String>,
    pub quick_paste_keys: QuickPasteKeys,
    pub show_slot_numbers: bool,
    pub enable_ctrl_num_paste: bool,
    pub activate_hotkeys_extra: Vec<String>,
    pub text_only_paste_hotkey: Option<String>,
    pub save_clipboard_hotkey: Option<String>,
    pub copy_and_save_hotkey: Option<String>,
    pub last_ten_hotkeys: Vec<String>,
    pub last_ten_send_paste: bool,
    pub last_ten_update_order: bool,
    pub last_ten_use_active_group: bool,
    pub copy_buffers: [CopyBufferConfig; 3],
    pub groups_bar_open: Option<bool>,
    pub ignore_debounce_ms: u64,
    pub popup_opacity_pct: u8,
    pub lines_per_clip: u8,
    pub sort_ascending: bool,
    pub show_pasted_indicator: bool,
    pub show_hover_tooltip: bool,
    pub show_startup_notification: bool,
    pub popup_font_family: Option<String>,
    pub popup_font_size: Option<f32>,
    pub stats_copies: u64,
    pub stats_pastes: u64,
    pub stats_trip_copies: u64,
    pub stats_trip_pastes: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+`".to_string(),
            theme: ConfigTheme::System,
            placement: ConfigPlacement::Caret,
            popup_x: None,
            popup_y: None,
            popup_width: None,
            popup_height: None,
            confirm_delete: false,
            hide_on_hotkey_if_visible: true,
            paste_after_select: true,
            update_order_on_paste: true,
            multi_paste_separator: "[LF]".to_string(),
            data_dir: None,
            max_total_bytes: Some(1024 * 1024 * 1024),
            max_clips: Some(25_000),
            max_age_days: None,
            autostart: false,
            keep_rtf_when_html_present: true,
            external_blob_threshold_bytes: DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES,
            zstd_threshold_bytes: DEFAULT_ZSTD_THRESHOLD_BYTES,
            included_apps: Vec::new(),
            excluded_apps: Vec::new(),
            custom_format_allowlist: Vec::new(),
            per_app_paste: HashMap::new(),
            quick_paste_keys: QuickPasteKeys::default(),
            show_slot_numbers: true,
            enable_ctrl_num_paste: true,
            activate_hotkeys_extra: Vec::new(),
            text_only_paste_hotkey: None,
            save_clipboard_hotkey: None,
            copy_and_save_hotkey: None,
            last_ten_hotkeys: Vec::new(),
            last_ten_send_paste: true,
            last_ten_update_order: false,
            last_ten_use_active_group: false,
            copy_buffers: Default::default(),
            groups_bar_open: None,
            ignore_debounce_ms: 0,
            popup_opacity_pct: 100,
            lines_per_clip: 2,
            sort_ascending: false,
            show_pasted_indicator: false,
            show_hover_tooltip: true,
            show_startup_notification: true,
            popup_font_family: None,
            popup_font_size: None,
            stats_copies: 0,
            stats_pastes: 0,
            stats_trip_copies: 0,
            stats_trip_pastes: 0,
        }
    }
}

impl AppConfig {
    #[must_use]
    pub fn load() -> (Self, PathBuf) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        if let Some(dir) = exe_dir.as_deref() {
            let portable = dir.join("config.toml");
            if portable.exists() {
                let cfg = read_config(&portable);
                return (cfg, portable);
            }
        }
        let config_dir = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Diptych");
        let path = config_dir.join("config.toml");
        let cfg = if path.exists() {
            read_config(&path)
        } else {
            Self::default()
        };
        (cfg, path)
    }

    #[must_use]
    pub fn resolve_db_path(&self, config_path: &Path) -> PathBuf {
        if let Some(dir) = &self.data_dir {
            return dir.join("diptych.db");
        }
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let local_base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Diptych");
        resolve_db_path_inner(
            self.data_dir.as_deref(),
            config_path,
            exe_dir.as_deref(),
            &local_base,
        )
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)
    }

    #[must_use]
    pub fn resolved_multi_paste_separator(&self) -> String {
        self.multi_paste_separator
            .replace("[LF]", "\r\n")
            .replace("[TAB]", "\t")
    }

    #[must_use]
    pub fn popup_previous_pos(&self) -> Option<(i32, i32)> {
        self.popup_x.zip(self.popup_y)
    }

    #[must_use]
    pub fn format_policy(&self) -> FormatPolicy {
        FormatPolicy {
            keep_rtf_when_html_present: self.keep_rtf_when_html_present,
            external_blob_threshold_bytes: self.external_blob_threshold_bytes,
            zstd_threshold_bytes: self.zstd_threshold_bytes,
            included_apps: self.included_apps.clone(),
            excluded_apps: self.excluded_apps.clone(),
            custom_format_allowlist: self.custom_format_allowlist.clone(),
            ..FormatPolicy::default()
        }
    }

    #[must_use]
    pub fn last_ten_slot(&self, slot: usize) -> Option<&str> {
        self.last_ten_hotkeys
            .get(slot)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    #[must_use]
    pub fn extra_activate_slot(&self, slot: usize) -> Option<&str> {
        self.activate_hotkeys_extra
            .get(slot)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    #[must_use]
    pub fn retention_policy(&self) -> RetentionPolicy {
        RetentionPolicy {
            max_total_bytes: self.max_total_bytes,
            max_clips: self.max_clips,
            max_age_ms: self
                .max_age_days
                .map(|days| (days as i64).saturating_mul(86_400_000)),
            exempt_pinned: true,
            exempt_grouped: true,
        }
    }
}

pub fn parse_excluded_apps(raw: &str) -> Vec<String> {
    raw.split([';', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub fn format_excluded_apps(apps: &[String]) -> String {
    apps.join("; ")
}

fn resolve_db_path_inner(
    data_dir: Option<&Path>,
    config_path: &Path,
    exe_dir: Option<&Path>,
    local_base: &Path,
) -> PathBuf {
    if let Some(dir) = data_dir {
        return dir.join("diptych.db");
    }
    if let Some(parent) = config_path.parent()
        && let Some(exe) = exe_dir
        && parent == exe
        && config_path.exists()
    {
        return parent.join("data").join("diptych.db");
    }
    local_base.join("diptych.db")
}

fn read_config(path: &Path) -> AppConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roaming_config_keeps_local_appdata_db_path() {
        let local = Path::new(r"C:\Users\me\AppData\Local\Diptych");
        let exe_dir = Path::new(r"E:\Apps\Diptych");
        let roaming_cfg = Path::new(r"C:\Users\me\AppData\Roaming\Diptych\config.toml");
        assert_eq!(
            resolve_db_path_inner(None, roaming_cfg, Some(exe_dir), local),
            local.join("diptych.db")
        );
        let custom = Path::new(r"D:\Clips");
        assert_eq!(
            resolve_db_path_inner(Some(custom), roaming_cfg, Some(exe_dir), local),
            custom.join("diptych.db")
        );
    }

    #[test]
    fn legacy_toml_without_copy_buffers_defaults_cleanly() {
        let cfg: AppConfig = toml::from_str("hotkey = \"Ctrl+/\"\n").unwrap();
        assert_eq!(cfg.hotkey, "Ctrl+/");
        assert!(cfg.last_ten_send_paste);
        assert!(cfg.show_startup_notification);
        assert!(!cfg.last_ten_update_order);
        assert!(!cfg.last_ten_use_active_group);
        assert!(cfg.last_ten_slot(0).is_none());
        assert!(cfg.copy_buffers.iter().all(|b| b.copy_hotkey.is_none()
            && b.paste_hotkey.is_none()
            && b.cut_hotkey.is_none()));
    }

    #[test]
    fn last_ten_and_extra_hotkeys_round_trip_in_toml() {
        let cfg = AppConfig {
            last_ten_hotkeys: vec![
                "Ctrl+F1".to_string(),
                String::new(),
                "Ctrl+Win+F3".to_string(),
            ],
            activate_hotkeys_extra: vec!["Alt+\\".to_string(), String::new()],
            text_only_paste_hotkey: Some("Ctrl+Shift+V".to_string()),
            included_apps: vec!["*".to_string()],
            ..AppConfig::default()
        };
        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed.last_ten_slot(0), Some("Ctrl+F1"));
        assert_eq!(parsed.last_ten_slot(1), None);
        assert_eq!(parsed.last_ten_slot(2), Some("Ctrl+Win+F3"));
        assert_eq!(parsed.last_ten_slot(9), None);
        assert_eq!(parsed.extra_activate_slot(0), Some("Alt+\\"));
        assert_eq!(parsed.extra_activate_slot(1), None);
        assert_eq!(parsed.text_only_paste_hotkey.as_deref(), Some("Ctrl+Shift+V"));
    }

    #[test]
    fn quick_paste_keys_default_and_round_trip() {
        let legacy: AppConfig = toml::from_str("hotkey = \"Ctrl+`\"\n").unwrap();
        assert_eq!(legacy.quick_paste_keys, QuickPasteKeys::default());
        assert!(legacy.show_slot_numbers && legacy.enable_ctrl_num_paste);

        let mut cfg = AppConfig::default();
        cfg.quick_paste_keys.toggle_preview = "F4".to_string();
        cfg.quick_paste_keys.open_storage = "Ctrl+O".to_string();
        cfg.show_slot_numbers = false;
        cfg.enable_ctrl_num_paste = false;
        let toml_text = toml::to_string_pretty(&cfg).unwrap();
        let parsed: AppConfig = toml::from_str(&toml_text).unwrap();
        assert_eq!(parsed.quick_paste_keys.toggle_preview, "F4");
        assert_eq!(parsed.quick_paste_keys.open_storage, "Ctrl+O");
        assert!(!parsed.show_slot_numbers && !parsed.enable_ctrl_num_paste);
        let round = QuickPasteKeys::from_array(&parsed.quick_paste_keys.to_array());
        assert_eq!(round, parsed.quick_paste_keys);
    }
}
