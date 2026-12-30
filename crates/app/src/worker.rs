use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use diptych_capture::{
    THUMBNAIL_MAX_EDGE, encode_bgra_to_png, encode_dib_to_png, generate_png_thumbnail,
    parse_hdrop_paths, prepare_clip, stitch_pngs, synthesize_dib_from_png,
};
use diptych_core::{
    ClipId, ClipSummary, FormatId, FormatPolicy, GroupId, PrivacyFlags, RawClip, RetentionPolicy,
    TextTransform, apply_text_transform, hash_bytes, html_to_plain_text, png_to_html_img_tag,
};
use diptych_platform_win32::{
    WindowHandle, build_hdrop_bytes, is_local_fixed_drive, shell_thumbnail_bgra,
};
use diptych_store::{
    ClipStore, DeleteReport, GroupRecord, InsertOutcome, StorageQuery, StorageSummary,
    StoreOptions, StoredFormatMeta,
};
use regex::RegexBuilder;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_WORKER_DONE: u32 = WM_APP + 1;

#[derive(Debug, Clone, Copy)]
pub enum SpecialPasteMode {
    HtmlAsPlainText,
    ImageAsHtmlImg,
    StitchHorizontal,
    StitchVertical,
}

#[derive(Debug)]
pub struct DragPayload {
    pub formats: Vec<(FormatId, Vec<u8>)>,
    pub file_count: usize,
    pub clip_count: usize,
}

#[derive(Debug)]
pub enum WorkerJob {
    LoadInitialSummaries,
    LoadGroups,
    CreateGroup {
        name: String,
        parent: Option<GroupId>,
        assign_clip: Option<ClipId>,
    },
    RenameGroup {
        id: GroupId,
        name: String,
    },
    DeleteGroup(GroupId),
    SetClipPinned {
        id: ClipId,
        pinned: bool,
    },
    SetClipGroup {
        id: ClipId,
        group_id: Option<GroupId>,
    },
    LoadProperties(ClipId),
    UpdateClipText {
        id: ClipId,
        new_text: String,
        paste_after: bool,
        target_hwnd: WindowHandle,
    },
    Capture {
        raw: RawClip,
        privacy: PrivacyFlags,
    },
    LoadPreview(ClipId),
    LoadTooltip {
        generation: u64,
        id: ClipId,
    },
    LoadThumbnail {
        id: ClipId,
        upgrade_label: bool,
    },
    SearchFullText {
        generation: u64,
        query: String,
        limit: usize,
    },
    SearchRegex {
        generation: u64,
        pattern: String,
        group_filter: Option<GroupId>,
        limit: usize,
    },
    LoadStorage(StorageQuery),
    LoadFormatsMeta(ClipId),
    PreparePaste {
        id: ClipId,
        plain_text: bool,
        transform: Option<TextTransform>,
        target_hwnd: WindowHandle,
        update_order: bool,
    },
    LoadPasteFormats(ClipId),
    PrepareSingleFormatPaste {
        id: ClipId,
        format: FormatId,
        target_hwnd: WindowHandle,
        update_order: bool,
    },
    CopyOnly {
        id: ClipId,
    },
    CopyToBuffer {
        id: ClipId,
        slot: usize,
    },
    LoadCompare {
        left: ClipId,
        right: ClipId,
    },
    PrepareMultiPaste {
        ids: Vec<ClipId>,
        separator: String,
        target_hwnd: WindowHandle,
        update_order: bool,
    },
    PrepareSpecialPaste {
        ids: Vec<ClipId>,
        mode: SpecialPasteMode,
        target_hwnd: WindowHandle,
        update_order: bool,
    },
    PrepareDrag {
        clips: Vec<(ClipId, String)>,
        files_only: bool,
        separator: String,
        reply: SyncSender<Result<DragPayload, String>>,
    },
    TouchClips(Vec<ClipId>),
    UpdatePolicies {
        format_policy: FormatPolicy,
        retention_policy: RetentionPolicy,
    },
    DeleteClips(Vec<ClipId>),
    DeleteUnusedClips,
    ExportClip(ClipId),
    BackupDatabase,
    RestoreDatabase(PathBuf),
    CompactDatabase,
    LoadStats,
    TrimMemory,
    RunRetention,
    Shutdown,
}

#[derive(Debug)]
pub enum WorkerEvent {
    InitialSummaries(Vec<ClipSummary>),
    GroupsLoaded(Vec<GroupRecord>),
    GroupCreated {
        group: GroupRecord,
        assigned_clip: Option<ClipId>,
    },
    GroupRenamed {
        id: GroupId,
        name: String,
    },
    GroupDeleted(GroupId),
    ClipPinChanged {
        id: ClipId,
        pinned: bool,
    },
    ClipGroupChanged {
        id: ClipId,
        group_id: Option<GroupId>,
    },
    PropertiesLoaded {
        id: ClipId,
        text: Option<String>,
        formats: Vec<StoredFormatMeta>,
    },
    ClipTextUpdated {
        summary: ClipSummary,
        paste_after: bool,
        target_hwnd: WindowHandle,
    },
    ClipCaptured {
        summary: ClipSummary,
        deduplicated: bool,
        ephemeral_warning: Option<String>,
    },
    PreviewLoaded {
        id: ClipId,
        text: Option<String>,
        html: Option<String>,
        rtf: Option<String>,
        png_bytes: Option<Vec<u8>>,
        png_dims: Option<(u32, u32)>,
        formats: Vec<StoredFormatMeta>,
    },
    TooltipLoaded {
        generation: u64,
        id: ClipId,
        text: Option<String>,
        png_bytes: Option<Vec<u8>>,
        png_dims: Option<(u32, u32)>,
    },
    ThumbnailLoaded {
        id: ClipId,
        png_bytes: Vec<u8>,
        upgraded_preview: Option<String>,
    },
    FullTextResults {
        generation: u64,
        ids: Vec<ClipId>,
    },
    RegexResults {
        generation: u64,
        ids: Vec<ClipId>,
        error: Option<String>,
    },
    StorageLoaded {
        rows: Vec<ClipSummary>,
        summary: StorageSummary,
    },
    FormatsMetaLoaded {
        id: ClipId,
        formats: Vec<StoredFormatMeta>,
    },
    PasteFormatsLoaded {
        id: ClipId,
        formats: Vec<StoredFormatMeta>,
        has_synthesized_dib: bool,
    },
    DatabaseRestored(String),
    PasteReady {
        target_hwnd: WindowHandle,
        formats: Vec<(FormatId, Vec<u8>)>,
    },
    CopyReady {
        formats: Vec<(FormatId, Vec<u8>)>,
    },
    BufferLoaded {
        slot: usize,
        formats: Vec<(FormatId, Vec<u8>)>,
    },
    CompareLoaded {
        left_id: ClipId,
        right_id: ClipId,
        left_text: String,
        right_text: String,
    },
    DeleteComplete {
        report: DeleteReport,
        summary: StorageSummary,
    },
    StatsLoaded {
        clip_count: usize,
        pinned_count: usize,
        group_count: usize,
        sqlite_bytes: u64,
        external_blob_bytes: u64,
        external_blob_count: usize,
    },
    Status(String),
    Error(String),
}

pub struct WorkerHandle {
    tx: Sender<WorkerJob>,
    rx: Receiver<WorkerEvent>,
    join: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    pub fn spawn(
        notify_hwnd: WindowHandle,
        db_path: PathBuf,
        mut format_policy: FormatPolicy,
        mut retention_policy: RetentionPolicy,
    ) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<WorkerJob>();
        let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

        let join = thread::spawn(move || {
            let options = StoreOptions {
                external_blob_threshold_bytes: format_policy.external_blob_threshold_bytes,
                zstd_threshold_bytes: format_policy.zstd_threshold_bytes,
                enable_mmap: is_local_fixed_drive(&db_path),
            };
            let mut store = match ClipStore::open(&db_path, options) {
                Ok(store) => store,
                Err(err) => {
                    emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string()));
                    return;
                }
            };

            while let Ok(job) = job_rx.recv() {
                match job {
                    WorkerJob::LoadInitialSummaries => {
                        match store.list_summaries(25_000) {
                            Ok(list) => emit(&evt_tx, notify_hwnd, WorkerEvent::InitialSummaries(list)),
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                        }
                    }
                    WorkerJob::LoadGroups => match store.list_groups() {
                        Ok(groups) => emit(&evt_tx, notify_hwnd, WorkerEvent::GroupsLoaded(groups)),
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::CreateGroup {
                        name,
                        parent,
                        assign_clip,
                    } => match store.create_group(&name, parent) {
                        Ok(group) => {
                            if let Some(cid) = assign_clip {
                                let _ = store.set_clip_group(cid, Some(group.id));
                            }
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::GroupCreated { group, assigned_clip: assign_clip },
                            );
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::RenameGroup { id, name } => match store.rename_group(id, &name) {
                        Ok(true) => emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::GroupRenamed { id, name },
                        ),
                        Ok(false) => {}
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::DeleteGroup(gid) => match store.delete_group(gid) {
                        Ok(true) => emit(&evt_tx, notify_hwnd, WorkerEvent::GroupDeleted(gid)),
                        Ok(false) => {}
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::SetClipPinned { id, pinned } => {
                        match store.set_clip_pinned(id, pinned) {
                            Ok(true) => emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::ClipPinChanged { id, pinned },
                            ),
                            Ok(false) => {}
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                        }
                    }
                    WorkerJob::SetClipGroup { id, group_id } => {
                        match store.set_clip_group(id, group_id) {
                            Ok(true) => emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::ClipGroupChanged { id, group_id },
                            ),
                            Ok(false) => {}
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                        }
                    }
                    WorkerJob::LoadProperties(id) => {
                        let formats = store.clip_formats_meta(id).unwrap_or_default();
                        let text = store
                            .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                            .ok()
                            .and_then(|b| diptych_capture::decode_utf16_le_text(&b));
                        emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::PropertiesLoaded { id, text, formats },
                        );
                    }
                    WorkerJob::UpdateClipText {
                        id,
                        new_text,
                        paste_after,
                        target_hwnd,
                    } => match store.update_clip_text(id, &new_text) {
                        Ok(summary) => emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::ClipTextUpdated {
                                summary,
                                paste_after,
                                target_hwnd,
                            },
                        ),
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::Capture { raw, privacy } => {
                        if let Ok(prepared) = prepare_clip(raw, privacy, &format_policy) {
                            let ephemeral_warning = (!prepared.ephemeral_paths.is_empty()).then(|| {
                                format!(
                                    "Temp file path copied (may disappear): {}",
                                    prepared.ephemeral_paths[0]
                                )
                            });
                            match store.insert_clip(prepared.clip) {
                                Ok(outcome) => {
                                    let (id, deduplicated) = match outcome {
                                        InsertOutcome::Inserted(id) => (id, false),
                                        InsertOutcome::Deduplicated(id) => (id, true),
                                    };
                                    if let Ok(list) = store.query_storage(&StorageQuery {
                                        sort: diptych_store::StorageSort::LastUsedDesc,
                                        limit: 1,
                                        ..StorageQuery::default()
                                    }) && let Some(summary) = list.into_iter().find(|s| s.id == id)
                                    {
                                        emit(
                                            &evt_tx,
                                            notify_hwnd,
                                            WorkerEvent::ClipCaptured {
                                                summary,
                                                deduplicated,
                                                ephemeral_warning,
                                            },
                                        );
                                    }
                                }
                                Err(err) => {
                                    emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string()));
                                }
                            }
                        }
                    }
                    WorkerJob::LoadPreview(id) => {
                        let formats = store.clip_formats_meta(id).unwrap_or_default();
                        let text = store
                            .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                            .ok()
                            .and_then(|b| diptych_capture::decode_utf16_le_text(&b));
                        let html = store
                            .read_format_bytes(id, &FormatId::new(FormatId::HTML))
                            .ok()
                            .map(|b| String::from_utf8_lossy(&b).into_owned());
                        let rtf = store
                            .read_format_bytes(id, &FormatId::new(FormatId::RTF))
                            .ok()
                            .map(|b| String::from_utf8_lossy(&b).into_owned());
                        let png_meta = formats
                            .iter()
                            .find(|f| f.format.as_str() == FormatId::PNG);
                        const PREVIEW_MAX_EDGE: u32 = 768;
                        let raw_png = if png_meta
                            .is_some_and(|f| f.stored_size_bytes <= 12 * 1024 * 1024)
                        {
                            store
                                .read_format_bytes(id, &FormatId::new(FormatId::PNG))
                                .ok()
                                .or_else(|| store.read_thumbnail(id).ok().flatten())
                        } else {
                            store
                                .read_thumbnail(id)
                                .ok()
                                .flatten()
                                .or_else(|| store.read_format_bytes(id, &FormatId::new(FormatId::PNG)).ok())
                        };
                        let (png_bytes, png_dims) = match raw_png {
                            Some(raw) => {
                                let dims = diptych_capture::png_dimensions(&raw);
                                let display = if let Some((w, h)) = dims
                                    && w.max(h) > PREVIEW_MAX_EDGE
                                {
                                    diptych_capture::generate_png_thumbnail(&raw, PREVIEW_MAX_EDGE)
                                        .unwrap_or(raw)
                                } else {
                                    raw
                                };
                                (Some(display), dims)
                            }
                            None => (None, None),
                        };
                        emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::PreviewLoaded {
                                id,
                                text,
                                html,
                                rtf,
                                png_bytes,
                                png_dims,
                                formats,
                            },
                        );
                    }
                    WorkerJob::LoadTooltip { generation, id } => {
                        const TOOLTIP_MAX_EDGE: u32 = 420;
                        const TOOLTIP_MAX_CHARS: usize = 1_600;
                        let formats = store.clip_formats_meta(id).unwrap_or_default();
                        let has_png = formats.iter().any(|f| f.format.as_str() == FormatId::PNG);
                        let raw_png = if has_png
                            && formats
                                .iter()
                                .find(|f| f.format.as_str() == FormatId::PNG)
                                .is_some_and(|f| f.stored_size_bytes <= 8 * 1024 * 1024)
                        {
                            store
                                .read_format_bytes(id, &FormatId::new(FormatId::PNG))
                                .ok()
                                .or_else(|| store.read_thumbnail(id).ok().flatten())
                        } else {
                            store.read_thumbnail(id).ok().flatten()
                        };
                        let (png_bytes, png_dims) = match raw_png {
                            Some(raw) => {
                                let dims = diptych_capture::png_dimensions(&raw);
                                let display = if let Some((w, h)) = dims
                                    && w.max(h) > TOOLTIP_MAX_EDGE
                                {
                                    diptych_capture::generate_png_thumbnail(&raw, TOOLTIP_MAX_EDGE)
                                        .unwrap_or(raw)
                                } else {
                                    raw
                                };
                                (Some(display), dims)
                            }
                            None => (None, None),
                        };
                        let text = if png_bytes.is_some() {
                            None
                        } else {
                            let raw_text = store
                                .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                                .ok()
                                .and_then(|b| diptych_capture::decode_utf16_le_text(&b))
                                .or_else(|| {
                                    store
                                        .read_format_bytes(id, &FormatId::new(FormatId::HTML))
                                        .ok()
                                        .map(|b| html_to_plain_text(&String::from_utf8_lossy(&b)))
                                })
                                .or_else(|| {
                                    store
                                        .read_format_bytes(id, &FormatId::new(FormatId::HDROP))
                                        .ok()
                                        .map(|h| parse_hdrop_paths(&h).join("\n"))
                                        .filter(|s| !s.is_empty())
                                });
                            raw_text.map(|t| {
                                if t.chars().count() > TOOLTIP_MAX_CHARS {
                                    let cut: String = t.chars().take(TOOLTIP_MAX_CHARS).collect();
                                    format!("{cut}…")
                                } else {
                                    t
                                }
                            })
                        };
                        emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::TooltipLoaded {
                                generation,
                                id,
                                text,
                                png_bytes,
                                png_dims,
                            },
                        );
                    }
                    WorkerJob::LoadThumbnail { id, upgrade_label } => {
                        let cached = store.read_thumbnail(id).ok().flatten();
                        let (thumb_opt, upgraded_preview) = if let Some(thumb) = cached {
                            let label = upgrade_label
                                .then(|| {
                                    store
                                        .read_format_bytes(id, &FormatId::new(FormatId::PNG))
                                        .ok()
                                        .and_then(|b| png_dimensions(&b))
                                        .and_then(|(w, h)| {
                                            store.update_preview(id, &format!("{w} × {h} PNG")).ok()
                                        })
                                })
                                .flatten();
                            (Some(thumb), label)
                        } else {
                            let png_source = store
                                .read_format_bytes(id, &FormatId::new(FormatId::PNG))
                                .ok()
                                .or_else(|| {
                                    store
                                        .read_format_bytes(id, &FormatId::new(FormatId::DIB))
                                        .ok()
                                        .and_then(|d| encode_dib_to_png(&d))
                                });
                            if let Some(png) = png_source {
                                let label = upgrade_label
                                    .then(|| {
                                        png_dimensions(&png).and_then(|(w, h)| {
                                            store.update_preview(id, &format!("{w} × {h} PNG")).ok()
                                        })
                                    })
                                    .flatten();
                                let generated = generate_png_thumbnail(&png, THUMBNAIL_MAX_EDGE);
                                if let Some(ref thumb) = generated {
                                    let _ = store.set_thumbnail(id, thumb);
                                }
                                (generated, label)
                            } else {
                                let shell_thumb = store
                                    .read_format_bytes(id, &FormatId::new(FormatId::HDROP))
                                    .ok()
                                    .and_then(|hdrop| parse_hdrop_paths(&hdrop).into_iter().next())
                                    .and_then(|first_path| {
                                        let p = Path::new(&first_path);
                                        shell_thumbnail_bgra(p, THUMBNAIL_MAX_EDGE, true)
                                            .or_else(|| {
                                                shell_thumbnail_bgra(p, THUMBNAIL_MAX_EDGE, false)
                                            })
                                    })
                                    .and_then(|(w, h, bgra)| encode_bgra_to_png(w, h, &bgra));
                                if let Some(ref thumb) = shell_thumb {
                                    let _ = store.set_thumbnail(id, thumb);
                                }
                                (shell_thumb, None)
                            }
                        };
                        if let Some(png_bytes) = thumb_opt {
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::ThumbnailLoaded {
                                    id,
                                    png_bytes,
                                    upgraded_preview,
                                },
                            );
                        }
                    }
                    WorkerJob::SearchFullText {
                        generation,
                        query,
                        limit,
                    } => match store.search_full_text(&query, limit) {
                        Ok(ids) => emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::FullTextResults { generation, ids },
                        ),
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::SearchRegex {
                        generation,
                        pattern,
                        group_filter,
                        limit,
                    } => {
                        let compiled = RegexBuilder::new(&pattern)
                            .case_insensitive(true)
                            .size_limit(2 * 1024 * 1024)
                            .build();
                        match compiled {
                            Ok(re) => {
                                let ids = store
                                    .list_summaries(25_000)
                                    .map(|list| {
                                        list.into_iter()
                                            .filter(|s| {
                                                group_filter.is_none_or(|g| s.group_id == Some(g))
                                                    && re.is_match(&s.preview)
                                            })
                                            .take(limit)
                                            .map(|s| s.id)
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::RegexResults {
                                        generation,
                                        ids,
                                        error: None,
                                    },
                                );
                            }
                            Err(err) => emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::RegexResults {
                                    generation,
                                    ids: Vec::new(),
                                    error: Some(format!("Invalid regex: {err}")),
                                },
                            ),
                        }
                    }
                    WorkerJob::LoadStorage(query) => {
                        match (store.query_storage(&query), store.storage_summary()) {
                            (Ok(rows), Ok(summary)) => {
                                emit(&evt_tx, notify_hwnd, WorkerEvent::StorageLoaded { rows, summary });
                            }
                            (Err(err), _) | (_, Err(err)) => {
                                emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string()));
                            }
                        }
                    }
                    WorkerJob::LoadFormatsMeta(id) => match store.clip_formats_meta(id) {
                        Ok(formats) => {
                            emit(&evt_tx, notify_hwnd, WorkerEvent::FormatsMetaLoaded { id, formats });
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::CopyOnly { id } => {
                        match load_paste_payload(&store, id, false, None) {
                            Ok(formats) if !formats.is_empty() => {
                                emit(&evt_tx, notify_hwnd, WorkerEvent::CopyReady { formats });
                            }
                            Ok(_) => {}
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                        }
                    }
                    WorkerJob::CopyToBuffer { id, slot } => {
                        match load_paste_payload(&store, id, false, None) {
                            Ok(formats) if !formats.is_empty() => {
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::BufferLoaded { slot, formats },
                                );
                            }
                            Ok(_) => {}
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                        }
                    }
                    WorkerJob::LoadCompare { left, right } => {
                        let read_txt = |id: ClipId| -> String {
                            store
                                .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                                .ok()
                                .and_then(|b| diptych_capture::decode_utf16_le_text(&b))
                                .unwrap_or_default()
                        };
                        emit(
                            &evt_tx,
                            notify_hwnd,
                            WorkerEvent::CompareLoaded {
                                left_id: left,
                                right_id: right,
                                left_text: read_txt(left),
                                right_text: read_txt(right),
                            },
                        );
                    }
                    WorkerJob::PreparePaste {
                        id,
                        plain_text,
                        transform,
                        target_hwnd,
                        update_order,
                    } => {
                        let payload = load_paste_payload(&store, id, plain_text || transform.is_some(), transform);
                        match payload {
                            Ok(formats) if !formats.is_empty() => {
                                if update_order {
                                    let _ = store.touch_last_used(id, now_unix_ms());
                                }
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::PasteReady {
                                        target_hwnd,
                                        formats,
                                    },
                                );
                            }
                            Ok(_) => {}
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                        }
                    }
                    WorkerJob::PrepareMultiPaste {
                        ids,
                        separator,
                        target_hwnd,
                        update_order,
                    } => {
                        let mut parts = Vec::with_capacity(ids.len());
                        let mut touched = Vec::new();
                        for id in ids {
                            if let Ok(raw) =
                                store.read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                                && let Some(text) = diptych_capture::decode_utf16_le_text(&raw)
                            {
                                parts.push(text);
                                touched.push(id);
                            }
                        }
                        if !parts.is_empty() {
                            if update_order {
                                let now = now_unix_ms();
                                for id in touched {
                                    let _ = store.touch_last_used(id, now);
                                }
                            }
                            let joined = parts.join(&separator);
                            let mut wide: Vec<u8> =
                                joined.encode_utf16().flat_map(u16::to_le_bytes).collect();
                            wide.extend_from_slice(&[0, 0]);
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::PasteReady {
                                    target_hwnd,
                                    formats: vec![(FormatId::new(FormatId::UNICODE_TEXT), wide)],
                                },
                            );
                        } else {
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::Error(
                                    "Selected clips contain no text to join.".to_string(),
                                ),
                            );
                        }
                    }
                    WorkerJob::PrepareSpecialPaste {
                        ids,
                        mode,
                        target_hwnd,
                        update_order,
                    } => {
                        let res = prepare_special_paste(&mut store, &ids, mode, update_order);
                        match res {
                            Ok(formats) => emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::PasteReady {
                                    target_hwnd,
                                    formats,
                                },
                            ),
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                        }
                    }
                    WorkerJob::PrepareDrag {
                        clips,
                        files_only,
                        separator,
                        reply,
                    } => {
                        let res = build_drag_payload(
                            &store,
                            &clips,
                            files_only,
                            &separator,
                            &drag_temp_dir(),
                        );
                        let _ = reply.send(res);
                    }
                    WorkerJob::TouchClips(ids) => {
                        let now = now_unix_ms();
                        for id in ids {
                            let _ = store.touch_last_used(id, now);
                        }
                    }
                    WorkerJob::LoadPasteFormats(id) => match store.clip_formats_meta(id) {
                        Ok(formats) => {
                            let has_png = formats.iter().any(|f| f.format.as_str() == FormatId::PNG);
                            let has_dib = formats
                                .iter()
                                .any(|f| matches!(f.format.as_str(), FormatId::DIB | FormatId::DIB_V5));
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::PasteFormatsLoaded {
                                    id,
                                    formats,
                                    has_synthesized_dib: has_png && !has_dib,
                                },
                            );
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::PrepareSingleFormatPaste {
                        id,
                        format,
                        target_hwnd,
                        update_order,
                    } => {
                        let bytes = store
                            .read_format_bytes(id, &format)
                            .ok()
                            .or_else(|| {
                                (format.as_str() == FormatId::DIB)
                                    .then(|| {
                                        store
                                            .read_format_bytes(id, &FormatId::new(FormatId::PNG))
                                            .ok()
                                            .and_then(|png| synthesize_dib_from_png(&png))
                                    })
                                    .flatten()
                            });
                        match bytes {
                            Some(data) => {
                                if update_order {
                                    let _ = store.touch_last_used(id, now_unix_ms());
                                }
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::PasteReady {
                                        target_hwnd,
                                        formats: vec![(format, data)],
                                    },
                                );
                            }
                            None => emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::Error(format!(
                                    "Format {} is unavailable for clip #{}.",
                                    format.as_str(),
                                    id.0
                                )),
                            ),
                        }
                    }
                    WorkerJob::BackupDatabase => {
                        let backup_dir = store
                            .db_path()
                            .parent()
                            .unwrap_or_else(|| Path::new("."))
                            .join("backups");
                        let unix_secs = now_unix_ms() / 1000;
                        match store.backup_database(&backup_dir, unix_secs) {
                            Ok(dest) => {
                                let name = dest
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("backup.db");
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::Status(format!("Backed up to backups\\{name}")),
                                );
                            }
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                        }
                    }
                    WorkerJob::RestoreDatabase(src_path) => {
                        let reopen_opts = StoreOptions {
                            external_blob_threshold_bytes: format_policy
                                .external_blob_threshold_bytes,
                            zstd_threshold_bytes: format_policy.zstd_threshold_bytes,
                            enable_mmap: is_local_fixed_drive(&db_path),
                        };
                        match restore_database_in_place(&mut store, &db_path, reopen_opts, &src_path)
                        {
                            Ok((count, name)) => {
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::DatabaseRestored(format!(
                                        "Restored {count} clip(s) from {name}"
                                    )),
                                );
                                if let Ok(list) = store.list_summaries(25_000) {
                                    emit(&evt_tx, notify_hwnd, WorkerEvent::InitialSummaries(list));
                                }
                                if let Ok(groups) = store.list_groups() {
                                    emit(&evt_tx, notify_hwnd, WorkerEvent::GroupsLoaded(groups));
                                }
                            }
                            Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                        }
                    }
                    WorkerJob::CompactDatabase => match store.checkpoint_and_vacuum() {
                        Ok(()) => {
                            if let Ok(summary) = store.storage_summary() {
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::Status(format!(
                                        "Compacted DB ({})",
                                        diptych_core::format_bytes(summary.sqlite_bytes)
                                    )),
                                );
                            }
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::TrimMemory => {
                        store.shrink_memory();
                    }
                    WorkerJob::LoadStats => {
                        if let Ok(summary) = store.storage_summary() {
                            let group_count = store.list_groups().map(|g| g.len()).unwrap_or(0);
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::StatsLoaded {
                                    clip_count: summary.clip_count,
                                    pinned_count: summary.pinned_count,
                                    group_count,
                                    sqlite_bytes: summary.sqlite_bytes,
                                    external_blob_bytes: summary.external_blob_bytes,
                                    external_blob_count: summary.external_blob_count,
                                },
                            );
                        }
                    }
                    WorkerJob::UpdatePolicies {
                        format_policy: next_fmt,
                        retention_policy: next_ret,
                    } => {
                        format_policy = next_fmt;
                        retention_policy = next_ret;
                    }
                    WorkerJob::DeleteClips(ids) => match store.delete_clips_batch(&ids) {
                        Ok(report) => {
                            let _ = store.sweep_orphans(Duration::from_secs(60));
                            if let Ok(summary) = store.storage_summary() {
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::DeleteComplete { report, summary },
                                );
                            }
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::DeleteUnusedClips => match store.delete_unused_clips() {
                        Ok(report) => {
                            let _ = store.sweep_orphans(Duration::from_secs(60));
                            if let Ok(summary) = store.storage_summary() {
                                emit(
                                    &evt_tx,
                                    notify_hwnd,
                                    WorkerEvent::DeleteComplete { report, summary },
                                );
                            }
                            if let Ok(list) = store.list_summaries(25_000) {
                                emit(&evt_tx, notify_hwnd, WorkerEvent::InitialSummaries(list));
                            }
                        }
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err.to_string())),
                    },
                    WorkerJob::ExportClip(id) => match export_clip_to_downloads(&store, id) {
                        Ok(msg) => emit(&evt_tx, notify_hwnd, WorkerEvent::Status(msg)),
                        Err(err) => emit(&evt_tx, notify_hwnd, WorkerEvent::Error(err)),
                    },
                    WorkerJob::RunRetention => {
                        if let Ok((_plan, report)) = store.run_retention(&retention_policy, now_unix_ms()) {
                            let _ = store.sweep_orphans(Duration::from_secs(60));
                            emit(
                                &evt_tx,
                                notify_hwnd,
                                WorkerEvent::Status(format!(
                                    "Retention removed {} clip(s)",
                                    report.deleted_clips
                                )),
                            );
                        }
                    }
                    WorkerJob::Shutdown => {
                        let _ = store.sweep_orphans(Duration::from_secs(60));
                        let _ = store.checkpoint_and_vacuum();
                        break;
                    }
                }
            }
        });

        Self {
            tx: job_tx,
            rx: evt_rx,
            join: Some(join),
        }
    }

    pub fn send(&self, job: WorkerJob) {
        let _ = self.tx.send(job);
    }

    pub fn drain_events(&self) -> Vec<WorkerEvent> {
        let mut out = Vec::new();
        while let Ok(evt) = self.rx.try_recv() {
            out.push(evt);
        }
        out
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(WorkerJob::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn emit(tx: &Sender<WorkerEvent>, notify_hwnd: WindowHandle, evt: WorkerEvent) {
    let _ = tx.send(evt);
    if !notify_hwnd.is_null() {
        // SAFETY: `notify_hwnd` is the app message window; `PostMessageW` is thread-safe.
        unsafe {
            PostMessageW(notify_hwnd.as_raw(), WM_APP_WORKER_DONE, 0, 0);
        }
    }
}

fn load_paste_payload(
    store: &ClipStore,
    id: ClipId,
    plain_text: bool,
    transform: Option<TextTransform>,
) -> Result<Vec<(FormatId, Vec<u8>)>, String> {
    if plain_text {
        let id_fmt = FormatId::new(FormatId::UNICODE_TEXT);
        let bytes = store
            .read_format_bytes(id, &id_fmt)
            .map_err(|e| e.to_string())?;
        if let Some(t) = transform
            && let Some(text) = diptych_capture::decode_utf16_le_text(&bytes)
        {
            let transformed = apply_text_transform(&text, t);
            let mut wide: Vec<u8> = transformed
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            wide.extend_from_slice(&[0, 0]);
            return Ok(vec![(id_fmt, wide)]);
        }
        return Ok(vec![(id_fmt, bytes)]);
    }

    let metas = store.clip_formats_meta(id).map_err(|e| e.to_string())?;
    let mut out = Vec::with_capacity(metas.len() + 1);
    let mut png_data: Option<Vec<u8>> = None;
    let mut has_dib = false;

    for meta in metas {
        let data = store
            .read_format_bytes(id, &meta.format)
            .map_err(|e| e.to_string())?;
        if meta.format.as_str() == FormatId::PNG {
            png_data = Some(data.clone());
        } else if matches!(meta.format.as_str(), FormatId::DIB | FormatId::DIB_V5) {
            has_dib = true;
        }
        out.push((meta.format, data));
    }

    if !has_dib
        && let Some(png) = png_data
        && let Some(dib) = synthesize_dib_from_png(&png)
    {
        out.push((FormatId::new(FormatId::DIB), dib));
    }

    Ok(out)
}

fn drag_temp_dir() -> PathBuf {
    std::env::temp_dir().join("DiptychDrag")
}

/// Removes temporary materialized drag files older than 24 hours without touching active uploads.
pub fn cleanup_stale_drag_files() {
    let dir = drag_temp_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let cutoff = Duration::from_secs(24 * 60 * 60);
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
            && let Ok(modified) = meta.modified()
            && now.duration_since(modified).is_ok_and(|age| age > cutoff)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn sanitize_drag_stem(preview: &str) -> String {
    let trimmed = preview.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("CF_DIB")
        || trimmed.eq_ignore_ascii_case("CF_DIBV5")
        || trimmed.eq_ignore_ascii_case("PNG")
        || trimmed.eq_ignore_ascii_case("DIB")
        || trimmed.ends_with(" PNG")
            && trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '×' | 'x' | 'X' | 'P' | 'N' | 'G'))
    {
        return "clip".to_string();
    }

    let mut stem = String::with_capacity(trimmed.len().min(40));
    let mut prev_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            stem.push(ch);
            prev_dash = false;
        } else if (ch == '-' || ch.is_whitespace() || ch == '.') && !prev_dash && !stem.is_empty() {
            stem.push('-');
            prev_dash = true;
        }
        if stem.len() >= 40 {
            break;
        }
    }
    let clean = stem.trim_matches('-');
    if clean.is_empty() {
        "clip".to_string()
    } else {
        clean.to_string()
    }
}

fn write_drag_file(
    dir: &Path,
    stem: &str,
    id: ClipId,
    ext: &str,
    bytes: &[u8],
) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let digest = hash_bytes(bytes);
    let b = digest.as_bytes();
    let name = format!(
        "{stem}-{}-{:02x}{:02x}{:02x}{:02x}.{ext}",
        id.0, b[0], b[1], b[2], b[3]
    );
    let path = dir.join(&name);
    if !path.exists() {
        let tmp = dir.join(format!("{name}.tmp"));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        if let Err(err) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            if !path.exists() {
                return Err(err.to_string());
            }
        }
    }
    Ok(path.to_string_lossy().into_owned())
}

fn build_drag_payload(
    store: &ClipStore,
    clips: &[(ClipId, String)],
    files_only: bool,
    separator: &str,
    drag_dir: &Path,
) -> Result<DragPayload, String> {
    let mut paths: Vec<String> = Vec::new();
    let mut text_parts: Vec<String> = Vec::new();

    for (id, preview) in clips {
        let stem = sanitize_drag_stem(preview);
        if let Ok(hdrop) = store.read_format_bytes(*id, &FormatId::new(FormatId::HDROP)) {
            for p in parse_hdrop_paths(&hdrop) {
                if Path::new(&p).exists() {
                    paths.push(p);
                }
            }
            continue;
        }
        let png_opt = store
            .read_format_bytes(*id, &FormatId::new(FormatId::PNG))
            .ok()
            .or_else(|| {
                store
                    .read_format_bytes(*id, &FormatId::new(FormatId::DIB))
                    .ok()
                    .and_then(|d| encode_dib_to_png(&d))
            });
        if let Some(png) = png_opt {
            paths.push(write_drag_file(drag_dir, &stem, *id, "png", &png)?);
            continue;
        }
        if let Ok(raw) = store.read_format_bytes(*id, &FormatId::new(FormatId::UNICODE_TEXT))
            && let Some(text) = diptych_capture::decode_utf16_le_text(&raw)
        {
            paths.push(write_drag_file(
                drag_dir,
                &stem,
                *id,
                "txt",
                text.as_bytes(),
            )?);
            text_parts.push(text);
            continue;
        }
        if let Ok(html) = store.read_format_bytes(*id, &FormatId::new(FormatId::HTML)) {
            paths.push(write_drag_file(drag_dir, &stem, *id, "html", &html)?);
            continue;
        }
        if let Ok(rtf) = store.read_format_bytes(*id, &FormatId::new(FormatId::RTF)) {
            paths.push(write_drag_file(drag_dir, &stem, *id, "rtf", &rtf)?);
        }
    }

    let file_count = paths.len();
    let mut formats: Vec<(FormatId, Vec<u8>)> = Vec::new();
    let hdrop_bytes = build_hdrop_bytes(&paths);
    if !hdrop_bytes.is_empty() {
        // Place CF_HDROP first so browsers and upload drop targets pick files over raw text.
        formats.push((FormatId::new(FormatId::HDROP), hdrop_bytes));
    }

    if !files_only {
        if clips.len() == 1 {
            if let Ok(native) = load_paste_payload(store, clips[0].0, false, None) {
                for (fmt, bytes) in native {
                    if fmt.as_str() != FormatId::HDROP {
                        formats.push((fmt, bytes));
                    }
                }
            }
        } else if !text_parts.is_empty() {
            let joined = text_parts.join(separator);
            let mut wide: Vec<u8> = joined.encode_utf16().flat_map(u16::to_le_bytes).collect();
            wide.extend_from_slice(&[0, 0]);
            formats.push((FormatId::new(FormatId::UNICODE_TEXT), wide));
        }
    }

    if formats.is_empty() {
        return Err("Dragged file(s) no longer exist on disk.".to_string());
    }

    Ok(DragPayload {
        formats,
        file_count,
        clip_count: clips.len(),
    })
}

fn restore_database_in_place(
    store_slot: &mut ClipStore,
    db_path: &Path,
    options: StoreOptions,
    src_path: &Path,
) -> Result<(usize, String), String> {
    if !src_path.is_file() {
        return Err("Selected backup file does not exist.".to_string());
    }
    if let (Ok(a), Ok(b)) = (std::fs::canonicalize(src_path), std::fs::canonicalize(db_path))
        && a == b
    {
        return Err("Selected file is already the active database.".to_string());
    }
    let clip_count =
        ClipStore::validate_backup_file(src_path).map_err(|e| format!("Invalid backup DB: {e}"))?;
    let backup_dir = db_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups");
    let safety = store_slot
        .backup_database(&backup_dir, now_unix_ms() / 1000)
        .map_err(|e| format!("Failed pre-restore backup: {e}"))?;

    let temp_target = db_path.with_extension("restore-stage.db");
    std::fs::copy(src_path, &temp_target).map_err(|e| e.to_string())?;
    let dummy_dir = std::env::temp_dir().join("diptych-restore-tmp");
    let dummy_path = dummy_dir.join("switching.db");
    let dummy_opts = StoreOptions {
        external_blob_threshold_bytes: options.external_blob_threshold_bytes,
        zstd_threshold_bytes: options.zstd_threshold_bytes,
        enable_mmap: false,
    };
    let dummy = ClipStore::open(&dummy_path, dummy_opts.clone()).map_err(|e| e.to_string())?;
    // Replaces the active handle so Windows releases locks on `db_path`, `-wal`, and `-shm`.
    *store_slot = dummy;

    let wal = db_path.with_file_name(format!(
        "{}-wal",
        db_path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let shm = db_path.with_file_name(format!(
        "{}-shm",
        db_path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let _ = std::fs::remove_file(&wal);
    let _ = std::fs::remove_file(&shm);

    if let Err(err) = std::fs::rename(&temp_target, db_path) {
        let _ = std::fs::remove_file(&temp_target);
        if let Ok(restored) = ClipStore::open(db_path, dummy_opts.clone()) {
            *store_slot = restored;
        }
        let _ = std::fs::remove_dir_all(&dummy_dir);
        return Err(format!("Could not replace database: {err}"));
    }

    match ClipStore::open(
        db_path,
        StoreOptions {
            external_blob_threshold_bytes: options.external_blob_threshold_bytes,
            zstd_threshold_bytes: options.zstd_threshold_bytes,
            enable_mmap: options.enable_mmap,
        },
    ) {
        Ok(reopened) => {
            *store_slot = reopened;
            let _ = std::fs::remove_dir_all(&dummy_dir);
            let name = src_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("backup.db")
                .to_string();
            Ok((clip_count, name))
        }
        Err(err) => {
            let _ = std::fs::copy(&safety, db_path);
            if let Ok(rolled_back) = ClipStore::open(db_path, dummy_opts) {
                *store_slot = rolled_back;
            }
            let _ = std::fs::remove_dir_all(&dummy_dir);
            Err(format!("Restored DB failed to open (rolled back): {err}"))
        }
    }
}

fn prepare_special_paste(
    store: &mut ClipStore,
    ids: &[ClipId],
    mode: SpecialPasteMode,
    update_order: bool,
) -> Result<Vec<(FormatId, Vec<u8>)>, String> {
    let encode_wide = |text: &str| -> Vec<u8> {
        let mut wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        wide.extend_from_slice(&[0, 0]);
        wide
    };
    let read_png = |id: ClipId| -> Option<Vec<u8>> {
        store
            .read_format_bytes(id, &FormatId::new(FormatId::PNG))
            .ok()
            .or_else(|| {
                store
                    .read_format_bytes(id, &FormatId::new(FormatId::DIB))
                    .ok()
                    .and_then(|d| encode_dib_to_png(&d))
            })
    };

    let out = match mode {
        SpecialPasteMode::HtmlAsPlainText => {
            let id = *ids.first().ok_or("No clip selected.")?;
            let plain = store
                .read_format_bytes(id, &FormatId::new(FormatId::HTML))
                .ok()
                .map(|b| html_to_plain_text(&String::from_utf8_lossy(&b)))
                .or_else(|| {
                    store
                        .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                        .ok()
                        .and_then(|b| diptych_capture::decode_utf16_le_text(&b))
                        .map(|t| html_to_plain_text(&t))
                })
                .filter(|s| !s.is_empty())
                .ok_or("Selected clip contains no HTML or text.")?;
            vec![(FormatId::new(FormatId::UNICODE_TEXT), encode_wide(&plain))]
        }
        SpecialPasteMode::ImageAsHtmlImg => {
            let id = *ids.first().ok_or("No clip selected.")?;
            let png = read_png(id).ok_or("Selected clip is not an image.")?;
            let tag = png_to_html_img_tag(&png);
            vec![(FormatId::new(FormatId::UNICODE_TEXT), encode_wide(&tag))]
        }
        SpecialPasteMode::StitchHorizontal | SpecialPasteMode::StitchVertical => {
            let horizontal = matches!(mode, SpecialPasteMode::StitchHorizontal);
            let mut pngs = Vec::with_capacity(ids.len());
            for id in ids {
                if let Some(png) = read_png(*id) {
                    pngs.push(png);
                }
            }
            if pngs.len() < 2 {
                return Err("Select at least 2 image clips to stitch.".to_string());
            }
            let stitched = stitch_pngs(&pngs, horizontal)
                .ok_or("Could not stitch selected images (unsupported format or too large).")?;
            let mut formats = vec![(FormatId::new(FormatId::PNG), stitched.clone())];
            if let Some(dib) = synthesize_dib_from_png(&stitched) {
                formats.push((FormatId::new(FormatId::DIB), dib));
            }
            formats
        }
    };

    if update_order {
        let now = now_unix_ms();
        for id in ids {
            let _ = store.touch_last_used(*id, now);
        }
    }
    Ok(out)
}

fn export_clip_to_downloads(store: &ClipStore, id: ClipId) -> Result<String, String> {
    let dir = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Downloads");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    if let Ok(png) = store.read_format_bytes(id, &FormatId::new(FormatId::PNG)) {
        let name = format!("diptych-clip-{}.png", id.0);
        std::fs::write(dir.join(&name), png).map_err(|e| e.to_string())?;
        return Ok(format!("Saved {name} to Downloads"));
    }
    if let Ok(raw) = store.read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
        && let Some(text) = diptych_capture::decode_utf16_le_text(&raw)
    {
        let name = format!("diptych-clip-{}.txt", id.0);
        std::fs::write(dir.join(&name), text).map_err(|e| e.to_string())?;
        return Ok(format!("Saved {name} to Downloads"));
    }
    Err("Only PNG image and text clips can be exported.".to_string())
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[0..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

#[must_use]
pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_drag_file_stems() {
        assert_eq!(sanitize_drag_stem("hello world.txt"), "hello-world-txt");
        assert_eq!(sanitize_drag_stem("1920 × 1080 PNG"), "clip");
        assert_eq!(sanitize_drag_stem("CF_DIB"), "clip");
        assert_eq!(sanitize_drag_stem("   /\\:*?\"<>|   "), "clip");
        let long = "a".repeat(80);
        assert_eq!(sanitize_drag_stem(&long).len(), 40);
    }

    #[test]
    fn writes_immutable_content_addressed_drag_file() {
        let dir = std::env::temp_dir().join(format!("diptych-drag-test-{}", now_unix_ms()));
        let first = write_drag_file(&dir, "note", ClipId(7), "txt", b"hello").unwrap();
        let second = write_drag_file(&dir, "note", ClipId(7), "txt", b"hello").unwrap();
        let edited = write_drag_file(&dir, "note", ClipId(7), "txt", b"hello v2").unwrap();
        assert_eq!(first, second);
        assert_ne!(first, edited);
        assert_eq!(std::fs::read(&first).unwrap(), b"hello");
        assert_eq!(std::fs::read(&edited).unwrap(), b"hello v2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
