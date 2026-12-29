//! Persistent storage layer: SQLite metadata, external blobs, and Ditto.db import.

#![forbid(unsafe_code)]

pub mod blob_store;
pub mod db;
pub mod error;
pub mod schema;

pub use blob_store::{BlobStore, StoredExternalBlob, SweepReport, decode_payload, encode_if_smaller};
pub use db::{
    ClipStore, DeleteReport, InsertOutcome, NewClip, NewFormat, StorageQuery, StorageSort,
    StorageSummary, StoreOptions, StoredFormatMeta,
};
pub use error::StoreError;
