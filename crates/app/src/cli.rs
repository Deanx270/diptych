use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use diptych_capture::{dib_equivalent_to_png, encode_dib_to_png};
use diptych_core::{ClipKind, FormatId, FormatPolicy, SearchIndex, format_bytes};
use diptych_store::{
    ClipStore, DittoProgress, ImportCallbacks, InsertOutcome, NewClip, NewFormat, StorageQuery,
    StorageSort, StoreOptions, import_ditto_db, scan_ditto_db,
};

pub fn run_stats(db_path: &Path, policy: &FormatPolicy) -> Result<(), String> {
    let store = ClipStore::open(
        db_path,
        StoreOptions {
            external_blob_threshold_bytes: policy.external_blob_threshold_bytes,
            zstd_threshold_bytes: policy.zstd_threshold_bytes,
            enable_mmap: false,
        },
    )
    .map_err(|e| e.to_string())?;
    let summary = store.storage_summary().map_err(|e| e.to_string())?;
    let groups = store.list_groups().map_err(|e| e.to_string())?;
    let total = summary.sqlite_bytes.saturating_add(summary.external_blob_bytes);
    println!("Diptych database stats: {}", db_path.display());
    println!("  Clips:           {}", summary.clip_count);
    println!("  Pinned clips:    {}", summary.pinned_count);
    println!("  Groups:          {}", groups.len());
    println!("  SQLite size:     {}", format_bytes(summary.sqlite_bytes));
    println!(
        "  External blobs:  {} ({} files)",
        format_bytes(summary.external_blob_bytes),
        summary.external_blob_count
    );
    println!("  Total stored:    {}", format_bytes(total));
    Ok(())
}

pub fn run_scan_ditto(path: &Path, policy: &FormatPolicy) -> Result<(), String> {
    let report = scan_ditto_db(path, policy).map_err(|e| e.to_string())?;
    println!("Ditto dry-run scan (read-only): {}", path.display());
    println!("  Groups:                      {}", report.group_count);
    println!("  Clips:                       {}", report.clip_count);
    println!("  Format rows:                 {}", report.format_row_count);
    println!("  Source payload bytes:        {}", format_bytes(report.source_bytes));
    println!("  Redundant ANSI/OEM bytes:    {}", format_bytes(report.redundant_ansi_bytes));
    println!(
        "  Potential redundant DIB*:    {}",
        format_bytes(report.potential_redundant_dib_bytes)
    );
    println!(
        "  DIB-only clips:              {} ({})",
        report.dib_only_count,
        format_bytes(report.dib_only_bytes)
    );
    println!(
        "  Compressible text/HTML/RTF:  {}",
        format_bytes(report.compressible_text_bytes)
    );
    println!(
        "  Projected external blobs:    {}",
        format_bytes(report.projected_external_bytes)
    );
    println!("* Actual import drops CF_DIB only after verifying pixel/color equivalence with PNG.");
    Ok(())
}

pub fn run_import_ditto(source: &Path, dest_db: &Path, policy: &FormatPolicy) -> Result<(), String> {
    let started = Instant::now();
    let mut store = ClipStore::open(
        dest_db,
        StoreOptions {
            external_blob_threshold_bytes: policy.external_blob_threshold_bytes,
            zstd_threshold_bytes: policy.zstd_threshold_bytes,
            enable_mmap: false,
        },
    )
    .map_err(|e| e.to_string())?;

    let verify = dib_equivalent_to_png;
    let convert = encode_dib_to_png;
    let on_progress = |p: &DittoProgress| {
        print!(
            "\r  [{}/{}] imported={} dedup={} dib_dropped={} dib->png={}   ",
            p.processed, p.total, p.imported, p.deduplicated, p.dropped_dib, p.converted_dib
        );
        let _ = std::io::stdout().flush();
    };
    let report = import_ditto_db(
        source,
        &mut store,
        policy,
        &ImportCallbacks {
            verify_dib_equiv: Some(&verify),
            convert_dib_to_png: Some(&convert),
            on_progress: Some(&on_progress),
        },
    )
    .map_err(|e| e.to_string())?;
    println!();

    let total_stored = report.sqlite_bytes.saturating_add(report.external_bytes);
    let saved_pct = if report.source_bytes > 0 {
        (1.0 - (total_stored as f64 / report.source_bytes as f64)) * 100.0
    } else {
        0.0
    };

    println!("Import finished in {:.2}s", started.elapsed().as_secs_f64());
    println!("  Imported clips:          {}", report.imported);
    println!("  Deduplicated clips:      {}", report.deduplicated);
    println!("  Skipped clips:           {}", report.skipped);
    println!("  Dropped redundant ANSI:  {}", report.dropped_redundant_ansi);
    println!("  Dropped redundant DIB:   {}", report.dropped_redundant_dib);
    println!("  Converted DIB -> PNG:    {}", report.converted_dib_to_png);
    println!("  Source payload bytes:    {}", format_bytes(report.source_bytes));
    println!("  Diptych SQLite size:     {}", format_bytes(report.sqlite_bytes));
    println!("  Diptych external blobs:  {}", format_bytes(report.external_bytes));
    println!("  Total stored (savings):  {} ({saved_pct:.1}%)", format_bytes(total_stored));
    if !report.warnings.is_empty() {
        println!("  Warnings:                {}", report.warnings.len());
    }
    Ok(())
}

pub fn run_synthetic_benchmark(clip_count: usize) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("diptych-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let db_path = dir.join("bench.db");

    let mut store = ClipStore::open(&db_path, StoreOptions::default()).map_err(|e| e.to_string())?;

    let t_insert = Instant::now();
    let mut big_ids = Vec::new();
    for i in 0..clip_count {
        let is_big_media = i % 100 == 0;
        let (kind, preview, raw_bytes, allow_zstd) = if is_big_media {
            let mut blob = vec![(i % 251) as u8; 1024 * 1024];
            blob[0] = (i & 0xff) as u8;
            blob[1] = ((i >> 8) & 0xff) as u8;
            (ClipKind::Image, format!("screenshot-{i}.png"), blob, false)
        } else {
            (
                ClipKind::Text,
                format!("clip snippet #{i}: PRAGMA journal_mode = WAL; stray-signal-{i}"),
                format!("clip snippet #{i}: PRAGMA journal_mode = WAL; stray-signal-{i}").into_bytes(),
                true,
            )
        };
        let outcome = store
            .insert_clip(NewClip {
                created_at_ms: i as i64,
                last_used_at_ms: i as i64,
                preview,
                full_text: None,
                source_app: Some(if is_big_media {
                    "SnippingTool.exe".to_string()
                } else {
                    "Code.exe".to_string()
                }),
                kind,
                pinned: false,
                group_id: None,
                formats: vec![NewFormat {
                    format: FormatId::new(if is_big_media {
                        FormatId::PNG
                    } else {
                        FormatId::UNICODE_TEXT
                    }),
                    raw_bytes,
                    allow_zstd,
                }],
                thumbnail_bytes: None,
            })
            .map_err(|e| e.to_string())?;
        if is_big_media && let InsertOutcome::Inserted(id) = outcome {
            big_ids.push(id);
        }
    }
    let insert_ms = t_insert.elapsed().as_secs_f64() * 1000.0;
    let before = store.storage_summary().map_err(|e| e.to_string())?;

    let t_summaries = Instant::now();
    let summaries = store.list_summaries(clip_count).map_err(|e| e.to_string())?;
    let mut index = SearchIndex::with_capacity(summaries.len(), 64);
    index.rebuild(&summaries);
    let index_ms = t_summaries.elapsed().as_secs_f64() * 1000.0;

    let t_search = Instant::now();
    let hits = index.search("stray-signal", 50);
    let search_ms = t_search.elapsed().as_secs_f64() * 1000.0;

    let t_storage = Instant::now();
    let top_large = store
        .query_storage(&StorageQuery {
            sort: StorageSort::SizeDesc,
            limit: 100,
            ..StorageQuery::default()
        })
        .map_err(|e| e.to_string())?;
    let storage_open_ms = t_storage.elapsed().as_secs_f64() * 1000.0;

    let t_delete = Instant::now();
    let del = store.delete_clips_batch(&big_ids).map_err(|e| e.to_string())?;
    let sweep = store.sweep_orphans(Duration::ZERO).map_err(|e| e.to_string())?;
    let delete_ms = t_delete.elapsed().as_secs_f64() * 1000.0;

    drop(store);
    let _ = std::fs::remove_dir_all(&dir);

    println!("Synthetic benchmark ({clip_count} clips, {} × 1 MB media):", big_ids.len());
    println!("  Seed insert time:          {insert_ms:.1} ms");
    println!("  SQLite metadata DB size:   {}", format_bytes(before.sqlite_bytes));
    println!("  External blob store size:  {}", format_bytes(before.external_blob_bytes));
    println!("  Load + build SearchIndex:  {index_ms:.2} ms (arena {})", format_bytes(index.arena_bytes() as u64));
    println!("  frizbee search latency:    {search_ms:.2} ms ({} hits)", hits.hits.len());
    println!("  Storage Manager open:      {storage_open_ms:.2} ms ({} rows)", top_large.len());
    println!(
        "  Bulk delete + blob sweep:  {delete_ms:.2} ms (deleted {} clips, reclaimed {})",
        del.deleted_clips,
        format_bytes(sweep.reclaimed_bytes)
    );
    Ok(())
}
