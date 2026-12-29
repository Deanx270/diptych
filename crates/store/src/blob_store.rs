use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use diptych_core::{ContentHash, StoredCodec};

use crate::error::StoreError;

const TMP_DIR_NAME: &str = ".tmp";
const ZSTD_LEVEL: i32 = 3;
const MAX_DECOMPRESSED_BYTES: usize = 256 * 1024 * 1024;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredExternalBlob {
    pub hash: ContentHash,
    pub rel_path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub deleted_files: usize,
    pub reclaimed_bytes: u64,
    pub deleted_temp_files: usize,
}

#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
}

impl BlobStore {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(root.join("blobs").join(TMP_DIR_NAME))?;
        Ok(Self { root })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn write_bytes(
        &self,
        hash: ContentHash,
        bytes: &[u8],
        codec: StoredCodec,
    ) -> Result<String, StoreError> {
        self.write_bytes_with_sync(hash, bytes, codec, true)
    }

    pub fn write_bytes_with_sync(
        &self,
        hash: ContentHash,
        bytes: &[u8],
        codec: StoredCodec,
        sync_file: bool,
    ) -> Result<String, StoreError> {
        let rel = external_rel_path(hash, codec);
        let dest = self.root.join(&rel);
        if dest.exists() {
            return Ok(rel);
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        let tmp = self.temp_path("bin");
        let write_result = (|| -> io::Result<()> {
            let mut file = File::create(&tmp)?;
            file.write_all(bytes)?;
            if sync_file {
                file.sync_data()?;
            }
            drop(file);
            commit_atomic(&tmp, &dest)
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        Ok(rel)
    }

    /// Streams arbitrary-sized payloads straight to disk while hashing via BLAKE3.
    pub fn write_stream<R: Read>(
        &self,
        mut reader: R,
        codec: StoredCodec,
    ) -> Result<StoredExternalBlob, StoreError> {
        let tmp = self.temp_path("stream");
        let mut hasher = blake3::Hasher::new();
        let mut size_bytes = 0u64;
        let mut buf = vec![0u8; 64 * 1024];

        let stream_result = (|| -> Result<(), StoreError> {
            let file = File::create(&tmp)?;
            match codec {
                StoredCodec::Raw => {
                    let mut out = file;
                    loop {
                        let read = reader.read(&mut buf)?;
                        if read == 0 {
                            break;
                        }
                        hasher.update(&buf[..read]);
                        out.write_all(&buf[..read])?;
                        size_bytes = size_bytes.saturating_add(read as u64);
                    }
                    out.sync_data()?;
                }
                StoredCodec::Zstd => {
                    let mut encoder = zstd::Encoder::new(file, ZSTD_LEVEL)?;
                    loop {
                        let read = reader.read(&mut buf)?;
                        if read == 0 {
                            break;
                        }
                        hasher.update(&buf[..read]);
                        encoder.write_all(&buf[..read])?;
                    }
                    let file = encoder.finish()?;
                    size_bytes = file.metadata()?.len();
                    file.sync_data()?;
                }
            }
            Ok(())
        })();

        if let Err(err) = stream_result {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }

        let hash = ContentHash(*hasher.finalize().as_bytes());
        let rel_path = external_rel_path(hash, codec);
        let dest = self.root.join(&rel_path);
        if dest.exists() {
            let _ = fs::remove_file(&tmp);
            return Ok(StoredExternalBlob {
                hash,
                rel_path,
                size_bytes: dest.metadata()?.len(),
            });
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Err(err) = commit_atomic(&tmp, &dest) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }

        Ok(StoredExternalBlob {
            hash,
            rel_path,
            size_bytes,
        })
    }

    pub fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, StoreError> {
        validate_blob_rel_path(rel_path)?;
        Ok(fs::read(self.full_path(rel_path))?)
    }

    pub fn remove(&self, rel_path: &str) -> Result<u64, StoreError> {
        validate_blob_rel_path(rel_path)?;
        let full = self.full_path(rel_path);
        match fs::metadata(&full) {
            Ok(meta) => {
                let len = meta.len();
                fs::remove_file(&full)?;
                Ok(len)
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(err) => Err(err.into()),
        }
    }

    #[must_use]
    pub fn exists(&self, rel_path: &str) -> bool {
        validate_blob_rel_path(rel_path).is_ok() && self.full_path(rel_path).exists()
    }

    #[must_use]
    pub fn full_path(&self, rel_path: &str) -> PathBuf {
        self.root.join(rel_path)
    }

    /// Removes external blob files not present in `referenced` and clears stale temp files.
    pub fn sweep_unreferenced(
        &self,
        referenced: &HashSet<String>,
        stale_temp_age: Duration,
    ) -> Result<SweepReport, StoreError> {
        let mut report = SweepReport::default();
        let blobs_dir = self.root.join("blobs");
        if !blobs_dir.exists() {
            return Ok(report);
        }

        let tmp_dir = blobs_dir.join(TMP_DIR_NAME);
        if tmp_dir.exists() {
            let cutoff = SystemTime::now().checked_sub(stale_temp_age);
            for entry in fs::read_dir(&tmp_dir)? {
                let entry = entry?;
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let stale = match (cutoff, entry.metadata().and_then(|m| m.modified())) {
                    (Some(limit), Ok(modified)) => modified <= limit,
                    _ => false,
                };
                if stale && fs::remove_file(&path).is_ok() {
                    report.deleted_temp_files += 1;
                }
            }
        }

        for level1 in fs::read_dir(&blobs_dir)? {
            let level1 = level1?;
            let path1 = level1.path();
            if !path1.is_dir() || level1.file_name() == TMP_DIR_NAME {
                continue;
            }
            for level2 in fs::read_dir(&path1)? {
                let level2 = level2?;
                let path2 = level2.path();
                if !path2.is_dir() {
                    continue;
                }
                for file in fs::read_dir(&path2)? {
                    let file = file?;
                    let file_path = file.path();
                    if !file_path.is_file() {
                        continue;
                    }
                    let rel = match file_path.strip_prefix(&self.root) {
                        Ok(r) => r.to_string_lossy().replace('\\', "/"),
                        Err(_) => continue,
                    };
                    if !referenced.contains(&rel) {
                        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
                        fs::remove_file(&file_path)?;
                        report.deleted_files += 1;
                        report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(size);
                    }
                }
                let _ = fs::remove_dir(&path2);
            }
            let _ = fs::remove_dir(&path1);
        }

        Ok(report)
    }

    fn temp_path(&self, tag: &str) -> PathBuf {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        self.root
            .join("blobs")
            .join(TMP_DIR_NAME)
            .join(format!("{}-{}-{seq}.tmp", std::process::id(), tag))
    }
}

/// Compresses with zstd only when the encoded result is strictly smaller than the input.
#[must_use]
pub fn encode_if_smaller(raw: &[u8]) -> (Vec<u8>, StoredCodec) {
    if let Ok(encoded) = zstd::bulk::compress(raw, ZSTD_LEVEL)
        && encoded.len() < raw.len()
    {
        return (encoded, StoredCodec::Zstd);
    }
    (raw.to_vec(), StoredCodec::Raw)
}

pub fn decode_payload(data: &[u8], codec: StoredCodec) -> Result<Vec<u8>, StoreError> {
    match codec {
        StoredCodec::Raw => Ok(data.to_vec()),
        StoredCodec::Zstd => {
            let decoder = zstd::Decoder::new(data)?;
            let mut out = Vec::new();
            decoder
                .take(MAX_DECOMPRESSED_BYTES as u64 + 1)
                .read_to_end(&mut out)?;
            if out.len() > MAX_DECOMPRESSED_BYTES {
                return Err(StoreError::InvalidData(
                    "decompressed payload exceeds safety limit".to_string(),
                ));
            }
            Ok(out)
        }
    }
}

fn validate_blob_rel_path(rel_path: &str) -> Result<(), StoreError> {
    if rel_path.contains('\\') || rel_path.contains(':') || !rel_path.starts_with("blobs/") {
        return Err(StoreError::InvalidData(format!(
            "invalid external blob path: {rel_path}"
        )));
    }
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() != 4 || parts[0] != "blobs" || parts[1] == TMP_DIR_NAME {
        return Err(StoreError::InvalidData(format!(
            "invalid external blob path layout: {rel_path}"
        )));
    }
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(StoreError::InvalidData(format!(
            "path traversal blocked for blob path: {rel_path}"
        )));
    }
    Ok(())
}

fn external_rel_path(hash: ContentHash, codec: StoredCodec) -> String {
    match codec {
        StoredCodec::Raw => hash.shard_relative_path(),
        StoredCodec::Zstd => format!("{}.zst", hash.shard_relative_path()),
    }
}

fn commit_atomic(tmp: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        // Content-addressed paths are immutable; another writer committing the same hash wins.
        Err(_) if dest.exists() => {
            let _ = fs::remove_file(tmp);
            Ok(())
        }
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use diptych_core::hash_bytes;

    use super::*;

    #[test]
    fn writes_reads_and_deduplicates_sharded_blobs() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let payload = b"lossless png bytes";
        let hash = hash_bytes(payload);

        let rel1 = store.write_bytes(hash, payload, StoredCodec::Raw).unwrap();
        let rel2 = store.write_bytes(hash, payload, StoredCodec::Raw).unwrap();
        assert_eq!(rel1, rel2);
        assert_eq!(store.read_bytes(&rel1).unwrap(), payload);
    }

    #[test]
    fn streams_raw_and_zstd_blobs_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let data = b"repeatable log line\n".repeat(400);

        let raw_blob = store
            .write_stream(Cursor::new(&data), StoredCodec::Raw)
            .unwrap();
        let zstd_blob = store
            .write_stream(Cursor::new(&data), StoredCodec::Zstd)
            .unwrap();

        assert_eq!(raw_blob.hash, zstd_blob.hash);
        assert!(zstd_blob.rel_path.ends_with(".zst"));
        assert!(zstd_blob.size_bytes < raw_blob.size_bytes);
        let compressed = store.read_bytes(&zstd_blob.rel_path).unwrap();
        assert_eq!(
            decode_payload(&compressed, StoredCodec::Zstd).unwrap(),
            data
        );
    }

    #[test]
    fn sweep_removes_only_unreferenced_blobs_and_stale_temps() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let keep_hash = hash_bytes(b"keep");
        let drop_hash = hash_bytes(b"drop-me");

        let keep_rel = store
            .write_bytes(keep_hash, b"keep", StoredCodec::Raw)
            .unwrap();
        let drop_rel = store
            .write_bytes(drop_hash, b"drop-me", StoredCodec::Raw)
            .unwrap();
        let stale_tmp = dir.path().join("blobs").join(TMP_DIR_NAME).join("old.tmp");
        fs::write(&stale_tmp, b"partial").unwrap();

        let mut referenced = HashSet::new();
        referenced.insert(keep_rel.clone());

        let report = store
            .sweep_unreferenced(&referenced, Duration::ZERO)
            .unwrap();
        assert_eq!(report.deleted_files, 1);
        assert_eq!(report.reclaimed_bytes, 7);
        assert_eq!(report.deleted_temp_files, 1);
        assert!(store.exists(&keep_rel));
        assert!(!store.exists(&drop_rel));
    }

    #[test]
    fn zstd_helper_round_trips_and_skips_incompressible_input() {
        let text = b"alpha beta gamma delta\n".repeat(120);
        let (encoded, codec) = encode_if_smaller(&text);
        assert_eq!(codec, StoredCodec::Zstd);
        assert!(encoded.len() < text.len());
        assert_eq!(decode_payload(&encoded, codec).unwrap(), text);

        let tiny = b"abc";
        let (raw, raw_codec) = encode_if_smaller(tiny);
        assert_eq!(raw_codec, StoredCodec::Raw);
        assert_eq!(raw, tiny);
    }

    #[test]
    fn rejects_traversal_and_malformed_blob_paths() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        assert!(store.read_bytes("../../Windows/System32/config/SAM").is_err());
        assert!(store.read_bytes("blobs/../../secret.txt").is_err());
        assert!(store.read_bytes("blobs\\ab\\cd\\hash").is_err());
        assert!(store.read_bytes("C:/Windows/win.ini").is_err());
        assert!(store.read_bytes("blobs/.tmp/1-bin-0.tmp").is_err());
        assert!(store.remove("blobs/../../secret.txt").is_err());
        assert!(!store.exists("blobs/../../secret.txt"));
        assert!(validate_blob_rel_path("blobs/ab/cd/0123abcd").is_ok());
    }
}
