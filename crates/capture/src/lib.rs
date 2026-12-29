//! Async capture pipeline: format policy enforcement, lossless image verification, and thumbnails.

#![forbid(unsafe_code)]

pub mod dib;

pub use dib::{dib_equivalent_to_png, encode_dib_to_png, generate_png_thumbnail, synthesize_dib_from_png};
