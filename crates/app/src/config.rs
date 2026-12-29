use std::fs;
use std::path::{Path, PathBuf};

use diptych_core::format_policy::{
    DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES, DEFAULT_ZSTD_THRESHOLD_BYTES,
};
use diptych_core::{FormatPolicy, RetentionPolicy};
use diptych_platform_win32::PopupAnchorMode;
use diptych_ui::ThemeMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConfigPlacement {
    #[default]
    Caret,
    Cursor,
    Center,
}

impl From<ConfigPlacement> for PopupAnchorMode {
    fn from(value: ConfigPlacement) -> Self {
        match value {
            ConfigPlacement::Caret => Self::Caret,
            ConfigPlacement::Cursor => Self::Cursor,
            ConfigPlacement::Center => Self::Center,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ConfigTheme,
    pub placement: ConfigPlacement,
    pub data_dir: Option<PathBuf>,
    pub max_total_bytes: Option<u64>,
    pub max_clips: Option<usize>,
    pub max_age_days: Option<u64>,
    pub autostart: bool,
    pub keep_rtf_when_html_present: bool,
    pub external_blob_threshold_bytes: u64,
    pub zstd_threshold_bytes: u64,
    pub excluded_apps: Vec<String>,
    pub custom_format_allowlist: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ConfigTheme::System,
            placement: ConfigPlacement::Caret,
            data_dir: None,
            max_total_bytes: Some(1024 * 1024 * 1024),
            max_clips: Some(25_000),
            max_age_days: None,
            autostart: false,
            keep_rtf_when_html_present: true,
            external_blob_threshold_bytes: DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES,
            zstd_threshold_bytes: DEFAULT_ZSTD_THRESHOLD_BYTES,
            excluded_apps: Vec::new(),
            custom_format_allowlist: Vec::new(),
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
        if let Some(parent) = config_path.parent()
            && config_path.exists()
        {
            return parent.join("data").join("diptych.db");
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Diptych");
        base.join("diptych.db")
    }

    #[must_use]
    pub fn format_policy(&self) -> FormatPolicy {
        FormatPolicy {
            keep_rtf_when_html_present: self.keep_rtf_when_html_present,
            external_blob_threshold_bytes: self.external_blob_threshold_bytes,
            zstd_threshold_bytes: self.zstd_threshold_bytes,
            excluded_apps: self.excluded_apps.clone(),
            custom_format_allowlist: self.custom_format_allowlist.clone(),
            ..FormatPolicy::default()
        }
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

fn read_config(path: &Path) -> AppConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| toml::from_str(&raw).ok())
        .unwrap_or_default()
}
