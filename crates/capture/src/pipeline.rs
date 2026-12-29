use std::path::Path;

use diptych_core::{
    CaptureSkipReason, FormatDisposition, FormatId, FormatOffer, FormatPolicy, PrivacyFlags,
    RawClip, check_capture_allowed, classify_clip, is_ephemeral_temp_path, plan_capture_formats,
};
use diptych_store::{NewClip, NewFormat};

use crate::dib::{dib_equivalent_to_png, encode_dib_to_png, generate_png_thumbnail};

pub const THUMBNAIL_MAX_EDGE: u32 = 256;

#[derive(Debug)]
pub struct PreparedCapture {
    pub clip: NewClip,
    pub ephemeral_paths: Vec<String>,
    pub dropped_redundant_dib: bool,
    pub converted_dib_to_png: bool,
}

#[must_use]
pub fn decode_utf16_le_text(bytes: &[u8]) -> Option<String> {
    let mut units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
}

/// Parses a raw Win32 `DROPFILES` (`CF_HDROP`) buffer into file paths without unsafe casts.
#[must_use]
pub fn parse_hdrop_paths(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < 20 {
        return Vec::new();
    }
    let offset = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let wide = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) != 0;
    if offset >= bytes.len() {
        return Vec::new();
    }
    let tail = &bytes[offset..];
    let mut paths = Vec::new();

    if wide {
        let mut current = Vec::new();
        for pair in tail.as_chunks::<2>().0 {
            let unit = u16::from_le_bytes(*pair);
            if unit == 0 {
                if current.is_empty() {
                    break;
                }
                paths.push(String::from_utf16_lossy(&current));
                current.clear();
            } else {
                current.push(unit);
            }
        }
    } else {
        for chunk in tail.split(|&b| b == 0) {
            if chunk.is_empty() {
                break;
            }
            paths.push(String::from_utf8_lossy(chunk).into_owned());
        }
    }
    paths
}

pub fn prepare_clip(
    raw: RawClip,
    privacy: PrivacyFlags,
    policy: &FormatPolicy,
) -> Result<PreparedCapture, CaptureSkipReason> {
    check_capture_allowed(privacy, raw.source_app.as_deref(), policy)?;

    let retained_input: Vec<_> = raw
        .formats
        .into_iter()
        .filter(|f| {
            !matches!(
                f.format.as_str(),
                FormatId::EXCLUDE_MONITOR | FormatId::CAN_INCLUDE_HISTORY | FormatId::DIPTYCH_IGNORE
            )
        })
        .collect();

    let png_bytes = retained_input
        .iter()
        .find(|f| f.format.as_str() == FormatId::PNG)
        .map(|f| f.data.as_slice());

    let dib_equiv = match png_bytes {
        Some(png) => retained_input
            .iter()
            .filter(|f| matches!(f.format.as_str(), FormatId::DIB | FormatId::DIB_V5))
            .all(|f| dib_equivalent_to_png(&f.data, png)),
        None => false,
    };

    let offers: Vec<FormatOffer> = retained_input
        .iter()
        .map(|f| FormatOffer {
            format: f.format.clone(),
            size_bytes: Some(f.data.len() as u64),
        })
        .collect();
    let plan = plan_capture_formats(&offers, dib_equiv, policy)?;

    let mut new_formats = Vec::new();
    let mut format_ids = Vec::new();
    let mut full_text: Option<String> = None;
    let mut hdrop_paths = Vec::new();
    let mut dropped_redundant_dib = false;
    let mut converted_dib_to_png = false;
    let mut has_png_output = false;

    for (raw_fmt, decision) in retained_input.into_iter().zip(plan.decisions) {
        if raw_fmt.data.is_empty() {
            continue;
        }
        match decision.disposition {
            FormatDisposition::DropRedundant { replaced_by } => {
                if replaced_by == FormatId::PNG {
                    dropped_redundant_dib = true;
                }
            }
            FormatDisposition::DropUnlistedCustom | FormatDisposition::SkipOversized { .. } => {}
            FormatDisposition::KeepRaw | FormatDisposition::KeepZstdEligible => {
                let allow_zstd = matches!(decision.disposition, FormatDisposition::KeepZstdEligible);
                match raw_fmt.format.as_str() {
                    FormatId::UNICODE_TEXT if full_text.is_none() => {
                        full_text = decode_utf16_le_text(&raw_fmt.data);
                    }
                    FormatId::ANSI_TEXT | FormatId::OEM_TEXT if full_text.is_none() => {
                        let end = raw_fmt
                            .data
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(raw_fmt.data.len());
                        full_text = Some(String::from_utf8_lossy(&raw_fmt.data[..end]).into_owned());
                    }
                    FormatId::HDROP => {
                        hdrop_paths = parse_hdrop_paths(&raw_fmt.data);
                    }
                    FormatId::PNG => {
                        has_png_output = true;
                    }
                    _ => {}
                }
                format_ids.push(raw_fmt.format.clone());
                new_formats.push(NewFormat {
                    format: raw_fmt.format,
                    raw_bytes: raw_fmt.data,
                    allow_zstd,
                });
            }
            FormatDisposition::ConvertDibToPngLossless => {
                if !has_png_output && let Some(encoded_png) = encode_dib_to_png(&raw_fmt.data) {
                    let id = FormatId::new(FormatId::PNG);
                    format_ids.push(id.clone());
                    new_formats.push(NewFormat {
                        format: id,
                        raw_bytes: encoded_png,
                        allow_zstd: false,
                    });
                    has_png_output = true;
                    converted_dib_to_png = true;
                } else {
                    format_ids.push(raw_fmt.format.clone());
                    new_formats.push(NewFormat {
                        format: raw_fmt.format,
                        raw_bytes: raw_fmt.data,
                        allow_zstd: false,
                    });
                }
            }
        }
    }

    if new_formats.is_empty() {
        return Err(CaptureSkipReason::NoRetainedFormats);
    }

    let thumbnail_bytes = new_formats
        .iter()
        .find(|f| f.format.as_str() == FormatId::PNG)
        .and_then(|f| generate_png_thumbnail(&f.raw_bytes, THUMBNAIL_MAX_EDGE));

    let path_refs: Vec<&str> = hdrop_paths.iter().map(String::as_str).collect();
    let kind = classify_clip(&format_ids, &path_refs);
    let ephemeral_paths = hdrop_paths
        .iter()
        .filter(|p| is_ephemeral_temp_path(p))
        .cloned()
        .collect();

    let preview = if let Some(text) = full_text.as_deref().filter(|s| !s.trim().is_empty()) {
        text.to_string()
    } else if let Some(first) = hdrop_paths.first() {
        let name = Path::new(first)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(first);
        if hdrop_paths.len() > 1 {
            format!("{name} (+{} more)", hdrop_paths.len() - 1)
        } else {
            name.to_string()
        }
    } else {
        format_ids[0].as_str().to_string()
    };

    Ok(PreparedCapture {
        clip: NewClip {
            created_at_ms: raw.captured_at_ms,
            last_used_at_ms: raw.captured_at_ms,
            preview,
            full_text,
            source_app: raw.source_app,
            kind,
            pinned: false,
            group_id: None,
            formats: new_formats,
            thumbnail_bytes,
        },
        ephemeral_paths,
        dropped_redundant_dib,
        converted_dib_to_png,
    })
}

#[cfg(test)]
mod tests {
    use diptych_core::{ClipKind, RawFormat};

    use super::*;

    fn utf16_nul(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for unit in text.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn make_hdrop(paths: &[&str]) -> Vec<u8> {
        let mut out = vec![0u8; 20];
        out[0..4].copy_from_slice(&20u32.to_le_bytes());
        out[16..20].copy_from_slice(&1u32.to_le_bytes());
        for p in paths {
            out.extend_from_slice(&utf16_nul(p));
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn make_dib_1px(rgba: [u8; 4]) -> Vec<u8> {
        let mut dib = vec![0u8; 44];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[40] = rgba[2];
        dib[41] = rgba[1];
        dib[42] = rgba[0];
        dib[43] = rgba[3];
        dib
    }

    #[test]
    fn parses_wide_hdrop_and_flags_ephemeral_video() {
        let raw = RawClip {
            formats: vec![RawFormat {
                format: FormatId::new(FormatId::HDROP),
                data: make_hdrop(&[r"C:\Users\dean\AppData\Local\Temp\clip.mp4"]),
            }],
            source_app: Some("Explorer.exe".to_string()),
            captured_at_ms: 1000,
        };

        let prepared = prepare_clip(raw, PrivacyFlags::default(), &FormatPolicy::default()).unwrap();
        assert_eq!(prepared.clip.kind, ClipKind::Video);
        assert_eq!(prepared.clip.preview, "clip.mp4");
        assert_eq!(prepared.ephemeral_paths.len(), 1);
    }

    #[test]
    fn drops_verified_equivalent_dib_and_generates_thumbnail() {
        let dib = make_dib_1px([247, 76, 0, 255]);
        let png = encode_dib_to_png(&dib).unwrap();
        let raw = RawClip {
            formats: vec![
                RawFormat {
                    format: FormatId::new(FormatId::PNG),
                    data: png,
                },
                RawFormat {
                    format: FormatId::new(FormatId::DIB),
                    data: dib,
                },
            ],
            source_app: Some("SnippingTool.exe".to_string()),
            captured_at_ms: 2000,
        };

        let prepared = prepare_clip(raw, PrivacyFlags::default(), &FormatPolicy::default()).unwrap();
        assert!(prepared.dropped_redundant_dib);
        assert_eq!(prepared.clip.kind, ClipKind::Image);
        assert_eq!(prepared.clip.formats.len(), 1);
        assert_eq!(prepared.clip.formats[0].format.as_str(), FormatId::PNG);
        assert!(prepared.clip.thumbnail_bytes.is_some());
    }

    #[test]
    fn converts_dib_only_losslessly_and_drops_redundant_ansi() {
        let dib = make_dib_1px([10, 20, 30, 255]);
        let raw_img = RawClip {
            formats: vec![RawFormat {
                format: FormatId::new(FormatId::DIB),
                data: dib,
            }],
            source_app: None,
            captured_at_ms: 3000,
        };
        let img = prepare_clip(raw_img, PrivacyFlags::default(), &FormatPolicy::default()).unwrap();
        assert!(img.converted_dib_to_png);
        assert_eq!(img.clip.formats[0].format.as_str(), FormatId::PNG);

        let raw_txt = RawClip {
            formats: vec![
                RawFormat {
                    format: FormatId::new(FormatId::CAN_INCLUDE_HISTORY),
                    data: 1u32.to_le_bytes().to_vec(),
                },
                RawFormat {
                    format: FormatId::new(FormatId::UNICODE_TEXT),
                    data: utf16_nul("diptych"),
                },
                RawFormat {
                    format: FormatId::new(FormatId::ANSI_TEXT),
                    data: b"diptych\0".to_vec(),
                },
            ],
            source_app: Some("Code.exe".to_string()),
            captured_at_ms: 4000,
        };
        let txt = prepare_clip(raw_txt, PrivacyFlags::default(), &FormatPolicy::default()).unwrap();
        assert_eq!(txt.clip.formats.len(), 1);
        assert_eq!(txt.clip.preview, "diptych");
    }
}
