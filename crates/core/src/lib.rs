//! Pure domain logic for Diptych. Zero Win32 or `HWND` dependencies.

#![forbid(unsafe_code)]

/// High-level clip category used for filtering and storage summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Image,
    Video,
    Files,
    Mixed,
}

#[cfg(test)]
mod tests {
    use super::ClipKind;

    #[test]
    fn clip_kind_is_comparable() {
        assert_eq!(ClipKind::Image, ClipKind::Image);
        assert_ne!(ClipKind::Image, ClipKind::Text);
    }
}
