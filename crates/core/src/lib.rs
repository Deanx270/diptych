//! Pure domain logic for Diptych. Zero Win32 or `HWND` dependencies.

#![forbid(unsafe_code)]

pub mod format_policy;
pub mod hash;
pub mod model;
pub mod retention;
pub mod search;
pub mod transforms;

pub use format_policy::{
    CapturePlan, CaptureSkipReason, FormatDecision, FormatDisposition, FormatOffer, FormatPolicy,
    PrivacyFlags, check_capture_allowed, classify_clip, is_ephemeral_temp_path, is_video_path,
    plan_capture_formats,
};
pub use hash::{hash_bytes, hash_canonical_formats};
pub use model::{
    BlobId, ClipId, ClipKind, ClipSummary, ContentHash, FormatId, GroupId, RawClip, RawFormat,
    StoredCodec, format_bytes, make_preview,
};
pub use retention::{
    PendingDeleteBatch, RetentionCandidate, RetentionPlan, RetentionPolicy, UndoQueue, chunk_ids,
    plan_retention,
};
pub use search::{SearchHit, SearchIndex, SearchMode, SearchQuery, SearchResult};
pub use transforms::{
    TextTransform, apply_text_transform, base64_encode, html_to_plain_text, png_to_html_img_tag,
};
