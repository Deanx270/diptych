//! Async capture pipeline: format policy enforcement, lossless image verification, and thumbnails.

#![forbid(unsafe_code)]

pub mod dib;
pub mod pipeline;

pub use dib::{
    dib_equivalent_to_png, encode_bgra_to_png, encode_dib_to_png, generate_png_thumbnail,
    png_dimensions, stitch_pngs, synthesize_dib_from_png,
};
pub use pipeline::{
    PreparedCapture, THUMBNAIL_MAX_EDGE, decode_utf16_le_text, parse_hdrop_paths, prepare_clip,
};
