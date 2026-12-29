//! Persistent storage layer: SQLite metadata, external blobs, and Ditto.db import.

#![forbid(unsafe_code)]

pub mod blob_store;
pub mod error;

pub use blob_store::{BlobStore, StoredExternalBlob, SweepReport, decode_payload, encode_if_smaller};
pub use error::StoreError;
