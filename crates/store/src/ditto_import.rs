use std::collections::HashSet;
use std::path::Path;

use diptych_core::{FormatId, FormatPolicy, classify_clip};
use rusqlite::{Connection, OpenFlags};

use crate::db::{ClipStore, NewClip, NewFormat};
use crate::error::StoreError;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DittoScanReport {
    pub clip_count: usize,
    pub group_count: usize,
    pub format_row_count: usize,
    pub source_bytes: u64,
    pub redundant_ansi_bytes: u64,
    pub potential_redundant_dib_bytes: u64,
    pub dib_only_count: usize,
    pub dib_only_bytes: u64,
    pub compressible_text_bytes: u64,
    pub projected_external_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DittoImportReport {
    pub imported: usize,
    pub deduplicated: usize,
    pub skipped: usize,
    pub source_bytes: u64,
    pub sqlite_bytes: u64,
    pub external_bytes: u64,
    pub dropped_redundant_ansi: usize,
    pub dropped_redundant_dib: usize,
    pub converted_dib_to_png: usize,
    pub warnings: Vec<String>,
}

pub type DibEquivFn<'a> = dyn Fn(&[u8], &[u8]) -> bool + 'a;
pub type DibToPngFn<'a> = dyn Fn(&[u8]) -> Option<Vec<u8>> + 'a;
pub type ProgressFn<'a> = dyn Fn(&DittoProgress) + 'a;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DittoProgress {
    pub processed: usize,
    pub total: usize,
    pub imported: usize,
    pub deduplicated: usize,
    pub dropped_dib: usize,
    pub converted_dib: usize,
}

#[derive(Default)]
pub struct ImportCallbacks<'a> {
    pub verify_dib_equiv: Option<&'a DibEquivFn<'a>>,
    pub convert_dib_to_png: Option<&'a DibToPngFn<'a>>,
    pub on_progress: Option<&'a ProgressFn<'a>>,
}

impl std::fmt::Debug for ImportCallbacks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportCallbacks")
            .field("has_verify_dib_equiv", &self.verify_dib_equiv.is_some())
            .field("has_convert_dib_to_png", &self.convert_dib_to_png.is_some())
            .field("has_on_progress", &self.on_progress.is_some())
            .finish()
    }
}

struct MainColumns {
    has_date: bool,
    has_text: bool,
    has_is_group: bool,
    has_last_paste: bool,
    has_dont_auto_delete: bool,
}

/// Scans a `Ditto.db` strictly read-only and estimates lossless size reductions before import.
pub fn scan_ditto_db(source_path: &Path, policy: &FormatPolicy) -> Result<DittoScanReport, StoreError> {
    let conn = open_read_only(source_path)?;
    let cols = inspect_main_columns(&conn)?;
    let mut report = DittoScanReport::default();

    let clip_ids: Vec<i64> = if cols.has_is_group {
        report.group_count = conn
            .query_row("SELECT COUNT(*) FROM Main WHERE bIsGroup != 0", [], |r| r.get::<_, i64>(0))?
            .max(0) as usize;
        let mut stmt = conn.prepare("SELECT lID FROM Main WHERE bIsGroup = 0 ORDER BY lID ASC")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    } else {
        let mut stmt = conn.prepare("SELECT lID FROM Main ORDER BY lID ASC")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    report.clip_count = clip_ids.len();

    let mut data_stmt = conn.prepare(
        "SELECT strClipBoardFormat, COALESCE(length(ooData), 0)
         FROM Data
         WHERE lParentID = ?1",
    )?;

    for parent_id in clip_ids {
        let entries: Vec<(String, u64)> = data_stmt
            .query_map([parent_id], |r| {
                let fmt: String = r.get(0)?;
                let len: i64 = r.get(1)?;
                Ok((fmt, len.max(0) as u64))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let has_unicode = entries.iter().any(|(f, _)| f == FormatId::UNICODE_TEXT);
        let has_png = entries.iter().any(|(f, _)| f == FormatId::PNG);
        let mut clip_has_dib = false;
        let mut clip_dib_bytes = 0u64;

        for (fmt, size) in entries {
            report.format_row_count += 1;
            report.source_bytes = report.source_bytes.saturating_add(size);

            if matches!(fmt.as_str(), FormatId::ANSI_TEXT | FormatId::OEM_TEXT) && has_unicode {
                report.redundant_ansi_bytes = report.redundant_ansi_bytes.saturating_add(size);
                continue;
            }
            if matches!(fmt.as_str(), FormatId::DIB | FormatId::DIB_V5) {
                clip_has_dib = true;
                clip_dib_bytes = clip_dib_bytes.saturating_add(size);
                if has_png {
                    report.potential_redundant_dib_bytes =
                        report.potential_redundant_dib_bytes.saturating_add(size);
                    continue;
                }
            }
            if is_compressible_format(&fmt) && size >= policy.zstd_threshold_bytes {
                report.compressible_text_bytes = report.compressible_text_bytes.saturating_add(size);
            }
            if size > policy.external_blob_threshold_bytes {
                report.projected_external_bytes = report.projected_external_bytes.saturating_add(size);
            }
        }

        if clip_has_dib && !has_png {
            report.dib_only_count += 1;
            report.dib_only_bytes = report.dib_only_bytes.saturating_add(clip_dib_bytes);
        }
    }

    Ok(report)
}

/// Imports clips from a `Ditto.db` strictly read-only into `target`, streaming one clip at a time.
///
/// Without `verify_dib_equiv`, both `PNG` and `CF_DIB` are kept intact so no pixel/profile data
/// can ever be lost.
pub fn import_ditto_db(
    source_path: &Path,
    target: &mut ClipStore,
    policy: &FormatPolicy,
    callbacks: &ImportCallbacks<'_>,
) -> Result<DittoImportReport, StoreError> {
    let conn = open_read_only(source_path)?;
    let cols = inspect_main_columns(&conn)?;

    let date_expr = if cols.has_date { "COALESCE(lDate, 0)" } else { "0" };
    let last_expr = if cols.has_last_paste {
        "COALESCE(lastPasteDate, 0)"
    } else {
        "0"
    };
    let text_expr = if cols.has_text {
        "COALESCE(mText, '')"
    } else {
        "''"
    };
    let pin_expr = if cols.has_dont_auto_delete {
        "COALESCE(lDontAutoDelete, 0)"
    } else {
        "0"
    };
    let where_clause = if cols.has_is_group {
        "WHERE bIsGroup = 0"
    } else {
        ""
    };

    let sql = format!(
        "SELECT lID, {date_expr}, {last_expr}, {text_expr}, {pin_expr}
         FROM Main
         {where_clause}
         ORDER BY lID ASC"
    );
    let mut main_stmt = conn.prepare(&sql)?;
    let main_rows: Vec<(i64, i64, i64, String, bool)> = main_stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, i64>(4)? != 0,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(main_stmt);

    let mut data_stmt = conn.prepare(
        "SELECT strClipBoardFormat, ooData
         FROM Data
         WHERE lParentID = ?1",
    )?;
    let total = main_rows.len();
    let mut report = DittoImportReport::default();
    let mut batch: Vec<NewClip> = Vec::with_capacity(100);
    let flush_batch = |target: &mut ClipStore,
                           batch: &mut Vec<NewClip>,
                           report: &mut DittoImportReport,
                           parent_fallback: i64| {
        if batch.is_empty() {
            return;
        }
        let chunk = std::mem::take(batch);
        match target.insert_clips_batch(chunk) {
            Ok((ins, dup)) => {
                report.imported += ins;
                report.deduplicated += dup;
            }
            Err(err) => {
                report.warnings.push(format!("batch near clip {parent_fallback} failed: {err}"));
            }
        }
    };

    for (idx, (parent_id, raw_created, raw_last_used, fallback_text, pinned)) in
        main_rows.into_iter().enumerate()
    {
        let rows: Vec<(String, Vec<u8>)> = data_stmt
            .query_map([parent_id], |r| {
                let fmt: String = r.get(0)?;
                let data: Option<Vec<u8>> = r.get(1)?;
                Ok((fmt, data.unwrap_or_default()))
            })?
            .collect::<Result<Vec<_>, _>>()?;

        if rows.is_empty() {
            report.skipped += 1;
            continue;
        }

        let has_unicode = rows.iter().any(|(f, _)| f == FormatId::UNICODE_TEXT);
        let has_dib = rows
            .iter()
            .any(|(f, _)| matches!(f.as_str(), FormatId::DIB | FormatId::DIB_V5));
        let png_bytes = has_dib
            .then(|| {
                rows.iter()
                    .find(|(f, _)| f == FormatId::PNG)
                    .map(|(_, b)| b.clone())
            })
            .flatten();

        let mut retained_formats = Vec::new();
        let mut retained_ids = Vec::new();
        let mut full_text: Option<String> = None;
        let mut has_png_after = rows.iter().any(|(f, _)| f == FormatId::PNG);

        for (fmt_name, bytes) in rows {
            report.source_bytes = report.source_bytes.saturating_add(bytes.len() as u64);
            if bytes.is_empty() {
                continue;
            }

            if matches!(fmt_name.as_str(), FormatId::ANSI_TEXT | FormatId::OEM_TEXT) && has_unicode {
                report.dropped_redundant_ansi += 1;
                continue;
            }

            if matches!(fmt_name.as_str(), FormatId::DIB | FormatId::DIB_V5) {
                if let Some(png) = png_bytes.as_deref() {
                    let equiv = callbacks
                        .verify_dib_equiv
                        .is_some_and(|check| check(&bytes, png));
                    if equiv {
                        report.dropped_redundant_dib += 1;
                        continue;
                    }
                } else if let Some(convert) = callbacks.convert_dib_to_png
                    && !has_png_after
                    && let Some(encoded_png) = convert(&bytes)
                {
                    retained_ids.push(FormatId::new(FormatId::PNG));
                    retained_formats.push(NewFormat {
                        format: FormatId::new(FormatId::PNG),
                        raw_bytes: encoded_png,
                        allow_zstd: false,
                    });
                    has_png_after = true;
                    report.converted_dib_to_png += 1;
                    continue;
                }
            }

            if fmt_name == FormatId::UNICODE_TEXT && full_text.is_none() {
                full_text = decode_utf16_le_lossy(&bytes);
            } else if fmt_name == FormatId::ANSI_TEXT && full_text.is_none() {
                full_text = Some(decode_cstr_lossy(&bytes));
            }

            let allow_zstd =
                is_compressible_format(&fmt_name) && bytes.len() as u64 >= policy.zstd_threshold_bytes;
            let fmt_id = FormatId::new(fmt_name);
            retained_ids.push(fmt_id.clone());
            retained_formats.push(NewFormat {
                format: fmt_id,
                raw_bytes: bytes,
                allow_zstd,
            });
        }

        if retained_formats.is_empty() {
            report.skipped += 1;
            continue;
        }

        let created_at_ms = normalize_epoch_ms(raw_created);
        let last_used_at_ms = normalize_epoch_ms(raw_last_used).max(created_at_ms);
        let preview = full_text
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let t = fallback_text.trim();
                (!t.is_empty()).then_some(t)
            })
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| retained_ids[0].as_str().to_string());

        let kind = classify_clip(&retained_ids, &[]);
        let new_clip = NewClip {
            created_at_ms,
            last_used_at_ms,
            preview,
            full_text,
            source_app: None,
            kind,
            pinned,
            group_id: None,
            formats: retained_formats,
            thumbnail_bytes: None,
        };

        batch.push(new_clip);
        let processed = idx + 1;
        if batch.len() >= 100 || processed == total {
            flush_batch(target, &mut batch, &mut report, parent_id);
        }
        if let Some(cb) = callbacks.on_progress
            && (processed.is_multiple_of(25) || processed == total)
        {
            cb(&DittoProgress {
                processed,
                total,
                imported: report.imported,
                deduplicated: report.deduplicated,
                dropped_dib: report.dropped_redundant_dib,
                converted_dib: report.converted_dib_to_png,
            });
        }
    }

    flush_batch(target, &mut batch, &mut report, 0);
    let _ = target.checkpoint_and_vacuum();
    let summary = target.storage_summary()?;
    report.sqlite_bytes = summary.sqlite_bytes;
    report.external_bytes = summary.external_blob_bytes;
    Ok(report)
}

fn open_read_only(source_path: &Path) -> Result<Connection, StoreError> {
    let conn = Connection::open_with_flags(
        source_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.execute_batch(
        "PRAGMA busy_timeout = 2000;
         PRAGMA cache_size = -64000;
         PRAGMA temp_store = MEMORY;",
    )?;
    Ok(conn)
}

fn inspect_main_columns(conn: &Connection) -> Result<MainColumns, StoreError> {
    let mut stmt = conn.prepare("PRAGMA table_info(Main)")?;
    let cols: HashSet<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<Result<HashSet<_>, _>>()?;
    if !cols.contains("lID") {
        return Err(StoreError::InvalidData(
            "source database missing Main.lID column".to_string(),
        ));
    }
    Ok(MainColumns {
        has_date: cols.contains("lDate"),
        has_text: cols.contains("mText"),
        has_is_group: cols.contains("bIsGroup"),
        has_last_paste: cols.contains("lastPasteDate"),
        has_dont_auto_delete: cols.contains("lDontAutoDelete"),
    })
}

fn is_compressible_format(fmt: &str) -> bool {
    matches!(
        fmt,
        FormatId::UNICODE_TEXT | FormatId::ANSI_TEXT | FormatId::OEM_TEXT | FormatId::HTML | FormatId::RTF
    )
}

fn normalize_epoch_ms(raw: i64) -> i64 {
    if raw <= 0 {
        return 0;
    }
    // Ditto stores epoch seconds; convert to milliseconds while preserving ms inputs.
    if raw < 10_000_000_000 {
        raw.saturating_mul(1_000)
    } else {
        raw
    }
}

fn decode_utf16_le_lossy(bytes: &[u8]) -> Option<String> {
    let mut units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    if units.is_empty() {
        return None;
    }
    Some(String::from_utf16_lossy(&units))
}

fn decode_cstr_lossy(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use diptych_core::ClipKind;
    use rusqlite::params;

    use crate::db::StoreOptions;

    use super::*;

    fn utf16_bytes(text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity((text.len() + 1) * 2);
        for unit in text.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn build_sample_ditto_db(path: &Path) {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE Main (
                lID INTEGER PRIMARY KEY,
                lDate INTEGER,
                lastPasteDate INTEGER,
                mText TEXT,
                bIsGroup INTEGER DEFAULT 0,
                lDontAutoDelete INTEGER DEFAULT 0
            );
            CREATE TABLE Data (
                lID INTEGER PRIMARY KEY,
                lParentID INTEGER,
                strClipBoardFormat TEXT,
                ooData BLOB
            );",
        )
        .unwrap();

        conn.execute(
            "INSERT INTO Main (lID, lDate, lastPasteDate, mText, bIsGroup, lDontAutoDelete)
             VALUES (1, 1700000000, 1700000050, 'group folder', 1, 0),
                    (2, 1700000100, 1700000200, 'hello', 0, 1),
                    (3, 1700000300, 1700000300, 'CF_DIB', 0, 0),
                    (4, 1700000400, 1700000400, 'hello dup', 0, 0),
                    (5, 1700000500, 1700000500, 'dib only', 0, 0);",
            [],
        )
        .unwrap();

        let hello_u16 = utf16_bytes("hello ditto");
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![2, FormatId::UNICODE_TEXT, hello_u16],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![2, FormatId::ANSI_TEXT, b"hello ditto\0".to_vec()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![3, FormatId::PNG, b"png-bytes".to_vec()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![3, FormatId::DIB, vec![7u8; 4096]],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![4, FormatId::UNICODE_TEXT, utf16_bytes("hello ditto")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Data (lParentID, strClipBoardFormat, ooData) VALUES (?1, ?2, ?3)",
            params![5, FormatId::DIB, vec![3u8; 512]],
        )
        .unwrap();
    }

    #[test]
    fn scans_and_imports_ditto_db_read_only_without_data_loss() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("Ditto.db");
        build_sample_ditto_db(&src);
        let policy = FormatPolicy::default();

        let scan = scan_ditto_db(&src, &policy).unwrap();
        assert_eq!(scan.group_count, 1);
        assert_eq!(scan.clip_count, 4);
        assert_eq!(scan.redundant_ansi_bytes, 12);
        assert_eq!(scan.potential_redundant_dib_bytes, 4096);
        assert_eq!(scan.dib_only_count, 1);

        let mut store = ClipStore::open(
            dir.path().join("diptych.db"),
            StoreOptions {
                external_blob_threshold_bytes: 1024,
                zstd_threshold_bytes: 64,
                enable_mmap: false,
            },
        )
        .unwrap();

        let verify = |_dib: &[u8], _png: &[u8]| true;
        let convert = |_dib: &[u8]| Some(b"converted-png".to_vec());
        let report = import_ditto_db(
            &src,
            &mut store,
            &policy,
            &ImportCallbacks {
                verify_dib_equiv: Some(&verify),
                convert_dib_to_png: Some(&convert),
                on_progress: None,
            },
        )
        .unwrap();

        assert_eq!(report.imported, 3);
        assert_eq!(report.deduplicated, 1);
        assert_eq!(report.dropped_redundant_ansi, 1);
        assert_eq!(report.dropped_redundant_dib, 1);
        assert_eq!(report.converted_dib_to_png, 1);
        assert!(report.warnings.is_empty());

        let summaries = store.list_summaries(10).unwrap();
        assert_eq!(summaries.len(), 3);
        assert!(summaries.iter().any(|s| s.pinned && s.preview == "hello ditto"));
        assert!(summaries.iter().any(|s| s.kind == ClipKind::Image));
    }

    #[test]
    fn conservative_import_keeps_both_png_and_dib_when_no_verifier_supplied() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("Ditto.db");
        build_sample_ditto_db(&src);

        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        let report = import_ditto_db(
            &src,
            &mut store,
            &FormatPolicy::default(),
            &ImportCallbacks::default(),
        )
        .unwrap();

        assert_eq!(report.dropped_redundant_dib, 0);
        assert_eq!(report.converted_dib_to_png, 0);
        assert_eq!(report.imported, 3);
    }
}
