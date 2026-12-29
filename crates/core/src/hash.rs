//! BLAKE3 hashing helpers for content-addressed blobs and clip deduplication.

use crate::model::{ContentHash, FormatId};

/// Computes the BLAKE3 hash of raw blob bytes.
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> ContentHash {
    ContentHash(*blake3::hash(bytes).as_bytes())
}

/// Computes an order-independent, length-prefixed BLAKE3 digest over a canonical format set.
///
/// Sorting by format name ensures identical clipboard contents produce the same dedupe key
/// regardless of the enumeration order reported by a source application.
#[must_use]
pub fn hash_canonical_formats(formats: &[(FormatId, ContentHash)]) -> ContentHash {
    let mut ordered: Vec<&(FormatId, ContentHash)> = formats.iter().collect();
    ordered.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"diptych:clip:v1\0");
    hasher.update(&(ordered.len() as u64).to_le_bytes());

    for (format, digest) in ordered {
        let name = format.as_str().as_bytes();
        hasher.update(&(name.len() as u64).to_le_bytes());
        hasher.update(name);
        hasher.update(digest.as_bytes());
    }

    ContentHash(*hasher.finalize().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_hash_is_order_independent() {
        let txt = FormatId::new(FormatId::UNICODE_TEXT);
        let html = FormatId::new(FormatId::HTML);
        let h_txt = hash_bytes(b"hello");
        let h_html = hash_bytes(b"<b>hello</b>");

        let a = hash_canonical_formats(&[(txt.clone(), h_txt), (html.clone(), h_html)]);
        let b = hash_canonical_formats(&[(html, h_html), (txt, h_txt)]);
        assert_eq!(a, b);
    }

    #[test]
    fn canonical_hash_distinguishes_format_names() {
        let payload = hash_bytes(b"same bytes");
        let a = hash_canonical_formats(&[(FormatId::new(FormatId::UNICODE_TEXT), payload)]);
        let b = hash_canonical_formats(&[(FormatId::new(FormatId::RTF), payload)]);
        assert_ne!(a, b);
    }
}
