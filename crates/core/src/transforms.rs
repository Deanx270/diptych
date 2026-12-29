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

/// Converts a Windows `HTML Format` or raw HTML snippet into readable plain text.
#[must_use]
pub fn html_to_plain_text(html: &str) -> String {
    let body = extract_html_fragment(html).unwrap_or(html);
    let mut no_blocks = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(idx) = rest.find('<') {
        no_blocks.push_str(&rest[..idx]);
        let after = &rest[idx..];
        if starts_with_ignore_ascii_case(after, "<!--")
            && let Some(end) = after.find("-->")
        {
            rest = &after[end + 3..];
            continue;
        }
        if starts_with_ignore_ascii_case(after, "<script")
            && let Some(end) = find_ignore_ascii_case(after, "</script>")
        {
            rest = &after[end + 9..];
            continue;
        }
        if starts_with_ignore_ascii_case(after, "<style")
            && let Some(end) = find_ignore_ascii_case(after, "</style>")
        {
            rest = &after[end + 8..];
            continue;
        }
        if starts_with_ignore_ascii_case(after, "<head")
            && let Some(end) = find_ignore_ascii_case(after, "</head>")
        {
            rest = &after[end + 7..];
            continue;
        }
        if let Some(end) = after.find('>') {
            let tag = &after[1..end];
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            if [
                "br", "p", "div", "li", "tr", "h1", "h2", "h3", "h4",
            ]
            .iter()
            .any(|t| name.eq_ignore_ascii_case(t))
            {
                no_blocks.push('\n');
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    no_blocks.push_str(rest);

    let decoded = decode_html_entities(&no_blocks);
    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn starts_with_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    haystack
        .as_bytes()
        .get(..needle.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(needle.as_bytes()))
}

fn find_ignore_ascii_case(haystack: &str, needle: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return None;
    }
    (0..=hb.len() - nb.len()).find(|&i| hb[i..i + nb.len()].eq_ignore_ascii_case(nb))
}

fn extract_html_fragment(raw: &str) -> Option<&str> {
    let start = parse_cf_html_offset(raw, "StartFragment:")?;
    let end = parse_cf_html_offset(raw, "EndFragment:")?;
    let bytes = raw.as_bytes();
    if start < end && end <= bytes.len() && raw.is_char_boundary(start) && raw.is_char_boundary(end)
    {
        Some(&raw[start..end])
    } else {
        None
    }
}

fn parse_cf_html_offset(raw: &str, key: &str) -> Option<usize> {
    let pos = raw.find(key)?;
    raw[pos + key.len()..]
        .lines()
        .next()?
        .trim()
        .parse::<usize>()
        .ok()
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';')
            && semi <= 12
        {
            let entity = &after[1..semi];
            let replacement = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                e if e.starts_with("#x") || e.starts_with("#X") => {
                    u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)
                }
                e if e.starts_with('#') => e[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = replacement {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}

/// Encodes raw bytes as standard RFC 4648 Base64 without line wrapping.
#[must_use]
pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Formats raw PNG bytes as a self-contained HTML `<img>` data-URI tag.
#[must_use]
pub fn png_to_html_img_tag(png_bytes: &[u8]) -> String {
    format!(
        "<img src=\"data:image/png;base64,{}\" alt=\"image\">",
        base64_encode(png_bytes)
    )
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

    #[test]
    fn converts_html_to_plain_text_and_encodes_data_uri() {
        let html = "<html><head><style>p{}</style></head><body><p>Hello &amp; <b>world</b>!</p><div>Line&nbsp;2&#33;</div></body></html>";
        assert_eq!(html_to_plain_text(html), "Hello & world!\r\nLine 2!");
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"M"), "TQ==");
        assert_eq!(
            png_to_html_img_tag(b"png"),
            "<img src=\"data:image/png;base64,cG5n\" alt=\"image\">"
        );
    }
}
