//! Pure text transforms for Ditto-compatible Special Paste operations.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransform {
    UpperCase,
    LowerCase,
    Capitalize,
    SentenceCase,
    InvertCase,
    CamelCase,
    TrimWhitespace,
    RemoveLineFeeds,
    AppendOneLineFeed,
    AppendTwoLineFeeds,
    Slugify,
    AsciiOnly,
    PosixifyPaths,
}

impl TextTransform {
    pub const QUICK_BAR: [Self; 7] = [
        Self::UpperCase,
        Self::LowerCase,
        Self::Capitalize,
        Self::TrimWhitespace,
        Self::RemoveLineFeeds,
        Self::Slugify,
        Self::PosixifyPaths,
    ];

    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::UpperCase => "UPPER",
            Self::LowerCase => "lower",
            Self::Capitalize => "Title",
            Self::SentenceCase => "Sent.",
            Self::InvertCase => "iNV",
            Self::CamelCase => "camel",
            Self::TrimWhitespace => "Trim",
            Self::RemoveLineFeeds => "No LF",
            Self::AppendOneLineFeed => "+LF",
            Self::AppendTwoLineFeeds => "+2LF",
            Self::Slugify => "Slug",
            Self::AsciiOnly => "ASCII",
            Self::PosixifyPaths => "POSIX",
        }
    }
}

#[must_use]
pub fn apply_text_transform(text: &str, transform: TextTransform) -> String {
    match transform {
        TextTransform::UpperCase => text.to_uppercase(),
        TextTransform::LowerCase => text.to_lowercase(),
        TextTransform::Capitalize => capitalize_words(text),
        TextTransform::SentenceCase => sentence_case(text),
        TextTransform::InvertCase => invert_case(text),
        TextTransform::CamelCase => camel_case(text),
        TextTransform::TrimWhitespace => text.trim().to_string(),
        TextTransform::RemoveLineFeeds => remove_line_feeds(text),
        TextTransform::AppendOneLineFeed => format!("{text}\r\n"),
        TextTransform::AppendTwoLineFeeds => format!("{text}\r\n\r\n"),
        TextTransform::Slugify => slugify(text),
        TextTransform::AsciiOnly => text.chars().filter(char::is_ascii).collect(),
        TextTransform::PosixifyPaths => text.replace('\\', "/"),
    }
}

fn capitalize_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut new_word = true;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if new_word {
                out.extend(ch.to_uppercase());
                new_word = false;
            } else {
                out.extend(ch.to_lowercase());
            }
        } else {
            out.push(ch);
            new_word = true;
        }
    }
    out
}

fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cap_next = true;
    for ch in text.chars() {
        if ch.is_alphabetic() {
            if cap_next {
                out.extend(ch.to_uppercase());
                cap_next = false;
            } else {
                out.extend(ch.to_lowercase());
            }
        } else {
            out.push(ch);
            if matches!(ch, '.' | '!' | '?' | '\n') {
                cap_next = true;
            }
        }
    }
    out
}

fn invert_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_uppercase() {
            out.extend(ch.to_lowercase());
        } else if ch.is_lowercase() {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn camel_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut upper_next = false;
    let mut started = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if !started {
                out.extend(ch.to_lowercase());
                started = true;
                upper_next = false;
            } else if upper_next {
                out.extend(ch.to_uppercase());
                upper_next = false;
            } else {
                out.extend(ch.to_lowercase());
            }
        } else if started {
            upper_next = true;
        }
    }
    out
}

fn remove_line_feeds(text: &str) -> String {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_dash = true;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    if out.ends_with('-') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_cover_case_whitespace_slug_and_paths() {
        assert_eq!(apply_text_transform("hi", TextTransform::UpperCase), "HI");
        assert_eq!(apply_text_transform("HI", TextTransform::LowerCase), "hi");
        assert_eq!(
            apply_text_transform("hello world", TextTransform::Capitalize),
            "Hello World"
        );
        assert_eq!(
            apply_text_transform("hELLO. wORLD!", TextTransform::SentenceCase),
            "Hello. World!"
        );
        assert_eq!(
            apply_text_transform("AbC", TextTransform::InvertCase),
            "aBc"
        );
        assert_eq!(
            apply_text_transform("hello_world test", TextTransform::CamelCase),
            "helloWorldTest"
        );
        assert_eq!(
            apply_text_transform("  a  ", TextTransform::TrimWhitespace),
            "a"
        );
        assert_eq!(
            apply_text_transform("line 1\r\n  line 2\n", TextTransform::RemoveLineFeeds),
            "line 1 line 2"
        );
        assert_eq!(
            apply_text_transform("Hello, Rust 2026!", TextTransform::Slugify),
            "hello-rust-2026"
        );
        assert_eq!(
            apply_text_transform("a🦀b", TextTransform::AsciiOnly),
            "ab"
        );
        assert_eq!(
            apply_text_transform(r"E:\Docs\file.png", TextTransform::PosixifyPaths),
            "E:/Docs/file.png"
        );
    }
}
