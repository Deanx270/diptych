use rusqlite::Connection;

use crate::error::StoreError;

pub const MMAP_BYTES: u64 = 268_435_456;

pub fn configure_connection(conn: &Connection, enable_mmap: bool) -> Result<(), StoreError> {
    let mmap_size = if enable_mmap { MMAP_BYTES } else { 0 };
    conn.execute_batch(&format!(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA cache_size = -16000;
         PRAGMA temp_store = MEMORY;
         PRAGMA auto_vacuum = INCREMENTAL;
         PRAGMA busy_timeout = 2000;
         PRAGMA mmap_size = {mmap_size};"
    ))?;
    Ok(())
}

pub fn configure_reader(conn: &Connection, enable_mmap: bool) -> Result<(), StoreError> {
    let mmap_size = if enable_mmap { MMAP_BYTES } else { 0 };
    conn.execute_batch(&format!(
        "PRAGMA foreign_keys = ON;
         PRAGMA cache_size = -16000;
         PRAGMA temp_store = MEMORY;
         PRAGMA busy_timeout = 2000;
         PRAGMA mmap_size = {mmap_size};"
    ))?;
    Ok(())
}

pub fn init_schema(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS groups (
            id     INTEGER PRIMARY KEY,
            name   TEXT NOT NULL,
            parent INTEGER REFERENCES groups(id),
            sort   INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS blobs (
            id    INTEGER PRIMARY KEY,
            hash  BLOB NOT NULL UNIQUE,
            size  INTEGER NOT NULL,
            codec INTEGER NOT NULL DEFAULT 0,
            data  BLOB,
            path  TEXT
        );

        CREATE TABLE IF NOT EXISTS clips (
            id           INTEGER PRIMARY KEY,
            created_at   INTEGER NOT NULL,
            last_used_at INTEGER NOT NULL,
            preview      TEXT NOT NULL,
            source_app   TEXT,
            kind         INTEGER NOT NULL,
            total_size   INTEGER NOT NULL,
            raw_size     INTEGER NOT NULL,
            hash         BLOB NOT NULL UNIQUE,
            pinned       INTEGER NOT NULL DEFAULT 0,
            group_id     INTEGER REFERENCES groups(id),
            thumb_id     INTEGER REFERENCES blobs(id)
        );

        CREATE INDEX IF NOT EXISTS clips_recent ON clips(last_used_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS clips_size   ON clips(total_size DESC, id DESC);
        CREATE INDEX IF NOT EXISTS clips_group  ON clips(group_id);

        CREATE TABLE IF NOT EXISTS clip_formats (
            clip_id INTEGER NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
            format  TEXT NOT NULL,
            blob_id INTEGER NOT NULL REFERENCES blobs(id),
            PRIMARY KEY (clip_id, format)
        );
        CREATE INDEX IF NOT EXISTS clip_formats_blob ON clip_formats(blob_id);

        CREATE VIRTUAL TABLE IF NOT EXISTS clips_fts USING fts5(
            preview,
            content='clips',
            content_rowid='id'
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS clips_text_fts USING fts5(
            full_text,
            tokenize='trigram'
        );",
    )?;
    Ok(())
}
