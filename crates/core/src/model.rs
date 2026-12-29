//! Core domain types shared across Diptych crates.

use std::fmt;

/// Unique clip identifier matching SQLite `clips.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClipId(pub i64);

/// Unique content-addressed blob identifier matching SQLite `blobs.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobId(pub i64);

/// Unique group identifier matching SQLite `groups.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(pub i64);

/// High-level clip category used for filtering, icons, and storage summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i64)]
pub enum ClipKind {
    Text = 0,
    Image = 1,
    Video = 2,
    Files = 3,
    Mixed = 4,
}

impl ClipKind {
    /// Parses a stored integer discriminant back into `ClipKind`.
    #[must_use]
    pub fn from_i64(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Text),
            1 => Some(Self::Image),
            2 => Some(Self::Video),
            3 => Some(Self::Files),
            4 => Some(Self::Mixed),
            _ => None,
        }
    }

    /// Short uppercase label for compact UI badges.
    #[must_use]
    pub fn badge(self) -> &'static str {
        match self {
            Self::Text => "TXT",
            Self::Image => "PNG",
            Self::Video => "VID",
            Self::Files => "FILE",
            Self::Mixed => "MIX",
        }
    }
}

/// Lossless storage encoding recorded on `blobs.codec`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(i64)]
pub enum StoredCodec {
    #[default]
    Raw = 0,
    Zstd = 1,
}

impl StoredCodec {
    #[must_use]
    pub fn from_i64(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::Raw),
            1 => Some(Self::Zstd),
            _ => None,
        }
    }
}

/// Canonical clipboard format identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FormatId(String);

impl FormatId {
    pub const UNICODE_TEXT: &str = "CF_UNICODETEXT";
    pub const ANSI_TEXT: &str = "CF_TEXT";
    pub const OEM_TEXT: &str = "CF_OEMTEXT";
    pub const PNG: &str = "PNG";
    pub const DIB: &str = "CF_DIB";
    pub const DIB_V5: &str = "CF_DIBV5";
    pub const HTML: &str = "HTML Format";
    pub const RTF: &str = "Rich Text Format";
    pub const HDROP: &str = "CF_HDROP";
    pub const EXCLUDE_MONITOR: &str = "ExcludeClipboardContentFromMonitorProcessing";
    pub const CAN_INCLUDE_HISTORY: &str = "CanIncludeInClipboardHistory";
    pub const DIPTYCH_IGNORE: &str = "DiptychIgnore";

    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// 256-bit BLAKE3 digest used for deduplication and content-addressed blobs.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash(pub [u8; 32]);

impl ContentHash {
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lowercase 64-character hexadecimal string.
    #[must_use]
    pub fn to_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
        out
    }

    /// Relative two-level sharded path (`blobs/ab/cd/<blake3-hex>`) for external blobs.
    #[must_use]
    pub fn shard_relative_path(self) -> String {
        let hex = self.to_hex();
        format!("blobs/{}/{}/{}", &hex[0..2], &hex[2..4], hex)
    }
}

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({})", &self.to_hex()[..12])
    }
}

/// Lightweight clip metadata stored in SQLite `clips` and loaded without touching blobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipSummary {
    pub id: ClipId,
    pub created_at_ms: i64,
    pub last_used_at_ms: i64,
    pub preview: String,
    pub source_app: Option<String>,
    pub kind: ClipKind,
    pub total_size_bytes: u64,
    pub raw_size_bytes: u64,
    pub pinned: bool,
    pub group_id: Option<GroupId>,
    pub thumb_id: Option<BlobId>,
}

/// One captured clipboard format payload handed across the platform boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFormat {
    pub format: FormatId,
    pub data: Vec<u8>,
}

/// Platform-agnostic clipboard snapshot produced by `platform-win32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawClip {
    pub formats: Vec<RawFormat>,
    pub source_app: Option<String>,
    pub captured_at_ms: i64,
}

/// Collapses runs of whitespace and caps preview text on a clean UTF-8 character boundary.
#[must_use]
pub fn make_preview(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }

    let mut out = String::new();
    let mut chars_written = 0usize;
    let mut pending_space = false;

    for ch in text.chars() {
        if ch.is_whitespace() || ch.is_control() {
            if chars_written > 0 {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if chars_written + 1 >= max_chars {
                out.push('…');
                return out;
            }
            out.push(' ');
            chars_written += 1;
            pending_space = false;
        }
        if chars_written >= max_chars {
            out.pop();
            out.push('…');
            return out;
        }
        out.push(ch);
        chars_written += 1;
    }

    out
}

/// Formats a byte count using compact binary units matching Windows Explorer-style readability.
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MIB {
        format!("{:.1} KB", b / KIB)
    } else if b < GIB {
        format!("{:.1} MB", b / MIB)
    } else {
        format!("{:.2} GB", b / GIB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_hash_hex_and_shard_path_are_well_formed() {
        let mut bytes = [0u8; 32];
        bytes[0] = 0xab;
        bytes[1] = 0xcd;
        bytes[31] = 0xef;
        let hash = ContentHash(bytes);
        let hex = hash.to_hex();
        assert_eq!(hex.len(), 64);
        assert!(hex.starts_with("abcd"));
        assert!(hex.ends_with("ef"));
        assert_eq!(hash.shard_relative_path(), format!("blobs/ab/cd/{hex}"));
    }

    #[test]
    fn clip_kind_round_trips() {
        for kind in [
            ClipKind::Text,
            ClipKind::Image,
            ClipKind::Video,
            ClipKind::Files,
            ClipKind::Mixed,
        ] {
            assert_eq!(ClipKind::from_i64(kind as i64), Some(kind));
        }
        assert_eq!(ClipKind::from_i64(99), None);
    }

    #[test]
    fn make_preview_normalizes_whitespace_and_truncates_utf8() {
        assert_eq!(make_preview("  hello\r\n\tworld  ", 20), "hello world");
        let long = "🦀 rust\nclipboard\tmanager";
        let truncated = make_preview(long, 8);
        assert_eq!(truncated.chars().count(), 8);
        assert!(truncated.ends_with('…'));
    }

    #[test]
    fn format_bytes_scales_cleanly() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.0 MB");
        assert_eq!(format_bytes(1_975_684_956), "1.84 GB");
    }
}
