//! Persistent storage layer: SQLite metadata, external blobs, and Ditto.db import.

#![forbid(unsafe_code)]

pub mod blob_store;
pub mod db;
pub mod ditto_import;
pub mod error;
pub mod schema;

pub use blob_store::{BlobStore, StoredExternalBlob, SweepReport, decode_payload, encode_if_smaller};
pub use db::{
    ClipStore, DeleteReport, GroupRecord, InsertOutcome, NewClip, NewFormat, StorageQuery,
    StorageSort, StorageSummary, StoreOptions, StoredFormatMeta,
};
pub use ditto_import::{
    DibEquivFn, DibToPngFn, DittoImportReport, DittoProgress, DittoScanReport, ImportCallbacks,
    ProgressFn, import_ditto_db, scan_ditto_db,
};
pub use error::StoreError;
