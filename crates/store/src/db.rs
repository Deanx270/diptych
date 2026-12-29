use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use diptych_core::{
    BlobId, ClipId, ClipKind, ClipSummary, ContentHash, FormatId, GroupId, RetentionCandidate,
    RetentionPlan, RetentionPolicy, StoredCodec, chunk_ids, hash_bytes, hash_canonical_formats,
    make_preview, plan_retention,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, ToSql, params, params_from_iter};

use crate::blob_store::{BlobStore, SweepReport, decode_payload, encode_if_smaller};
use crate::error::StoreError;
use crate::schema::{configure_connection, configure_reader, init_schema};

const DELETE_CHUNK_SIZE: usize = 500;
const MAX_FTS_TEXT_BYTES: usize = 256 * 1024;
const PREVIEW_MAX_CHARS: usize = 500;

#[derive(Debug, Clone)]
pub struct StoreOptions {
    pub external_blob_threshold_bytes: u64,
    pub zstd_threshold_bytes: u64,
    /// Enable SQLite `mmap_size` only when the database resides on a local fixed drive.
    pub enable_mmap: bool,
}

impl Default for StoreOptions {
    fn default() -> Self {
        Self {
            external_blob_threshold_bytes: 256 * 1024,
            zstd_threshold_bytes: 4 * 1024,
            enable_mmap: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct NewFormat {
    pub format: FormatId,
    pub raw_bytes: Vec<u8>,
    pub allow_zstd: bool,
}

#[derive(Debug, Clone)]
pub struct NewClip {
    pub created_at_ms: i64,
    pub last_used_at_ms: i64,
    pub preview: String,
    pub full_text: Option<String>,
    pub source_app: Option<String>,
    pub kind: ClipKind,
    pub pinned: bool,
    pub group_id: Option<GroupId>,
    pub formats: Vec<NewFormat>,
    pub thumbnail_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted(ClipId),
    Deduplicated(ClipId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFormatMeta {
    pub format: FormatId,
    pub stored_size_bytes: u64,
    pub codec: StoredCodec,
    pub external: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageSort {
    #[default]
    SizeDesc,
    LastUsedDesc,
    CreatedDesc,
}

#[derive(Debug, Clone, Default)]
pub struct StorageQuery {
    pub kind: Option<ClipKind>,
    pub min_size_bytes: Option<u64>,
    pub text_filter: Option<String>,
    pub created_after_ms: Option<i64>,
    pub created_before_ms: Option<i64>,
    pub sort: StorageSort,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSummary {
    pub clip_count: usize,
    pub pinned_count: usize,
    pub sqlite_bytes: u64,
    pub external_blob_count: usize,
    pub external_blob_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRecord {
    pub id: GroupId,
    pub name: String,
    pub parent: Option<GroupId>,
    pub sort: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteReport {
    pub deleted_clips: usize,
    pub deleted_inline_blobs: usize,
    pub pending_external_paths: Vec<String>,
}

#[derive(Debug)]
pub struct ClipStore {
    conn: Connection,
    db_path: PathBuf,
    blobs: BlobStore,
    options: StoreOptions,
}

impl ClipStore {
    pub fn open(db_path: impl AsRef<Path>, options: StoreOptions) -> Result<Self, StoreError> {
        let db_path = db_path.as_ref().to_path_buf();
        let data_dir = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(data_dir)?;

        let blobs = BlobStore::new(data_dir)?;
        let conn = Connection::open(&db_path)?;
        configure_connection(&conn, options.enable_mmap)?;
        init_schema(&conn)?;

        Ok(Self {
            conn,
            db_path,
            blobs,
            options,
        })
    }

    pub fn open_reader(db_path: impl AsRef<Path>, enable_mmap: bool) -> Result<Connection, StoreError> {
        let conn = Connection::open_with_flags(
            db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure_reader(&conn, enable_mmap)?;
        Ok(conn)
    }

    #[must_use]
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    #[must_use]
    pub fn blob_store(&self) -> &BlobStore {
        &self.blobs
    }

    pub fn insert_clip(&mut self, clip: NewClip) -> Result<InsertOutcome, StoreError> {
        if clip.formats.is_empty() {
            return Err(StoreError::InvalidData("clip has no formats".to_string()));
        }
        let staged = stage_clip_blobs(clip, &self.blobs, &self.options, true)?;
        let tx = self.conn.transaction()?;
        let outcome = insert_staged_in_tx(&tx, staged)?;
        tx.commit()?;
        Ok(outcome)
    }

    /// Inserts a batch of clips in one transaction with deferred per-blob `sync_data` for bulk imports.
    pub fn insert_clips_batch(&mut self, clips: Vec<NewClip>) -> Result<(usize, usize), StoreError> {
        let mut staged_all = Vec::with_capacity(clips.len());
        for clip in clips {
            if clip.formats.is_empty() {
                continue;
            }
            staged_all.push(stage_clip_blobs(clip, &self.blobs, &self.options, false)?);
        }
        let tx = self.conn.transaction()?;
        let mut inserted = 0usize;
        let mut deduplicated = 0usize;
        for staged in staged_all {
            match insert_staged_in_tx(&tx, staged)? {
                InsertOutcome::Inserted(_) => inserted += 1,
                InsertOutcome::Deduplicated(_) => deduplicated += 1,
            }
        }
        tx.commit()?;
        Ok((inserted, deduplicated))
    }

    pub fn list_summaries(&self, limit: usize) -> Result<Vec<ClipSummary>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, created_at, last_used_at, preview, source_app, kind,
                    total_size, raw_size, pinned, group_id, thumb_id
             FROM clips
             ORDER BY last_used_at DESC, id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], map_summary)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn query_storage(&self, query: &StorageQuery) -> Result<Vec<ClipSummary>, StoreError> {
        let mut sql = String::from(
            "SELECT id, created_at, last_used_at, preview, source_app, kind,
                    total_size, raw_size, pinned, group_id, thumb_id
             FROM clips WHERE 1=1",
        );
        let mut args: Vec<Box<dyn ToSql>> = Vec::new();

        if let Some(kind) = query.kind {
            sql.push_str(" AND kind = ?");
            args.push(Box::new(kind as i64));
        }
        if let Some(min_bytes) = query.min_size_bytes {
            sql.push_str(" AND total_size >= ?");
            args.push(Box::new(min_bytes as i64));
        }
        if let Some(raw_text) = query.text_filter.as_deref()
            && !raw_text.trim().is_empty()
        {
            let pattern = format!("%{}%", escape_like(raw_text.trim()));
            sql.push_str(
                " AND (preview LIKE ? ESCAPE '\\' OR COALESCE(source_app, '') LIKE ? ESCAPE '\\')",
            );
            args.push(Box::new(pattern.clone()));
            args.push(Box::new(pattern));
        }
        if let Some(after) = query.created_after_ms {
            sql.push_str(" AND created_at >= ?");
            args.push(Box::new(after));
        }
        if let Some(before) = query.created_before_ms {
            sql.push_str(" AND created_at <= ?");
            args.push(Box::new(before));
        }

        match query.sort {
            StorageSort::SizeDesc => sql.push_str(" ORDER BY total_size DESC, id DESC"),
            StorageSort::LastUsedDesc => sql.push_str(" ORDER BY last_used_at DESC, id DESC"),
            StorageSort::CreatedDesc => sql.push_str(" ORDER BY created_at DESC, id DESC"),
        }

        sql.push_str(" LIMIT ? OFFSET ?");
        args.push(Box::new(query.limit.max(1) as i64));
        args.push(Box::new(query.offset as i64));

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(args.iter().map(AsRef::as_ref)), map_summary)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn clip_formats_meta(&self, clip_id: ClipId) -> Result<Vec<StoredFormatMeta>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT cf.format, b.size, b.codec, b.path IS NOT NULL
             FROM clip_formats cf
             JOIN blobs b ON b.id = cf.blob_id
             WHERE cf.clip_id = ?1
             ORDER BY b.size DESC",
        )?;
        let rows = stmt.query_map([clip_id.0], |row| {
            let fmt: String = row.get(0)?;
            let size: i64 = row.get(1)?;
            let codec_raw: i64 = row.get(2)?;
            let external: bool = row.get(3)?;
            Ok(StoredFormatMeta {
                format: FormatId::new(fmt),
                stored_size_bytes: size.max(0) as u64,
                codec: StoredCodec::from_i64(codec_raw).unwrap_or(StoredCodec::Raw),
                external,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn read_format_bytes(
        &self,
        clip_id: ClipId,
        format: &FormatId,
    ) -> Result<Vec<u8>, StoreError> {
        let row: Option<(i64, Option<Vec<u8>>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT b.codec, b.data, b.path
                 FROM clip_formats cf
                 JOIN blobs b ON b.id = cf.blob_id
                 WHERE cf.clip_id = ?1 AND cf.format = ?2",
                params![clip_id.0, format.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let (codec_raw, data, path) =
            row.ok_or_else(|| StoreError::FormatNotFound(format.to_string()))?;
        let codec = StoredCodec::from_i64(codec_raw).unwrap_or(StoredCodec::Raw);
        let raw_stored = match (data, path) {
            (Some(bytes), _) => bytes,
            (None, Some(rel_path)) => self.blobs.read_bytes(&rel_path)?,
            (None, None) => {
                return Err(StoreError::InvalidData(format!(
                    "blob missing both inline data and path for clip {}",
                    clip_id.0
                )));
            }
        };
        decode_payload(&raw_stored, codec)
    }

    pub fn read_thumbnail(&self, clip_id: ClipId) -> Result<Option<Vec<u8>>, StoreError> {
        let row: Option<(i64, Option<Vec<u8>>, Option<String>)> = self
            .conn
            .query_row(
                "SELECT b.codec, b.data, b.path
                 FROM clips c
                 JOIN blobs b ON b.id = c.thumb_id
                 WHERE c.id = ?1",
                [clip_id.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((codec_raw, data, path)) = row else {
            return Ok(None);
        };
        let codec = StoredCodec::from_i64(codec_raw).unwrap_or(StoredCodec::Raw);
        let bytes = match (data, path) {
            (Some(b), _) => b,
            (None, Some(p)) => self.blobs.read_bytes(&p)?,
            (None, None) => return Ok(None),
        };
        Ok(Some(decode_payload(&bytes, codec)?))
    }

    pub fn set_thumbnail(&mut self, clip_id: ClipId, png_bytes: &[u8]) -> Result<BlobId, StoreError> {
        let hash = hash_bytes(png_bytes);
        let size = png_bytes.len() as u64;
        let ext_path = if size > self.options.external_blob_threshold_bytes {
            Some(self.blobs.write_bytes(hash, png_bytes, StoredCodec::Raw)?)
        } else {
            None
        };
        let tx = self.conn.transaction()?;
        let blob_id = upsert_blob(
            &tx,
            hash,
            size,
            StoredCodec::Raw,
            ext_path.as_deref(),
            if ext_path.is_none() {
                Some(png_bytes)
            } else {
                None
            },
        )?;
        let updated = tx.execute(
            "UPDATE clips SET thumb_id = ?1 WHERE id = ?2",
            params![blob_id, clip_id.0],
        )?;
        if updated == 0 {
            return Err(StoreError::ClipNotFound(clip_id.0));
        }
        tx.commit()?;
        Ok(BlobId(blob_id))
    }

    pub fn update_preview(&mut self, clip_id: ClipId, new_preview: &str) -> Result<String, StoreError> {
        let preview = make_preview(new_preview, PREVIEW_MAX_CHARS);
        let tx = self.conn.transaction()?;
        let old_preview: Option<String> = tx
            .query_row("SELECT preview FROM clips WHERE id = ?1", [clip_id.0], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(old) = old_preview else {
            return Err(StoreError::ClipNotFound(clip_id.0));
        };
        tx.execute(
            "INSERT INTO clips_fts(clips_fts, rowid, preview) VALUES('delete', ?1, ?2)",
            params![clip_id.0, old],
        )?;
        tx.execute(
            "UPDATE clips SET preview = ?1 WHERE id = ?2",
            params![preview, clip_id.0],
        )?;
        tx.execute(
            "INSERT INTO clips_fts(rowid, preview) VALUES(?1, ?2)",
            params![clip_id.0, preview],
        )?;
        tx.commit()?;
        Ok(preview)
    }

    pub fn set_pinned(&mut self, clip_id: ClipId, pinned: bool) -> Result<bool, StoreError> {
        let updated = self.conn.execute(
            "UPDATE clips SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), clip_id.0],
        )?;
        Ok(updated > 0)
    }

    /// Deletes unpinned, ungrouped clips that were never pasted or re-copied after creation.
    pub fn delete_unused_clips(&mut self) -> Result<DeleteReport, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id FROM clips WHERE pinned = 0 AND group_id IS NULL AND last_used_at <= created_at",
        )?;
        let ids: Vec<ClipId> = stmt
            .query_map([], |r| Ok(ClipId(r.get(0)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        self.delete_clips_batch(&ids)
    }

    pub fn touch_last_used(
        &mut self,
        clip_id: ClipId,
        last_used_at_ms: i64,
    ) -> Result<bool, StoreError> {
        let updated = self.conn.execute(
            "UPDATE clips SET last_used_at = ?1 WHERE id = ?2",
            params![last_used_at_ms, clip_id.0],
        )?;
        Ok(updated > 0)
    }

    pub fn set_clip_pinned(&mut self, clip_id: ClipId, pinned: bool) -> Result<bool, StoreError> {
        let updated = self.conn.execute(
            "UPDATE clips SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), clip_id.0],
        )?;
        Ok(updated > 0)
    }

    pub fn set_clip_group(
        &mut self,
        clip_id: ClipId,
        group_id: Option<GroupId>,
    ) -> Result<bool, StoreError> {
        let updated = self.conn.execute(
            "UPDATE clips SET group_id = ?1 WHERE id = ?2",
            params![group_id.map(|g| g.0), clip_id.0],
        )?;
        Ok(updated > 0)
    }

    pub fn update_clip_text(
        &mut self,
        clip_id: ClipId,
        new_text: &str,
    ) -> Result<ClipSummary, StoreError> {
        let mut raw_utf16: Vec<u8> = new_text
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        raw_utf16.extend_from_slice(&[0, 0]);
        let raw_len = raw_utf16.len() as u64;
        let allow_zstd = raw_len >= self.options.zstd_threshold_bytes;
        let (stored_bytes, codec) = if allow_zstd {
            encode_if_smaller(&raw_utf16)
        } else {
            (raw_utf16.clone(), StoredCodec::Raw)
        };
        let blob_hash = hash_bytes(&stored_bytes);
        let stored_len = stored_bytes.len() as u64;
        let ext_path = if stored_len > self.options.external_blob_threshold_bytes {
            Some(self.blobs.write_bytes(blob_hash, &stored_bytes, codec)?)
        } else {
            None
        };
        let preview = make_preview(new_text, PREVIEW_MAX_CHARS);
        let fts_text = truncate_utf8(new_text, MAX_FTS_TEXT_BYTES).to_string();

        let tx = self.conn.transaction()?;
        let old_preview: Option<String> = tx
            .query_row("SELECT preview FROM clips WHERE id = ?1", [clip_id.0], |r| r.get(0))
            .optional()?;
        let Some(old_preview) = old_preview else {
            return Err(StoreError::InvalidData(format!("clip {} not found", clip_id.0)));
        };

        let existing_blob: Option<i64> = tx
            .query_row("SELECT id FROM blobs WHERE hash = ?1", [blob_hash.as_bytes().as_slice()], |r| r.get(0))
            .optional()?;
        let blob_id = match existing_blob {
            Some(id) => id,
            None => {
                let inline = if ext_path.is_none() {
                    Some(stored_bytes.as_slice())
                } else {
                    None
                };
                tx.execute(
                    "INSERT INTO blobs (hash, size, codec, data, path) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        blob_hash.as_bytes().as_slice(),
                        stored_len as i64,
                        codec as i64,
                        inline,
                        ext_path.as_deref()
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };

        tx.execute(
            "INSERT INTO clip_formats (clip_id, format, blob_id) VALUES (?1, ?2, ?3)
             ON CONFLICT(clip_id, format) DO UPDATE SET blob_id = excluded.blob_id",
            params![clip_id.0, FormatId::UNICODE_TEXT, blob_id],
        )?;

        let (total_size, raw_size): (i64, i64) = tx.query_row(
            "SELECT COALESCE(SUM(b.size), 0), COALESCE(SUM(b.size), 0)
             FROM clip_formats cf JOIN blobs b ON b.id = cf.blob_id WHERE cf.clip_id = ?1",
            [clip_id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let updated_raw = raw_size.max(raw_len as i64);
        tx.execute(
            "UPDATE clips SET preview = ?1, total_size = ?2, raw_size = ?3 WHERE id = ?4",
            params![preview, total_size, updated_raw, clip_id.0],
        )?;
        tx.execute(
            "INSERT INTO clips_fts(clips_fts, rowid, preview) VALUES('delete', ?1, ?2)",
            params![clip_id.0, old_preview],
        )?;
        tx.execute(
            "INSERT INTO clips_fts(rowid, preview) VALUES(?1, ?2)",
            params![clip_id.0, preview],
        )?;
        tx.execute("DELETE FROM clips_text_fts WHERE rowid = ?1", [clip_id.0])?;
        if !fts_text.is_empty() {
            tx.execute(
                "INSERT INTO clips_text_fts(rowid, full_text) VALUES(?1, ?2)",
                params![clip_id.0, fts_text],
            )?;
        }

        let summary = tx.query_row(
            "SELECT id, created_at, last_used_at, preview, source_app, kind,
                    total_size, raw_size, pinned, group_id, thumb_id
             FROM clips WHERE id = ?1",
            [clip_id.0],
            map_summary,
        )?;
        tx.commit()?;
        Ok(summary)
    }

    pub fn list_groups(&self) -> Result<Vec<GroupRecord>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, name, parent, sort FROM groups ORDER BY sort ASC, name ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let parent: Option<i64> = r.get(2)?;
            Ok(GroupRecord {
                id: GroupId(r.get(0)?),
                name: r.get(1)?,
                parent: parent.map(GroupId),
                sort: r.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn create_group(
        &mut self,
        name: &str,
        parent: Option<GroupId>,
    ) -> Result<GroupRecord, StoreError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StoreError::InvalidData("group name cannot be empty".to_string()));
        }
        let next_sort: i64 = self
            .conn
            .query_row("SELECT COALESCE(MAX(sort), 0) + 1 FROM groups", [], |r| r.get(0))?;
        self.conn.execute(
            "INSERT INTO groups (name, parent, sort) VALUES (?1, ?2, ?3)",
            params![trimmed, parent.map(|p| p.0), next_sort],
        )?;
        Ok(GroupRecord {
            id: GroupId(self.conn.last_insert_rowid()),
            name: trimmed.to_string(),
            parent,
            sort: next_sort,
        })
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<bool, StoreError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StoreError::InvalidData("group name cannot be empty".to_string()));
        }
        let updated = self.conn.execute(
            "UPDATE groups SET name = ?1 WHERE id = ?2",
            params![trimmed, id.0],
        )?;
        Ok(updated > 0)
    }

    pub fn delete_group(&mut self, id: GroupId) -> Result<bool, StoreError> {
        let tx = self.conn.transaction()?;
        let parent: Option<Option<i64>> = tx
            .query_row("SELECT parent FROM groups WHERE id = ?1", [id.0], |r| r.get(0))
            .optional()?;
        let Some(parent) = parent else {
            return Ok(false);
        };
        tx.execute("UPDATE clips SET group_id = NULL WHERE group_id = ?1", [id.0])?;
        tx.execute(
            "UPDATE groups SET parent = ?1 WHERE parent = ?2",
            params![parent, id.0],
        )?;
        tx.execute("DELETE FROM groups WHERE id = ?1", [id.0])?;
        tx.commit()?;
        Ok(true)
    }

    pub fn search_full_text(&self, query: &str, limit: usize) -> Result<Vec<ClipId>, StoreError> {
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        // FTS5 trigram tokenizer only matches substrings of 3+ characters.
        if trimmed.chars().count() < 3 {
            let pattern = format!("%{}%", escape_like(trimmed));
            let mut stmt = self.conn.prepare_cached(
                "SELECT c.id
                 FROM clips_text_fts t
                 JOIN clips c ON c.id = t.rowid
                 WHERE t.full_text LIKE ?1 ESCAPE '\\'
                 ORDER BY c.last_used_at DESC, c.id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, limit as i64], |r| Ok(ClipId(r.get(0)?)))?;
            return rows.collect::<Result<Vec<_>, _>>().map_err(Into::into);
        }

        let quoted = format!("\"{}\"", trimmed.replace('"', "\"\""));
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.id
             FROM clips_text_fts t
             JOIN clips c ON c.id = t.rowid
             WHERE clips_text_fts MATCH ?1
             ORDER BY c.last_used_at DESC, c.id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![quoted, limit as i64], |r| Ok(ClipId(r.get(0)?)))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Deletes clips in bounded chunks inside one transaction and removes orphaned blob rows.
    ///
    /// External blob file paths are returned for async removal after any grace window, or can be
    /// reclaimed via [`Self::sweep_orphans`].
    pub fn delete_clips_batch(&mut self, ids: &[ClipId]) -> Result<DeleteReport, StoreError> {
        if ids.is_empty() {
            return Ok(DeleteReport {
                deleted_clips: 0,
                deleted_inline_blobs: 0,
                pending_external_paths: Vec::new(),
            });
        }

        let tx = self.conn.transaction()?;
        let mut deleted_clips = 0usize;

        for chunk in chunk_ids(ids, DELETE_CHUNK_SIZE) {
            let placeholders = vec!["?"; chunk.len()].join(",");

            let fetch_sql = format!("SELECT id, preview FROM clips WHERE id IN ({placeholders})");
            let mut fetch_stmt = tx.prepare(&fetch_sql)?;
            let fts_rows: Vec<(i64, String)> = fetch_stmt
                .query_map(params_from_iter(chunk.iter().map(|id| id.0)), |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(fetch_stmt);

            for (rowid, preview) in fts_rows {
                tx.execute(
                    "INSERT INTO clips_fts(clips_fts, rowid, preview) VALUES('delete', ?1, ?2)",
                    params![rowid, preview],
                )?;
            }

            let fts_text_sql = format!("DELETE FROM clips_text_fts WHERE rowid IN ({placeholders})");
            tx.execute(&fts_text_sql, params_from_iter(chunk.iter().map(|id| id.0)))?;

            let del_sql = format!("DELETE FROM clips WHERE id IN ({placeholders})");
            deleted_clips += tx.execute(&del_sql, params_from_iter(chunk.iter().map(|id| id.0)))?;
        }

        let mut orphan_stmt = tx.prepare(
            "SELECT id, path FROM blobs
             WHERE id NOT IN (SELECT blob_id FROM clip_formats)
               AND id NOT IN (SELECT thumb_id FROM clips WHERE thumb_id IS NOT NULL)",
        )?;
        let orphans: Vec<(i64, Option<String>)> = orphan_stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(orphan_stmt);

        let mut deleted_inline_blobs = 0usize;
        let mut pending_external_paths = Vec::new();
        for (blob_id, path) in orphans {
            tx.execute("DELETE FROM blobs WHERE id = ?1", [blob_id])?;
            if let Some(rel) = path {
                pending_external_paths.push(rel);
            } else {
                deleted_inline_blobs += 1;
            }
        }

        tx.commit()?;
        Ok(DeleteReport {
            deleted_clips,
            deleted_inline_blobs,
            pending_external_paths,
        })
    }

    pub fn sweep_orphans(&self, stale_temp_age: Duration) -> Result<SweepReport, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM blobs WHERE path IS NOT NULL")?;
        let referenced: HashSet<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<HashSet<_>, _>>()?;
        self.blobs.sweep_unreferenced(&referenced, stale_temp_age)
    }

    pub fn run_retention(
        &mut self,
        policy: &RetentionPolicy,
        now_ms: i64,
    ) -> Result<(RetentionPlan, DeleteReport), StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, last_used_at, total_size, pinned, group_id IS NOT NULL FROM clips",
        )?;
        let candidates: Vec<RetentionCandidate> = stmt
            .query_map([], |r| {
                Ok(RetentionCandidate {
                    id: ClipId(r.get(0)?),
                    last_used_at_ms: r.get(1)?,
                    total_size_bytes: r.get::<_, i64>(2)?.max(0) as u64,
                    pinned: r.get::<_, i64>(3)? != 0,
                    has_group: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let plan = plan_retention(&candidates, policy, now_ms);
        let report = self.delete_clips_batch(&plan.evict_ids)?;
        if report.deleted_clips > 0 {
            self.conn.execute_batch("PRAGMA incremental_vacuum;")?;
        }
        Ok((plan, report))
    }

    pub fn storage_summary(&self) -> Result<StorageSummary, StoreError> {
        let (clip_count, pinned_count): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(pinned), 0) FROM clips",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (external_blob_count, external_blob_bytes): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM blobs WHERE path IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let sqlite_bytes = fs::metadata(&self.db_path).map(|m| m.len()).unwrap_or(0);

        Ok(StorageSummary {
            clip_count: clip_count.max(0) as usize,
            pinned_count: pinned_count.max(0) as usize,
            sqlite_bytes,
            external_blob_count: external_blob_count.max(0) as usize,
            external_blob_bytes: external_blob_bytes.max(0) as u64,
        })
    }

    pub fn checkpoint_and_vacuum(&self) -> Result<(), StoreError> {
        self.conn.execute_batch(
            "PRAGMA incremental_vacuum;
             PRAGMA wal_checkpoint(TRUNCATE);",
        )?;
        Ok(())
    }

    pub fn shrink_memory(&self) {
        let _ = self.conn.execute_batch("PRAGMA shrink_memory;");
    }

    /// Creates a live, WAL-safe snapshot of the SQLite database using `VACUUM INTO`.
    pub fn backup_database(&self, backup_dir: &Path, unix_secs: i64) -> Result<PathBuf, StoreError> {
        fs::create_dir_all(backup_dir)?;
        let dest = backup_dir.join(format!("diptych-backup-{unix_secs}.db"));
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        let escaped = dest.to_string_lossy().replace('\'', "''");
        self.conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))?;
        Ok(dest)
    }

    /// Verifies that `path` is a readable Diptych SQLite snapshot and returns its clip count.
    pub fn validate_backup_file(path: &Path) -> Result<usize, StoreError> {
        let conn = Self::open_reader(path, false)?;
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0))?;
        Ok(count.max(0) as usize)
    }
}

fn upsert_blob(
    tx: &rusqlite::Transaction<'_>,
    hash: ContentHash,
    size: u64,
    codec: StoredCodec,
    ext_path: Option<&str>,
    inline_data: Option<&[u8]>,
) -> Result<i64, StoreError> {
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM blobs WHERE hash = ?1",
            [hash.as_bytes()],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(id);
    }

    tx.execute(
        "INSERT INTO blobs (hash, size, codec, data, path) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![hash.as_bytes(), size as i64, codec as i64, inline_data, ext_path],
    )?;
    Ok(tx.last_insert_rowid())
}

fn map_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClipSummary> {
    let kind_raw: i64 = row.get(5)?;
    let group_id: Option<i64> = row.get(9)?;
    let thumb_id: Option<i64> = row.get(10)?;
    Ok(ClipSummary {
        id: ClipId(row.get(0)?),
        created_at_ms: row.get(1)?,
        last_used_at_ms: row.get(2)?,
        preview: row.get(3)?,
        source_app: row.get(4)?,
        kind: ClipKind::from_i64(kind_raw).unwrap_or(ClipKind::Mixed),
        total_size_bytes: row.get::<_, i64>(6)?.max(0) as u64,
        raw_size_bytes: row.get::<_, i64>(7)?.max(0) as u64,
        pinned: row.get::<_, i64>(8)? != 0,
        group_id: group_id.map(GroupId),
        thumb_id: thumb_id.map(BlobId),
    })
}

fn truncate_utf8(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

type StagedFormat = (FormatId, ContentHash, u64, StoredCodec, Vec<u8>, Option<String>);
type StagedThumb = (ContentHash, u64, Vec<u8>, Option<String>);

struct StagedClip {
    clip: NewClip,
    clip_hash: ContentHash,
    raw_total: u64,
    stored_total: u64,
    preview: String,
    formats: Vec<StagedFormat>,
    thumb: Option<StagedThumb>,
}

fn stage_clip_blobs(
    clip: NewClip,
    blobs: &BlobStore,
    options: &StoreOptions,
    sync_blobs: bool,
) -> Result<StagedClip, StoreError> {
    let mut format_digests = Vec::with_capacity(clip.formats.len());
    let mut raw_total = 0u64;
    for fmt in &clip.formats {
        let digest = hash_bytes(&fmt.raw_bytes);
        raw_total = raw_total.saturating_add(fmt.raw_bytes.len() as u64);
        format_digests.push((fmt.format.clone(), digest));
    }
    let clip_hash = hash_canonical_formats(&format_digests);

    let mut staged_blobs = Vec::with_capacity(clip.formats.len());
    let mut stored_total = 0u64;
    for (fmt, (_, raw_hash)) in clip.formats.iter().zip(format_digests.iter()) {
        let (payload, codec) =
            if fmt.allow_zstd && fmt.raw_bytes.len() as u64 >= options.zstd_threshold_bytes {
                encode_if_smaller(&fmt.raw_bytes)
            } else {
                (fmt.raw_bytes.clone(), StoredCodec::Raw)
            };
        let stored_size = payload.len() as u64;
        stored_total = stored_total.saturating_add(stored_size);

        let ext_path = if stored_size > options.external_blob_threshold_bytes {
            Some(blobs.write_bytes_with_sync(*raw_hash, &payload, codec, sync_blobs)?)
        } else {
            None
        };

        staged_blobs.push((fmt.format.clone(), *raw_hash, stored_size, codec, payload, ext_path));
    }

    let thumb = match clip.thumbnail_bytes.as_deref() {
        Some(bytes) if !bytes.is_empty() => {
            let hash = hash_bytes(bytes);
            let size = bytes.len() as u64;
            let ext = if size > options.external_blob_threshold_bytes {
                Some(blobs.write_bytes_with_sync(hash, bytes, StoredCodec::Raw, sync_blobs)?)
            } else {
                None
            };
            Some((hash, size, bytes.to_vec(), ext))
        }
        _ => None,
    };

    let preview = make_preview(&clip.preview, PREVIEW_MAX_CHARS);
    Ok(StagedClip {
        clip,
        clip_hash,
        raw_total,
        stored_total,
        preview,
        formats: staged_blobs,
        thumb,
    })
}

fn insert_staged_in_tx(
    tx: &rusqlite::Transaction<'_>,
    staged: StagedClip,
) -> Result<InsertOutcome, StoreError> {
    let existing_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM clips WHERE hash = ?1",
            [staged.clip_hash.as_bytes()],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing_id {
        tx.execute(
            "UPDATE clips SET last_used_at = MAX(last_used_at, ?1) WHERE id = ?2",
            params![staged.clip.last_used_at_ms, id],
        )?;
        return Ok(InsertOutcome::Deduplicated(ClipId(id)));
    }

    let thumb_id: Option<i64> = if let Some((hash, size, bytes, ext)) = staged.thumb {
        Some(upsert_blob(
            tx,
            hash,
            size,
            StoredCodec::Raw,
            ext.as_deref(),
            if ext.is_none() { Some(&bytes) } else { None },
        )?)
    } else {
        None
    };

    tx.execute(
        "INSERT INTO clips (
            created_at, last_used_at, preview, source_app, kind,
            total_size, raw_size, hash, pinned, group_id, thumb_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            staged.clip.created_at_ms,
            staged.clip.last_used_at_ms,
            staged.preview,
            staged.clip.source_app,
            staged.clip.kind as i64,
            staged.stored_total as i64,
            staged.raw_total as i64,
            staged.clip_hash.as_bytes(),
            i64::from(staged.clip.pinned),
            staged.clip.group_id.map(|g| g.0),
            thumb_id,
        ],
    )?;
    let clip_id = tx.last_insert_rowid();

    for (fmt, hash, size, codec, payload, ext_path) in staged.formats {
        let blob_id = upsert_blob(
            tx,
            hash,
            size,
            codec,
            ext_path.as_deref(),
            if ext_path.is_none() { Some(&payload) } else { None },
        )?;
        tx.execute(
            "INSERT INTO clip_formats (clip_id, format, blob_id) VALUES (?1, ?2, ?3)",
            params![clip_id, fmt.as_str(), blob_id],
        )?;
    }

    tx.execute(
        "INSERT INTO clips_fts (rowid, preview) VALUES (?1, ?2)",
        params![clip_id, staged.preview],
    )?;
    if let Some(full_text) = staged.clip.full_text.as_deref()
        && !full_text.is_empty()
    {
        let bounded = truncate_utf8(full_text, MAX_FTS_TEXT_BYTES);
        tx.execute(
            "INSERT INTO clips_text_fts (rowid, full_text) VALUES (?1, ?2)",
            params![clip_id, bounded],
        )?;
    }

    Ok(InsertOutcome::Inserted(ClipId(clip_id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_clip(text: &str, ts: i64, pinned: bool) -> NewClip {
        NewClip {
            created_at_ms: ts,
            last_used_at_ms: ts,
            preview: text.to_string(),
            full_text: Some(text.to_string()),
            source_app: Some("Code.exe".to_string()),
            kind: ClipKind::Text,
            pinned,
            group_id: None,
            formats: vec![NewFormat {
                format: FormatId::new(FormatId::UNICODE_TEXT),
                raw_bytes: text.as_bytes().to_vec(),
                allow_zstd: true,
            }],
            thumbnail_bytes: None,
        }
    }

    #[test]
    fn inserts_deduplicates_and_round_trips_inline_and_external_blobs() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("diptych.db");
        let mut store = ClipStore::open(
            &db,
            StoreOptions {
                external_blob_threshold_bytes: 128,
                zstd_threshold_bytes: 64,
                enable_mmap: false,
            },
        )
        .unwrap();

        let id1 = match store.insert_clip(text_clip("hello world", 100, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            InsertOutcome::Deduplicated(_) => panic!("expected insert"),
        };
        let dup = store.insert_clip(text_clip("hello world", 250, false)).unwrap();
        assert_eq!(dup, InsertOutcome::Deduplicated(id1));

        let big_payload = vec![0x42u8; 2_048];
        let id2 = match store
            .insert_clip(NewClip {
                created_at_ms: 200,
                last_used_at_ms: 200,
                preview: "big png".to_string(),
                full_text: None,
                source_app: Some("SnippingTool.exe".to_string()),
                kind: ClipKind::Image,
                pinned: false,
                group_id: None,
                formats: vec![NewFormat {
                    format: FormatId::new(FormatId::PNG),
                    raw_bytes: big_payload.clone(),
                    allow_zstd: false,
                }],
                thumbnail_bytes: Some(b"thumb".to_vec()),
            })
            .unwrap()
        {
            InsertOutcome::Inserted(id) => id,
            InsertOutcome::Deduplicated(_) => panic!("expected insert"),
        };

        let meta = store.clip_formats_meta(id2).unwrap();
        assert_eq!(meta.len(), 1);
        assert!(meta[0].external);
        assert_eq!(
            store
                .read_format_bytes(id2, &FormatId::new(FormatId::PNG))
                .unwrap(),
            big_payload
        );
        assert_eq!(store.read_thumbnail(id2).unwrap().as_deref(), Some(b"thumb".as_slice()));

        let summary = store.storage_summary().unwrap();
        assert_eq!(summary.clip_count, 2);
        assert_eq!(summary.external_blob_count, 1);
        assert_eq!(summary.external_blob_bytes, 2_048);
    }

    #[test]
    fn compresses_large_text_losslessly_and_supports_trigram_fts() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(
            dir.path().join("diptych.db"),
            StoreOptions {
                external_blob_threshold_bytes: 256 * 1024,
                zstd_threshold_bytes: 128,
                enable_mmap: false,
            },
        )
        .unwrap();

        let long_text = format!(
            "{} error=err_code_42 localhost:3000\n",
            "header line\n".repeat(40)
        );
        let id = match store.insert_clip(text_clip(&long_text, 10, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            InsertOutcome::Deduplicated(_) => panic!("expected insert"),
        };

        let meta = store.clip_formats_meta(id).unwrap();
        assert_eq!(meta[0].codec, StoredCodec::Zstd);
        assert!(meta[0].stored_size_bytes < long_text.len() as u64);
        assert_eq!(
            store
                .read_format_bytes(id, &FormatId::new(FormatId::UNICODE_TEXT))
                .unwrap(),
            long_text.as_bytes()
        );

        assert_eq!(store.search_full_text("err_code_42", 10).unwrap(), vec![id]);
        assert_eq!(store.search_full_text(":3000", 10).unwrap(), vec![id]);
        assert_eq!(store.search_full_text("42", 10).unwrap(), vec![id]);
    }

    #[test]
    fn queries_storage_sorted_by_size_deletes_batch_and_sweeps_orphans() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(
            dir.path().join("diptych.db"),
            StoreOptions {
                external_blob_threshold_bytes: 64,
                zstd_threshold_bytes: 1024 * 1024,
                enable_mmap: false,
            },
        )
        .unwrap();

        let small_id = match store.insert_clip(text_clip("tiny", 1, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            _ => unreachable!(),
        };
        let big_id = match store
            .insert_clip(NewClip {
                created_at_ms: 2,
                last_used_at_ms: 2,
                preview: "large image".to_string(),
                full_text: None,
                source_app: None,
                kind: ClipKind::Image,
                pinned: false,
                group_id: None,
                formats: vec![NewFormat {
                    format: FormatId::new(FormatId::PNG),
                    raw_bytes: vec![9u8; 4_096],
                    allow_zstd: false,
                }],
                thumbnail_bytes: None,
            })
            .unwrap()
        {
            InsertOutcome::Inserted(id) => id,
            _ => unreachable!(),
        };

        let ranked = store
            .query_storage(&StorageQuery {
                sort: StorageSort::SizeDesc,
                limit: 10,
                ..StorageQuery::default()
            })
            .unwrap();
        assert_eq!(ranked[0].id, big_id);
        assert_eq!(ranked[1].id, small_id);

        let del = store.delete_clips_batch(&[big_id]).unwrap();
        assert_eq!(del.deleted_clips, 1);
        assert_eq!(del.pending_external_paths.len(), 1);
        assert!(store.blob_store().exists(&del.pending_external_paths[0]));

        let sweep = store.sweep_orphans(Duration::ZERO).unwrap();
        assert_eq!(sweep.deleted_files, 1);
        assert_eq!(sweep.reclaimed_bytes, 4_096);
        assert!(!store.blob_store().exists(&del.pending_external_paths[0]));
        assert_eq!(store.storage_summary().unwrap().clip_count, 1);
    }

    #[test]
    fn retention_evicts_oldest_unpinned_and_vacuums() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();

        let _pinned = store.insert_clip(text_clip("keep pinned", 1, true)).unwrap();
        let _old = store.insert_clip(text_clip("evict me", 2, false)).unwrap();
        let _new = store.insert_clip(text_clip("keep newest", 3, false)).unwrap();

        let policy = RetentionPolicy {
            max_total_bytes: None,
            max_clips: Some(2),
            max_age_ms: None,
            exempt_pinned: true,
            exempt_grouped: true,
        };
        let (plan, del) = store.run_retention(&policy, 10).unwrap();
        assert_eq!(plan.evict_ids.len(), 1);
        assert_eq!(del.deleted_clips, 1);
        assert_eq!(store.storage_summary().unwrap().clip_count, 2);
        store.checkpoint_and_vacuum().unwrap();
    }

    #[test]
    fn updates_thumbnail_and_preview_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        let id = match store.insert_clip(text_clip("CF_DIB", 10, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            _ => unreachable!(),
        };

        store.set_thumbnail(id, b"tiny-thumb").unwrap();
        assert_eq!(
            store.read_thumbnail(id).unwrap().as_deref(),
            Some(b"tiny-thumb".as_slice())
        );

        let updated = store.update_preview(id, "1280 × 720 PNG").unwrap();
        assert_eq!(updated, "1280 × 720 PNG");
        assert_eq!(store.list_summaries(1).unwrap()[0].preview, "1280 × 720 PNG");
    }

    #[test]
    fn manages_groups_and_pinned_without_losing_clips() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        let clip_id = match store.insert_clip(text_clip("snippet", 10, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            _ => unreachable!(),
        };

        let parent = store.create_group("Work", None).unwrap();
        let child = store.create_group("SQL", Some(parent.id)).unwrap();
        assert!(store.rename_group(child.id, "Queries").unwrap());
        assert!(store.set_clip_group(clip_id, Some(child.id)).unwrap());
        assert!(store.set_clip_pinned(clip_id, true).unwrap());

        let summary = &store.list_summaries(1).unwrap()[0];
        assert!(summary.pinned);
        assert_eq!(summary.group_id, Some(child.id));

        assert!(store.delete_group(parent.id).unwrap());
        let groups = store.list_groups().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Queries");
        assert_eq!(groups[0].parent, None);

        assert!(store.delete_group(child.id).unwrap());
        let summary_after = &store.list_summaries(1).unwrap()[0];
        assert_eq!(summary_after.group_id, None);
    }

    #[test]
    fn filters_storage_by_text_and_edits_clip_text_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        let id = match store.insert_clip(text_clip("hello world", 10, false)).unwrap() {
            InsertOutcome::Inserted(id) => id,
            _ => unreachable!(),
        };
        let _other = store.insert_clip(text_clip("unrelated", 20, false)).unwrap();

        let filtered = store
            .query_storage(&StorageQuery {
                text_filter: Some("world".to_string()),
                limit: 10,
                ..StorageQuery::default()
            })
            .unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, id);

        let updated = store.update_clip_text(id, "updated snippet text").unwrap();
        assert_eq!(updated.preview, "updated snippet text");
        let fts_hits = store.search_full_text("updated snippet", 10).unwrap();
        assert_eq!(fts_hits, vec![id]);
    }

    #[test]
    fn batch_insert_and_delete_unused_preserve_pinned_and_used_clips() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        let (ins, dup) = store
            .insert_clips_batch(vec![
                text_clip("unused", 10, false),
                text_clip("pinned unused", 10, true),
                text_clip("unused", 10, false),
                text_clip("used later", 10, false),
            ])
            .unwrap();
        assert_eq!((ins, dup), (3, 1));
        let used_id = store
            .list_summaries(10)
            .unwrap()
            .into_iter()
            .find(|s| s.preview == "used later")
            .unwrap()
            .id;
        store.touch_last_used(used_id, 50).unwrap();

        let del = store.delete_unused_clips().unwrap();
        assert_eq!(del.deleted_clips, 1);
        let remaining: Vec<String> = store
            .list_summaries(10)
            .unwrap()
            .into_iter()
            .map(|s| s.preview)
            .collect();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.contains(&"pinned unused".to_string()));
        assert!(remaining.contains(&"used later".to_string()));
    }

    #[test]
    fn backup_database_creates_readable_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipStore::open(dir.path().join("diptych.db"), StoreOptions::default()).unwrap();
        store.insert_clip(text_clip("backup me", 10, false)).unwrap();

        let backup = store.backup_database(&dir.path().join("backups"), 1_700_000_000).unwrap();
        assert!(backup.exists());
        let backup_store = ClipStore::open(&backup, StoreOptions::default()).unwrap();
        assert_eq!(backup_store.storage_summary().unwrap().clip_count, 1);
    }
}
