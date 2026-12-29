//! Lossless capture and format-deduplication policy.
//!
//! No lossy transcoding is ever performed here: formats are either preserved verbatim,
//! compressed losslessly with `zstd` (text/HTML/RTF), encoded losslessly to PNG (DIB-only),
//! or dropped strictly when another retained format can synthesize them identically.

use crate::model::{ClipKind, FormatId};

/// Default threshold above which external content-addressed files are preferred over SQLite blobs.
pub const DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES: u64 = 256 * 1024;

/// Default threshold above which compressible non-media formats use lossless `zstd`.
pub const DEFAULT_ZSTD_THRESHOLD_BYTES: u64 = 4 * 1024;

/// Configurable capture policy governing privacy, caps, and lossless deduplication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatPolicy {
    pub max_format_bytes: u64,
    pub max_clip_bytes: u64,
    pub keep_rtf_when_html_present: bool,
    pub zstd_threshold_bytes: u64,
    pub external_blob_threshold_bytes: u64,
    pub custom_format_allowlist: Vec<String>,
    pub included_apps: Vec<String>,
    pub excluded_apps: Vec<String>,
}

impl Default for FormatPolicy {
    fn default() -> Self {
        Self {
            max_format_bytes: 256 * 1024 * 1024,
            max_clip_bytes: 512 * 1024 * 1024,
            keep_rtf_when_html_present: true,
            zstd_threshold_bytes: DEFAULT_ZSTD_THRESHOLD_BYTES,
            external_blob_threshold_bytes: DEFAULT_EXTERNAL_BLOB_THRESHOLD_BYTES,
            custom_format_allowlist: Vec::new(),
            included_apps: Vec::new(),
            excluded_apps: Vec::new(),
        }
    }
}

/// Lightweight format advertisement checked *before* materializing large clipboard buffers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatOffer {
    pub format: FormatId,
    /// Reported byte size when known before reading (`None` if source doesn't advertise it).
    pub size_bytes: Option<u64>,
}

/// Privacy signals extracted from clipboard metadata prior to storing anything.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrivacyFlags {
    /// True if `DiptychIgnore` is present (self-capture suppression).
    pub self_generated: bool,
    /// True if `ExcludeClipboardContentFromMonitorProcessing` is present.
    pub exclude_from_monitor: bool,
    /// True if `CanIncludeInClipboardHistory` is explicitly set to `0`.
    pub history_disallowed: bool,
}

/// Reason a clip capture was refused before persistence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureSkipReason {
    SelfGenerated,
    PrivacyMarker,
    ExcludedApp(String),
    NotIncludedApp(String),
    NoRetainedFormats,
    ClipBudgetExceeded { total_bytes: u64, limit_bytes: u64 },
}

/// Action assigned to a single offered clipboard format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatDisposition {
    /// Retain raw bytes as-is (never lossily re-encoded).
    KeepRaw,
    /// Retain losslessly compressed with `zstd` when compression actually shrinks it.
    KeepZstdEligible,
    /// DIB-only capture: encode losslessly to canonical PNG on the async capture worker.
    ConvertDibToPngLossless,
    /// Skip because another retained format reproduces this losslessly on paste.
    DropRedundant { replaced_by: &'static str },
    /// Skip because the format is not on the opt-in custom allowlist.
    DropUnlistedCustom,
    /// Skip because the reported size exceeds `max_format_bytes` (never truncate).
    SkipOversized { size_bytes: u64, limit_bytes: u64 },
}

/// Decision for a single format entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatDecision {
    pub format: FormatId,
    pub disposition: FormatDisposition,
}

/// Full capture decision returned by [`plan_capture_formats`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturePlan {
    pub decisions: Vec<FormatDecision>,
    pub retained_count: usize,
}

/// Evaluates whether a clip should be skipped for privacy or app-exclusion rules.
pub fn check_capture_allowed(
    privacy: PrivacyFlags,
    source_app: Option<&str>,
    policy: &FormatPolicy,
) -> Result<(), CaptureSkipReason> {
    if privacy.self_generated {
        return Err(CaptureSkipReason::SelfGenerated);
    }
    if privacy.exclude_from_monitor || privacy.history_disallowed {
        return Err(CaptureSkipReason::PrivacyMarker);
    }
    if let Some(app) = source_app {
        let lower = app.to_ascii_lowercase();
        if policy
            .excluded_apps
            .iter()
            .any(|rule| !rule.is_empty() && lower.contains(&rule.to_ascii_lowercase()))
        {
            return Err(CaptureSkipReason::ExcludedApp(app.to_string()));
        }
        let has_specific_include = policy
            .included_apps
            .iter()
            .any(|r| !r.is_empty() && r.trim() != "*");
        if has_specific_include
            && !policy.included_apps.iter().any(|rule| {
                let t = rule.trim();
                !t.is_empty() && (t == "*" || lower.contains(&t.to_ascii_lowercase()))
            })
        {
            return Err(CaptureSkipReason::NotIncludedApp(app.to_string()));
        }
    }
    Ok(())
}

/// Plans lossless format retention without reading huge payloads when sizes are known upfront.
///
/// `dib_equivalent_to_png` must only be `true` when the caller has verified that alpha mode,
/// color profile, and DPI/header semantics match the accompanying `PNG`.
pub fn plan_capture_formats(
    offers: &[FormatOffer],
    dib_equivalent_to_png: bool,
    policy: &FormatPolicy,
) -> Result<CapturePlan, CaptureSkipReason> {
    let has_unicode = offers
        .iter()
        .any(|o| o.format.as_str() == FormatId::UNICODE_TEXT);
    let has_png = offers.iter().any(|o| o.format.as_str() == FormatId::PNG);
    let has_html = offers.iter().any(|o| o.format.as_str() == FormatId::HTML);

    let mut decisions = Vec::with_capacity(offers.len());
    let mut retained_count = 0usize;
    let mut known_total = 0u64;

    for offer in offers {
        let name = offer.format.as_str();

        // Privacy / internal markers are never persisted as clip payloads.
        if matches!(
            name,
            FormatId::EXCLUDE_MONITOR | FormatId::CAN_INCLUDE_HISTORY | FormatId::DIPTYCH_IGNORE
        ) {
            continue;
        }

        if let Some(size_bytes) = offer.size_bytes
            && size_bytes > policy.max_format_bytes
        {
            decisions.push(FormatDecision {
                format: offer.format.clone(),
                disposition: FormatDisposition::SkipOversized {
                    size_bytes,
                    limit_bytes: policy.max_format_bytes,
                },
            });
            continue;
        }

        let disposition = match name {
            FormatId::ANSI_TEXT | FormatId::OEM_TEXT if has_unicode => {
                FormatDisposition::DropRedundant {
                    replaced_by: FormatId::UNICODE_TEXT,
                }
            }
            FormatId::UNICODE_TEXT | FormatId::ANSI_TEXT | FormatId::OEM_TEXT | FormatId::HTML => {
                eligible_zstd_or_raw(offer.size_bytes, policy.zstd_threshold_bytes)
            }
            FormatId::RTF => {
                if !policy.keep_rtf_when_html_present && has_html && has_unicode {
                    FormatDisposition::DropRedundant {
                        replaced_by: FormatId::HTML,
                    }
                } else {
                    eligible_zstd_or_raw(offer.size_bytes, policy.zstd_threshold_bytes)
                }
            }
            FormatId::PNG | FormatId::HDROP => FormatDisposition::KeepRaw,
            FormatId::DIB | FormatId::DIB_V5 => {
                if has_png && dib_equivalent_to_png {
                    FormatDisposition::DropRedundant {
                        replaced_by: FormatId::PNG,
                    }
                } else if !has_png {
                    FormatDisposition::ConvertDibToPngLossless
                } else {
                    FormatDisposition::KeepRaw
                }
            }
            other => {
                if policy
                    .custom_format_allowlist
                    .iter()
                    .any(|allowed| allowed.eq_ignore_ascii_case(other))
                {
                    FormatDisposition::KeepRaw
                } else {
                    FormatDisposition::DropUnlistedCustom
                }
            }
        };

        let retained = matches!(
            disposition,
            FormatDisposition::KeepRaw
                | FormatDisposition::KeepZstdEligible
                | FormatDisposition::ConvertDibToPngLossless
        );
        if retained {
            retained_count += 1;
            if let Some(size) = offer.size_bytes {
                known_total = known_total.saturating_add(size);
            }
        }

        decisions.push(FormatDecision {
            format: offer.format.clone(),
            disposition,
        });
    }

    if retained_count == 0 {
        return Err(CaptureSkipReason::NoRetainedFormats);
    }
    if known_total > policy.max_clip_bytes {
        return Err(CaptureSkipReason::ClipBudgetExceeded {
            total_bytes: known_total,
            limit_bytes: policy.max_clip_bytes,
        });
    }

    Ok(CapturePlan {
        decisions,
        retained_count,
    })
}

fn eligible_zstd_or_raw(size_bytes: Option<u64>, threshold: u64) -> FormatDisposition {
    match size_bytes {
        Some(size) if size >= threshold => FormatDisposition::KeepZstdEligible,
        None => FormatDisposition::KeepZstdEligible,
        _ => FormatDisposition::KeepRaw,
    }
}

/// Classifies a retained clip into its primary [`ClipKind`] for filtering and badges.
#[must_use]
pub fn classify_clip(formats: &[FormatId], file_paths: &[&str]) -> ClipKind {
    let has_text = formats.iter().any(|f| {
        matches!(
            f.as_str(),
            FormatId::UNICODE_TEXT
                | FormatId::ANSI_TEXT
                | FormatId::OEM_TEXT
                | FormatId::HTML
                | FormatId::RTF
        )
    });
    let has_image = formats.iter().any(|f| {
        matches!(
            f.as_str(),
            FormatId::PNG | FormatId::DIB | FormatId::DIB_V5
        )
    });
    let has_files = formats.iter().any(|f| f.as_str() == FormatId::HDROP) || !file_paths.is_empty();

    if has_files && !has_text && !has_image {
        if !file_paths.is_empty() && file_paths.iter().all(|p| is_video_path(p)) {
            return ClipKind::Video;
        }
        return ClipKind::Files;
    }

    match (has_text, has_image, has_files) {
        (true, false, false) => ClipKind::Text,
        (false, true, false) => ClipKind::Image,
        (false, false, true) => ClipKind::Files,
        (false, false, false) => ClipKind::Mixed,
        _ => ClipKind::Mixed,
    }
}

/// Returns `true` for common container extensions used for screen recordings and videos.
#[must_use]
pub fn is_video_path(path: &str) -> bool {
    let ext = path
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mp4" | "mkv" | "mov" | "webm" | "avi" | "wmv" | "m4v"
    )
}

/// Detects Windows temp or ephemeral Snipping Tool paths where path-only clips may break later.
#[must_use]
pub fn is_ephemeral_temp_path(path: &str) -> bool {
    let normalized = path.replace('/', "\\").to_ascii_lowercase();
    normalized.contains("\\appdata\\local\\temp\\")
        || normalized.contains("\\windows\\temp\\")
        || normalized.contains("\\tempstate\\")
        || normalized.contains("microsoft.screensketch_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(name: &str, size: Option<u64>) -> FormatOffer {
        FormatOffer {
            format: FormatId::new(name),
            size_bytes: size,
        }
    }

    #[test]
    fn privacy_and_app_exclusion_block_capture() {
        let policy = FormatPolicy {
            excluded_apps: vec!["KeePassXC".to_string()],
            ..FormatPolicy::default()
        };
        assert_eq!(
            check_capture_allowed(
                PrivacyFlags {
                    self_generated: true,
                    ..PrivacyFlags::default()
                },
                None,
                &policy
            ),
            Err(CaptureSkipReason::SelfGenerated)
        );
        assert_eq!(
            check_capture_allowed(
                PrivacyFlags {
                    history_disallowed: true,
                    ..PrivacyFlags::default()
                },
                None,
                &policy
            ),
            Err(CaptureSkipReason::PrivacyMarker)
        );
        assert_eq!(
            check_capture_allowed(PrivacyFlags::default(), Some("keepassxc.exe"), &policy),
            Err(CaptureSkipReason::ExcludedApp("keepassxc.exe".to_string()))
        );
        assert_eq!(
            check_capture_allowed(PrivacyFlags::default(), Some("Code.exe"), &policy),
            Ok(())
        );

        let include_only = FormatPolicy {
            included_apps: vec!["Code.exe".to_string()],
            excluded_apps: vec!["KeePassXC".to_string()],
            ..FormatPolicy::default()
        };
        assert_eq!(
            check_capture_allowed(PrivacyFlags::default(), Some("Code.exe"), &include_only),
            Ok(())
        );
        assert_eq!(
            check_capture_allowed(PrivacyFlags::default(), Some("Notepad.exe"), &include_only),
            Err(CaptureSkipReason::NotIncludedApp("Notepad.exe".to_string()))
        );
        let wildcard_include = FormatPolicy {
            included_apps: vec!["*".to_string()],
            ..FormatPolicy::default()
        };
        assert_eq!(
            check_capture_allowed(PrivacyFlags::default(), Some("Notepad.exe"), &wildcard_include),
            Ok(())
        );
    }

    #[test]
    fn drops_dib_only_when_png_equivalence_is_verified() {
        let policy = FormatPolicy::default();
        let offers = vec![
            offer(FormatId::PNG, Some(400_000)),
            offer(FormatId::DIB, Some(8_000_000)),
        ];

        let verified = plan_capture_formats(&offers, true, &policy).unwrap();
        assert_eq!(verified.retained_count, 1);
        assert_eq!(
            verified.decisions[1].disposition,
            FormatDisposition::DropRedundant {
                replaced_by: FormatId::PNG
            }
        );

        let unverified = plan_capture_formats(&offers, false, &policy).unwrap();
        assert_eq!(unverified.retained_count, 2);
        assert_eq!(unverified.decisions[1].disposition, FormatDisposition::KeepRaw);
    }

    #[test]
    fn dib_only_is_marked_for_lossless_png_conversion() {
        let policy = FormatPolicy::default();
        let offers = vec![offer(FormatId::DIB, Some(10_000_000))];
        let plan = plan_capture_formats(&offers, false, &policy).unwrap();
        assert_eq!(
            plan.decisions[0].disposition,
            FormatDisposition::ConvertDibToPngLossless
        );
    }

    #[test]
    fn drops_ansi_when_unicode_present_and_compresses_large_text() {
        let policy = FormatPolicy::default();
        let offers = vec![
            offer(FormatId::UNICODE_TEXT, Some(16_384)),
            offer(FormatId::ANSI_TEXT, Some(8_192)),
            offer(FormatId::HTML, Some(512)),
        ];
        let plan = plan_capture_formats(&offers, true, &policy).unwrap();
        assert_eq!(
            plan.decisions[0].disposition,
            FormatDisposition::KeepZstdEligible
        );
        assert_eq!(
            plan.decisions[1].disposition,
            FormatDisposition::DropRedundant {
                replaced_by: FormatId::UNICODE_TEXT
            }
        );
        assert_eq!(plan.decisions[2].disposition, FormatDisposition::KeepRaw);
    }

    #[test]
    fn skips_oversized_formats_and_unlisted_custom_formats() {
        let policy = FormatPolicy {
            max_format_bytes: 1_000,
            custom_format_allowlist: vec!["application/x-my-app".to_string()],
            ..FormatPolicy::default()
        };
        let offers = vec![
            offer(FormatId::UNICODE_TEXT, Some(100)),
            offer(FormatId::DIB, Some(5_000)),
            offer("RandomPrivateFormat", Some(50)),
            offer("Application/X-My-App", Some(50)),
        ];
        let plan = plan_capture_formats(&offers, false, &policy).unwrap();
        assert_eq!(plan.retained_count, 2);
        assert_eq!(
            plan.decisions[1].disposition,
            FormatDisposition::SkipOversized {
                size_bytes: 5_000,
                limit_bytes: 1_000
            }
        );
        assert_eq!(
            plan.decisions[2].disposition,
            FormatDisposition::DropUnlistedCustom
        );
        assert_eq!(plan.decisions[3].disposition, FormatDisposition::KeepRaw);
    }

    #[test]
    fn detects_video_clips_and_ephemeral_temp_paths() {
        assert_eq!(
            classify_clip(
                &[FormatId::new(FormatId::HDROP)],
                &[r"C:\Users\dean\Videos\bug.mp4"]
            ),
            ClipKind::Video
        );
        assert_eq!(
            classify_clip(
                &[FormatId::new(FormatId::HDROP)],
                &[r"C:\Users\dean\Docs\notes.md"]
            ),
            ClipKind::Files
        );
        assert!(is_ephemeral_temp_path(
            r"C:\Users\dean\AppData\Local\Temp\recording.mp4"
        ));
        assert!(is_ephemeral_temp_path(
            r"C:\Users\dean\AppData\Local\Packages\Microsoft.ScreenSketch_8wekyb3d8bbwe\TempState\Recordings\a.mp4"
        ));
        assert!(!is_ephemeral_temp_path(
            r"E:\Documents\Personal Programs\clipboard\README.md"
        ));
    }
}
