use std::collections::{HashMap, HashSet};

use diptych_core::{ClipId, ClipKind, GroupId, TextTransform, format_bytes};

use crate::theme::spacing;

pub const POPUP_COMPACT_WIDTH: f32 = 300.0;
pub const POPUP_EXPANDED_WIDTH: f32 = 600.0;
pub const POPUP_PREVIEW_EXTRA: f32 = POPUP_EXPANDED_WIDTH - POPUP_COMPACT_WIDTH;
pub const POPUP_MIN_WIDTH: f32 = 260.0;
pub const POPUP_MAX_WIDTH: f32 = 720.0;
pub const POPUP_MIN_HEIGHT: f32 = 240.0;
pub const POPUP_MAX_HEIGHT: f32 = 760.0;
pub const POPUP_CORE_HEIGHT: f32 = 272.0;
pub const POPUP_CHIP_ROW_HEIGHT: f32 = 28.0;
pub const POPUP_GROUP_BAR_HEIGHT: f32 = 28.0;
pub const POPUP_HEIGHT: f32 = POPUP_CORE_HEIGHT + POPUP_CHIP_ROW_HEIGHT;
pub const POPUP_HEADER_HEIGHT: f32 = 44.0 + POPUP_CHIP_ROW_HEIGHT;
pub const POPUP_FOOTER_HEIGHT: f32 = 28.0;
pub const POPUP_TEXT_ROW_SINGLE: f32 = 34.0;
pub const POPUP_TEXT_ROW_DOUBLE: f32 = 50.0;
pub const POPUP_IMG_ROW_MIN: f32 = 36.0;
pub const POPUP_IMG_ROW_MAX: f32 = 68.0;
pub const POPUP_SLOT_GUTTER: f32 = 22.0;
pub const POPUP_SCROLLBAR_WIDTH: f32 = 8.0;

pub const STORAGE_WIDTH: f32 = 900.0;
pub const STORAGE_HEIGHT: f32 = 600.0;
pub const STORAGE_SUMMARY_HEIGHT: f32 = 80.0;
pub const STORAGE_FILTER_HEIGHT: f32 = 44.0;
pub const STORAGE_FOOTER_HEIGHT: f32 = 54.0;
pub const STORAGE_ROW_HEIGHT: f32 = 58.0;
pub const STORAGE_EXPANDED_EXTRA: f32 = 44.0;
pub const PROPERTIES_WIDTH: f32 = 480.0;
pub const PROPERTIES_HEIGHT: f32 = 430.0;
pub const PROPERTIES_HEADER_HEIGHT: f32 = 48.0;
pub const PROPERTIES_FOOTER_HEIGHT: f32 = 48.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl RectF {
    #[must_use]
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[must_use]
    pub const fn contains(self, x: f32, y: f32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    #[must_use]
    pub fn width(self) -> f32 {
        (self.right - self.left).max(0.0)
    }

    #[must_use]
    pub fn height(self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterChip {
    #[default]
    All,
    Images,
    Videos,
    Files,
    Text,
}

impl FilterChip {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Images,
        Self::Videos,
        Self::Files,
        Self::Text,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Images => "Images",
            Self::Videos => "Videos",
            Self::Files => "Files",
            Self::Text => "Text",
        }
    }

    #[must_use]
    pub const fn query_prefix(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Images => "img: ",
            Self::Videos => "vid: ",
            Self::Files => "file: ",
            Self::Text => "txt: ",
        }
    }

    #[must_use]
    pub const fn matches_kind(self, kind: ClipKind) -> bool {
        match self {
            Self::All => true,
            Self::Images => matches!(kind, ClipKind::Image),
            Self::Videos => matches!(kind, ClipKind::Video),
            Self::Files => matches!(kind, ClipKind::Files),
            Self::Text => matches!(kind, ClipKind::Text),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageChip {
    #[default]
    All,
    Images,
    Videos,
    Files,
    Large,
}

impl StorageChip {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Images,
        Self::Videos,
        Self::Files,
        Self::Large,
    ];

    pub const LARGE_MIN_BYTES: u64 = 3 * 1024 * 1024;

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Images => "Images",
            Self::Videos => "Videos",
            Self::Files => "Files",
            Self::Large => ">= 3 MB",
        }
    }

    #[must_use]
    pub const fn filter_kind(self) -> Option<ClipKind> {
        match self {
            Self::Images => Some(ClipKind::Image),
            Self::Videos => Some(ClipKind::Video),
            Self::Files => Some(ClipKind::Files),
            Self::All | Self::Large => None,
        }
    }

    #[must_use]
    pub const fn min_bytes(self) -> Option<u64> {
        match self {
            Self::Large => Some(Self::LARGE_MIN_BYTES),
            _ => None,
        }
    }
}

/// Returns the Ditto-style quick-paste slot badge (`1`..`9`, `0`) for the first 10 list positions.
#[must_use]
pub const fn quick_slot_label(row_idx: usize) -> Option<&'static str> {
    match row_idx {
        0 => Some("1"),
        1 => Some("2"),
        2 => Some("3"),
        3 => Some("4"),
        4 => Some("5"),
        5 => Some("6"),
        6 => Some("7"),
        7 => Some("8"),
        8 => Some("9"),
        9 => Some("0"),
        _ => None,
    }
}

/// Maps Win32 virtual key `'1'..'9'` or `'0'` to row index `0..=9`.
#[must_use]
pub const fn quick_slot_index_for_vk(vk: u16) -> Option<usize> {
    match vk {
        0x31..=0x39 => Some((vk - 0x31) as usize),
        0x30 => Some(9),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct PopupRow {
    pub id: ClipId,
    pub preview: String,
    pub source_app: String,
    pub kind: ClipKind,
    pub size_bytes: u64,
    pub raw_size_bytes: u64,
    pub age_label: String,
    pub pinned: bool,
    pub was_pasted: bool,
    pub group_id: Option<GroupId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    #[default]
    Auto,
    Text,
    Html,
    Rtf,
    Image,
}

impl PreviewMode {
    pub const ALL: [Self; 5] = [Self::Auto, Self::Text, Self::Html, Self::Rtf, Self::Image];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Text => "Text",
            Self::Html => "HTML",
            Self::Rtf => "RTF",
            Self::Image => "Img",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub enum PreviewContent {
    #[default]
    Empty,
    Text(String),
    ImageMeta {
        width: u32,
        height: u32,
    },
    Note(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupGroup {
    pub id: GroupId,
    pub name: String,
    pub parent: Option<GroupId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPrompt {
    pub text: String,
    pub assign_clip: Option<ClipId>,
    pub rename_group: Option<GroupId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupHit {
    SearchBox,
    SearchClear,
    FilterChip(FilterChip),
    GroupBack,
    GroupChip(Option<GroupId>),
    GroupAdd,
    GroupDelete(GroupId),
    GroupPromptInput,
    MoveTarget(Option<GroupId>),
    SpecialPaste(TextTransform),
    ScrollbarTrack,
    ScrollbarThumb,
    Row(usize),
    PasteButton,
    PreviewToggle,
    PreviewMode(PreviewMode),
    StorageLink,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct TextInputCursor {
    pub caret: usize,
    pub anchor: usize,
    pub scroll_x: f32,
    pub dragging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Whitespace,
    Word,
    Punct,
}

fn char_class(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Whitespace
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

fn clamp_char_boundary(text: &str, pos: usize) -> usize {
    let mut i = pos.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn sanitize_single_line(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn prev_char_boundary(text: &str, pos: usize) -> usize {
    let pos = clamp_char_boundary(text, pos);
    text[..pos]
        .char_indices()
        .next_back()
        .map_or(0, |(idx, _)| idx)
}

fn next_char_boundary(text: &str, pos: usize) -> usize {
    let pos = clamp_char_boundary(text, pos);
    text[pos..]
        .chars()
        .next()
        .map_or(text.len(), |ch| pos + ch.len_utf8())
}

fn prev_word_boundary(text: &str, pos: usize) -> usize {
    let mut cur = clamp_char_boundary(text, pos);
    while cur > 0 {
        let prev = prev_char_boundary(text, cur);
        let ch = text[prev..cur].chars().next().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        cur = prev;
    }
    if cur == 0 {
        return 0;
    }
    let prev = prev_char_boundary(text, cur);
    let target_class = char_class(text[prev..cur].chars().next().unwrap());
    cur = prev;
    while cur > 0 {
        let p = prev_char_boundary(text, cur);
        let ch = text[p..cur].chars().next().unwrap();
        if char_class(ch) != target_class {
            break;
        }
        cur = p;
    }
    cur
}

fn next_word_boundary(text: &str, pos: usize) -> usize {
    let mut cur = clamp_char_boundary(text, pos);
    if cur >= text.len() {
        return text.len();
    }
    let first = text[cur..].chars().next().unwrap();
    let target_class = char_class(first);
    while cur < text.len() {
        let ch = text[cur..].chars().next().unwrap();
        if char_class(ch) != target_class {
            break;
        }
        cur += ch.len_utf8();
    }
    if target_class != CharClass::Whitespace {
        while cur < text.len() {
            let ch = text[cur..].chars().next().unwrap();
            if !ch.is_whitespace() {
                break;
            }
            cur += ch.len_utf8();
        }
    }
    cur
}

fn word_bounds_at(text: &str, pos: usize) -> (usize, usize) {
    if text.is_empty() {
        return (0, 0);
    }
    let mut cur = clamp_char_boundary(text, pos);
    if cur == text.len() {
        cur = prev_char_boundary(text, cur);
    }
    let target_class = char_class(text[cur..].chars().next().unwrap());
    let mut start = cur;
    while start > 0 {
        let p = prev_char_boundary(text, start);
        let ch = text[p..start].chars().next().unwrap();
        if char_class(ch) != target_class {
            break;
        }
        start = p;
    }
    let mut end = cur;
    while end < text.len() {
        let ch = text[end..].chars().next().unwrap();
        if char_class(ch) != target_class {
            break;
        }
        end += ch.len_utf8();
    }
    (start, end)
}

impl TextInputCursor {
    pub fn clear(&mut self) {
        self.caret = 0;
        self.anchor = 0;
        self.scroll_x = 0.0;
        self.dragging = false;
    }

    pub fn clamp(&mut self, text: &str) {
        self.caret = clamp_char_boundary(text, self.caret);
        self.anchor = clamp_char_boundary(text, self.anchor);
    }

    #[must_use]
    pub fn selection_range(&self, text: &str) -> Option<(usize, usize)> {
        let a = clamp_char_boundary(text, self.anchor);
        let b = clamp_char_boundary(text, self.caret);
        if a == b {
            None
        } else {
            Some((a.min(b), a.max(b)))
        }
    }

    #[must_use]
    pub fn has_selection(&self, text: &str) -> bool {
        self.selection_range(text).is_some()
    }

    #[must_use]
    pub fn selected_text<'a>(&self, text: &'a str) -> Option<&'a str> {
        let (start, end) = self.selection_range(text)?;
        Some(&text[start..end])
    }

    pub fn set_caret(&mut self, text: &str, pos: usize, extend: bool) {
        let clamped = clamp_char_boundary(text, pos);
        self.caret = clamped;
        if !extend {
            self.anchor = clamped;
        }
    }

    pub fn select_all(&mut self, text: &str) {
        self.anchor = 0;
        self.caret = text.len();
    }

    pub fn select_word_at(&mut self, text: &str, pos: usize) {
        let (start, end) = word_bounds_at(text, pos);
        self.anchor = start;
        self.caret = end;
    }

    pub fn delete_selection(&mut self, text: &mut String) -> bool {
        let Some((start, end)) = self.selection_range(text) else {
            return false;
        };
        text.replace_range(start..end, "");
        self.caret = start;
        self.anchor = start;
        true
    }

    pub fn insert_char(&mut self, text: &mut String, ch: char) {
        self.delete_selection(text);
        self.caret = clamp_char_boundary(text, self.caret);
        text.insert(self.caret, ch);
        self.caret += ch.len_utf8();
        self.anchor = self.caret;
    }

    pub fn insert_text(&mut self, text: &mut String, raw: &str) -> bool {
        let clean = sanitize_single_line(raw);
        if clean.is_empty() {
            return false;
        }
        self.delete_selection(text);
        self.caret = clamp_char_boundary(text, self.caret);
        text.insert_str(self.caret, &clean);
        self.caret += clean.len();
        self.anchor = self.caret;
        true
    }

    pub fn backspace(&mut self, text: &mut String, by_word: bool) -> bool {
        if self.delete_selection(text) {
            return true;
        }
        let end = clamp_char_boundary(text, self.caret);
        if end == 0 {
            return false;
        }
        let start = if by_word {
            prev_word_boundary(text, end)
        } else {
            prev_char_boundary(text, end)
        };
        text.replace_range(start..end, "");
        self.caret = start;
        self.anchor = start;
        true
    }

    pub fn delete(&mut self, text: &mut String, by_word: bool) -> bool {
        if self.delete_selection(text) {
            return true;
        }
        let start = clamp_char_boundary(text, self.caret);
        if start >= text.len() {
            return false;
        }
        let end = if by_word {
            next_word_boundary(text, start)
        } else {
            next_char_boundary(text, start)
        };
        text.replace_range(start..end, "");
        self.caret = start;
        self.anchor = start;
        true
    }

    pub fn move_left(&mut self, text: &str, by_word: bool, extend: bool) {
        if !extend
            && let Some((start, _)) = self.selection_range(text)
        {
            self.caret = start;
            self.anchor = start;
            return;
        }
        let next = if by_word {
            prev_word_boundary(text, self.caret)
        } else {
            prev_char_boundary(text, self.caret)
        };
        self.set_caret(text, next, extend);
    }

    pub fn move_right(&mut self, text: &str, by_word: bool, extend: bool) {
        if !extend
            && let Some((_, end)) = self.selection_range(text)
        {
            self.caret = end;
            self.anchor = end;
            return;
        }
        let next = if by_word {
            next_word_boundary(text, self.caret)
        } else {
            next_char_boundary(text, self.caret)
        };
        self.set_caret(text, next, extend);
    }

    pub fn move_home(&mut self, text: &str, extend: bool) {
        self.set_caret(text, 0, extend);
    }

    pub fn move_end(&mut self, text: &str, extend: bool) {
        self.set_caret(text, text.len(), extend);
    }

    pub fn ensure_visible(&mut self, caret_x: f32, viewport_w: f32, total_w: f32) {
        if viewport_w <= 2.0 || total_w <= viewport_w - 2.0 {
            self.scroll_x = 0.0;
            return;
        }
        if caret_x < self.scroll_x {
            self.scroll_x = caret_x;
        } else if caret_x > self.scroll_x + viewport_w - 2.0 {
            self.scroll_x = caret_x - (viewport_w - 2.0);
        }
        let max_scroll = (total_w - viewport_w + 2.0).max(0.0);
        self.scroll_x = self.scroll_x.clamp(0.0, max_scroll);
    }
}

#[derive(Debug, Default)]
pub struct PopupState {
    pub query: String,
    pub search_edit: TextInputCursor,
    pub chip: FilterChip,
    pub rows: Vec<PopupRow>,
    pub thumb_dims: HashMap<ClipId, (u32, u32)>,
    pub selected: usize,
    pub selection_anchor: Option<usize>,
    pub multi_selected: HashSet<ClipId>,
    pub scroll_offset: usize,
    pub wheel_accum: i32,
    pub lines_per_clip: u8,
    pub custom_compact_width: f32,
    pub custom_height: f32,
    pub scrollbar_dragging: bool,
    pub scrollbar_drag_offset_y: f32,
    pub search_focused: bool,
    pub caret_visible: bool,
    pub hovered: Option<PopupHit>,
    pub groups_open: bool,
    pub active_group: Option<GroupId>,
    pub groups: Vec<PopupGroup>,
    pub group_prompt: Option<GroupPrompt>,
    pub move_picker_open: bool,
    pub special_paste_open: bool,
    pub always_on_top: bool,
    pub preview_open: bool,
    pub preview_mode: PreviewMode,
    pub preview_clip_id: Option<ClipId>,
    pub preview: PreviewContent,
    pub preview_text_raw: Option<String>,
    pub preview_html: Option<String>,
    pub preview_rtf: Option<String>,
    pub preview_img_dims: Option<(u32, u32)>,
    pub preview_formats: Vec<String>,
    pub hide_slot_numbers: bool,
    pub show_pasted_indicator: bool,
    pub status_hint: Option<String>,
}

impl PopupState {
    #[must_use]
    pub fn show_group_bar(&self) -> bool {
        self.groups_open
            || self.group_prompt.is_some()
            || self.move_picker_open
            || self.special_paste_open
    }

    #[must_use]
    pub fn list_top(&self) -> f32 {
        POPUP_HEADER_HEIGHT
            + if self.show_group_bar() {
                POPUP_GROUP_BAR_HEIGHT
            } else {
                0.0
            }
    }

    #[must_use]
    pub fn group_name(&self, id: GroupId) -> Option<&str> {
        self.groups.iter().find(|g| g.id == id).map(|g| g.name.as_str())
    }

    #[must_use]
    pub fn parent_of(&self, id: GroupId) -> Option<GroupId> {
        self.groups.iter().find(|g| g.id == id).and_then(|g| g.parent)
    }

    #[must_use]
    pub fn group_bar_items(&self, width: f32) -> Vec<(PopupHit, String, RectF)> {
        let top = POPUP_HEADER_HEIGHT + 3.0;
        let bottom = POPUP_HEADER_HEIGHT + POPUP_GROUP_BAR_HEIGHT - 3.0;
        let mut out = Vec::new();
        if self.group_prompt.is_some() {
            out.push((
                PopupHit::GroupPromptInput,
                String::new(),
                RectF::new(spacing::SM + 2.0, top, (width - spacing::SM - 2.0).max(80.0), bottom),
            ));
            return out;
        }
        let mut x = spacing::SM + 2.0;
        let add_w = 24.0;
        let del_w = if !self.move_picker_open && self.active_group.is_some() {
            34.0
        } else {
            0.0
        };
        let max_x = width - spacing::SM - 2.0 - add_w - del_w - if del_w > 0.0 { 4.0 } else { 0.0 };

        if self.special_paste_open {
            for t in TextTransform::QUICK_BAR {
                let w = (t.short_label().len() as f32 * 6.8 + 14.0).max(38.0);
                if x + w > width - spacing::SM - 2.0 {
                    break;
                }
                out.push((
                    PopupHit::SpecialPaste(t),
                    t.short_label().to_string(),
                    RectF::new(x, top, x + w, bottom),
                ));
                x += w + 4.0;
            }
            return out;
        }

        if self.move_picker_open {
            let none_w = 40.0;
            out.push((
                PopupHit::MoveTarget(None),
                "None".to_string(),
                RectF::new(x, top, x + none_w, bottom),
            ));
            x += none_w + 4.0;
            for g in &self.groups {
                let w = (g.name.chars().count().min(14) as f32 * 6.8 + 16.0).max(40.0);
                if x + w > width - spacing::SM - 2.0 {
                    break;
                }
                out.push((
                    PopupHit::MoveTarget(Some(g.id)),
                    g.name.clone(),
                    RectF::new(x, top, x + w, bottom),
                ));
                x += w + 4.0;
            }
            return out;
        }

        if self.active_group.is_some() {
            out.push((
                PopupHit::GroupBack,
                "←".to_string(),
                RectF::new(x, top, x + 22.0, bottom),
            ));
            x += 26.0;
        }
        let root_w = 42.0;
        let root_label = self
            .active_group
            .and_then(|id| self.group_name(id))
            .unwrap_or("Main");
        let chip_w = if self.active_group.is_some() {
            (root_label.chars().count().min(14) as f32 * 6.8 + 16.0).max(40.0)
        } else {
            root_w
        };
        out.push((
            PopupHit::GroupChip(self.active_group),
            root_label.to_string(),
            RectF::new(x, top, (x + chip_w).min(max_x), bottom),
        ));
        x += chip_w + 4.0;

        for g in self.groups.iter().filter(|g| g.parent == self.active_group) {
            let w = (g.name.chars().count().min(14) as f32 * 6.8 + 16.0).max(40.0);
            if x + w > max_x {
                break;
            }
            out.push((
                PopupHit::GroupChip(Some(g.id)),
                g.name.clone(),
                RectF::new(x, top, x + w, bottom),
            ));
            x += w + 4.0;
        }

        if let Some(gid) = self.active_group {
            let del_right = width - spacing::SM - 2.0 - add_w - 4.0;
            out.push((
                PopupHit::GroupDelete(gid),
                "Del".to_string(),
                RectF::new(del_right - del_w, top, del_right, bottom),
            ));
        }
        let add_right = width - spacing::SM - 2.0;
        out.push((
            PopupHit::GroupAdd,
            "+".to_string(),
            RectF::new(add_right - add_w, top, add_right, bottom),
        ));
        out
    }
    #[must_use]
    pub fn compact_width(&self) -> f32 {
        if self.custom_compact_width <= 0.0 {
            POPUP_COMPACT_WIDTH
        } else {
            self.custom_compact_width
                .clamp(POPUP_MIN_WIDTH, POPUP_MAX_WIDTH)
        }
    }

    #[must_use]
    pub fn desired_width(&self) -> f32 {
        let base = self.compact_width();
        if self.preview_open {
            base + POPUP_PREVIEW_EXTRA
        } else {
            base
        }
    }

    #[must_use]
    pub fn desired_height(&self) -> f32 {
        if self.custom_height <= 0.0 {
            POPUP_HEIGHT
        } else {
            self.custom_height.clamp(POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT)
        }
    }

    #[must_use]
    pub fn should_show_slots(&self) -> bool {
        !self.hide_slot_numbers && self.chip == FilterChip::All && self.query.trim().is_empty()
    }

    #[must_use]
    pub fn effective_query(&self) -> String {
        format!("{}{}", self.chip.query_prefix(), self.query)
    }

    #[must_use]
    pub fn selected_row(&self) -> Option<&PopupRow> {
        self.rows.get(self.selected)
    }

    /// Returns selected clip IDs in list order (`multi_selected` when 2+ clips are marked).
    #[must_use]
    pub fn selected_ids(&self) -> Vec<ClipId> {
        if self.multi_selected.len() >= 2 {
            let ordered: Vec<ClipId> = self
                .rows
                .iter()
                .filter(|r| self.multi_selected.contains(&r.id))
                .map(|r| r.id)
                .collect();
            if !ordered.is_empty() {
                return ordered;
            }
        }
        self.selected_row().map(|r| vec![r.id]).unwrap_or_default()
    }

    pub fn toggle_multi_select(&mut self, idx: usize) {
        let Some(id) = self.rows.get(idx).map(|r| r.id) else {
            return;
        };
        if self.multi_selected.is_empty()
            && let Some(cur) = self.selected_row().map(|r| r.id)
            && cur != id
        {
            self.multi_selected.insert(cur);
        }
        if !self.multi_selected.remove(&id) {
            self.multi_selected.insert(id);
        }
        self.selected = idx;
        self.selection_anchor = Some(idx);
    }

    /// Selects the inclusive row range from the active anchor to `idx` (`Shift+Click` / `Shift+Arrows`).
    pub fn select_range_to(&mut self, idx: usize) {
        if self.rows.is_empty() {
            return;
        }
        let target = idx.min(self.rows.len() - 1);
        let anchor = self
            .selection_anchor
            .unwrap_or(self.selected)
            .min(self.rows.len() - 1);
        self.selection_anchor = Some(anchor);
        self.multi_selected.clear();
        let (lo, hi) = if anchor <= target {
            (anchor, target)
        } else {
            (target, anchor)
        };
        for row in &self.rows[lo..=hi] {
            self.multi_selected.insert(row.id);
        }
        self.selected = target;
    }

    pub fn select_all(&mut self) {
        self.multi_selected.clear();
        for row in &self.rows {
            self.multi_selected.insert(row.id);
        }
        if !self.rows.is_empty() {
            self.selection_anchor = Some(0);
        }
    }

    pub fn extend_selection(&mut self, delta: isize, width: f32, height: f32) {
        if self.rows.is_empty() {
            return;
        }
        if self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.selected);
        }
        let next = (self.selected as isize + delta).clamp(0, self.rows.len() as isize - 1) as usize;
        self.select_range_to(next);
        self.clamp_selection(width, height);
    }

    pub fn clear_multi_select(&mut self) {
        self.multi_selected.clear();
        self.selection_anchor = None;
    }

    #[must_use]
    pub fn effective_lines_per_clip(&self) -> u8 {
        if self.lines_per_clip == 0 {
            2
        } else {
            self.lines_per_clip.clamp(1, 5)
        }
    }

    #[must_use]
    pub fn row_height(&self, row: &PopupRow, list_width: f32) -> f32 {
        match row.kind {
            ClipKind::Image | ClipKind::Mixed => {
                if let Some(&(w, h)) = self.thumb_dims.get(&row.id)
                    && w > 0
                    && h > 0
                {
                    let content_w = (list_width - POPUP_SLOT_GUTTER - spacing::SM * 2.0).max(80.0);
                    let scaled_h = content_w * (h as f32 / w as f32);
                    return (scaled_h + 10.0).clamp(POPUP_IMG_ROW_MIN, POPUP_IMG_ROW_MAX);
                }
                POPUP_TEXT_ROW_SINGLE
            }
            ClipKind::Video => POPUP_IMG_ROW_MAX.min(54.0),
            ClipKind::Text => {
                let lines = self.effective_lines_per_clip();
                if lines <= 1 || row.preview.chars().count() <= 46 {
                    POPUP_TEXT_ROW_SINGLE
                } else {
                    14.0 + f32::from(lines) * 18.0
                }
            }
            ClipKind::Files => POPUP_TEXT_ROW_SINGLE,
        }
    }

    #[must_use]
    pub fn visible_layout(&self, width: f32, height: f32) -> Vec<(usize, RectF)> {
        let list_rect = popup_list_rect_for(width, height, self.preview_open, self.show_group_bar());
        let mut y = list_rect.top;
        let mut out = Vec::new();
        for (idx, row) in self.rows.iter().enumerate().skip(self.scroll_offset) {
            if y >= list_rect.bottom {
                break;
            }
            let h = self.row_height(row, list_rect.width());
            out.push((idx, RectF::new(list_rect.left, y, list_rect.right, y + h)));
            y += h;
        }
        out
    }

    pub fn clamp_selection(&mut self, width: f32, height: f32) {
        if self.rows.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
            return;
        }
        if self.selected >= self.rows.len() {
            self.selected = self.rows.len() - 1;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
            return;
        }
        let list_rect = popup_list_rect_for(width, height, self.preview_open, self.show_group_bar());
        let list_h = list_rect.height().max(POPUP_TEXT_ROW_SINGLE);
        while self.scroll_offset < self.selected {
            let mut sum = 0.0;
            for row in &self.rows[self.scroll_offset..=self.selected] {
                sum += self.row_height(row, list_rect.width());
            }
            if sum <= list_h {
                break;
            }
            self.scroll_offset += 1;
        }
    }

    #[must_use]
    pub fn max_scroll_offset(&self, width: f32, height: f32) -> usize {
        if self.rows.is_empty() {
            return 0;
        }
        let list_rect = popup_list_rect_for(width, height, self.preview_open, self.show_group_bar());
        let list_h = list_rect.height().max(POPUP_TEXT_ROW_SINGLE);
        let list_w = list_rect.width();
        let mut sum = 0.0;
        let mut first_fit = self.rows.len();
        for idx in (0..self.rows.len()).rev() {
            let h = self.row_height(&self.rows[idx], list_w);
            if sum > 0.0 && sum + h > list_h {
                break;
            }
            sum += h;
            first_fit = idx;
        }
        first_fit
    }

    pub fn scroll_by(&mut self, delta_rows: isize, width: f32, height: f32) -> bool {
        let max_off = self.max_scroll_offset(width, height);
        let next = (self.scroll_offset as isize + delta_rows).clamp(0, max_off as isize) as usize;
        if next != self.scroll_offset {
            self.scroll_offset = next;
            return true;
        }
        false
    }

    pub fn scroll_to_ratio(&mut self, ratio: f32, width: f32, height: f32) -> bool {
        let max_off = self.max_scroll_offset(width, height);
        let next = (ratio.clamp(0.0, 1.0) * max_off as f32).round() as usize;
        if next != self.scroll_offset {
            self.scroll_offset = next;
            return true;
        }
        false
    }

    #[must_use]
    pub fn scrollbar_metrics(&self, width: f32, height: f32) -> Option<(RectF, RectF)> {
        let max_off = self.max_scroll_offset(width, height);
        if max_off == 0 || self.rows.is_empty() {
            return None;
        }
        let list_rect = popup_list_rect_for(width, height, self.preview_open, self.show_group_bar());
        let track = RectF::new(
            list_rect.right - POPUP_SCROLLBAR_WIDTH,
            list_rect.top,
            list_rect.right,
            list_rect.bottom,
        );
        let track_h = track.height().max(1.0);
        let total = self.rows.len() as f32;
        let visible = (total - max_off as f32).max(1.0);
        let thumb_h = ((visible / total) * track_h).clamp(24.0, track_h);
        let progress = (self.scroll_offset.min(max_off) as f32) / max_off as f32;
        let thumb_top = track.top + (track_h - thumb_h) * progress;
        let thumb = RectF::new(track.left, thumb_top, track.right, thumb_top + thumb_h);
        Some((track, thumb))
    }

    pub fn move_selection(&mut self, delta: isize, width: f32, height: f32) {
        if self.rows.is_empty() {
            return;
        }
        let next = (self.selected as isize + delta).clamp(0, self.rows.len() as isize - 1);
        self.selected = next as usize;
        self.clamp_selection(width, height);
    }

    #[must_use]
    pub fn visible_thumb_ids(&self, width: f32, height: f32) -> Vec<ClipId> {
        self.visible_layout(width, height)
            .into_iter()
            .filter_map(|(idx, _)| {
                let row = &self.rows[idx];
                matches!(row.kind, ClipKind::Image | ClipKind::Video | ClipKind::Mixed)
                    .then_some(row.id)
            })
            .collect()
    }

    pub fn clear_preview_data(&mut self) {
        self.preview_clip_id = None;
        self.preview = PreviewContent::Empty;
        self.preview_text_raw = None;
        self.preview_html = None;
        self.preview_rtf = None;
        self.preview_img_dims = None;
        self.preview_formats.clear();
    }

    pub fn apply_preview_mode(&mut self) {
        self.preview = match self.preview_mode {
            PreviewMode::Auto => {
                if let Some((w, h)) = self.preview_img_dims {
                    PreviewContent::ImageMeta {
                        width: w,
                        height: h,
                    }
                } else if let Some(txt) = &self.preview_text_raw {
                    PreviewContent::Text(txt.clone())
                } else if let Some(html) = &self.preview_html {
                    PreviewContent::Text(html.clone())
                } else if let Some(rtf) = &self.preview_rtf {
                    PreviewContent::Text(rtf.clone())
                } else {
                    PreviewContent::Note("No previewable text or image format stored.".to_string())
                }
            }
            PreviewMode::Text => {
                if let Some(txt) = &self.preview_text_raw {
                    PreviewContent::Text(txt.clone())
                } else if let Some(html) = &self.preview_html {
                    PreviewContent::Text(diptych_core::html_to_plain_text(html))
                } else {
                    PreviewContent::Note("No text format stored for this clip.".to_string())
                }
            }
            PreviewMode::Html => match &self.preview_html {
                Some(html) => PreviewContent::Text(html.clone()),
                None => PreviewContent::Note("No HTML format stored for this clip.".to_string()),
            },
            PreviewMode::Rtf => match &self.preview_rtf {
                Some(rtf) => PreviewContent::Text(rtf.clone()),
                None => PreviewContent::Note("No RTF format stored for this clip.".to_string()),
            },
            PreviewMode::Image => match self.preview_img_dims {
                Some((w, h)) => PreviewContent::ImageMeta {
                    width: w,
                    height: h,
                },
                None => PreviewContent::Note("No image format stored for this clip.".to_string()),
            },
        };
    }

    #[must_use]
    pub fn preview_mode_rects(width: f32, height: f32) -> Vec<(PreviewMode, &'static str, RectF)> {
        let preview = popup_preview_rect(width, height, true);
        let mut x = preview.left + spacing::MD;
        let top = preview.top + 8.0;
        let bottom = top + 20.0;
        let mut out = Vec::with_capacity(PreviewMode::ALL.len());
        for mode in PreviewMode::ALL {
            let label = mode.label();
            let w = (label.len() as f32 * 6.8 + 14.0).max(34.0);
            if x + w <= preview.right - spacing::MD {
                out.push((mode, label, RectF::new(x, top, x + w, bottom)));
            }
            x += w + 4.0;
        }
        out
    }

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<PopupHit> {
        if !self.query.is_empty() && popup_search_clear_rect(width).contains(x, y) {
            return Some(PopupHit::SearchClear);
        }
        if popup_search_rect(width).contains(x, y) {
            return Some(PopupHit::SearchBox);
        }
        for (chip, rect) in popup_chip_rects() {
            if rect.contains(x, y) {
                return Some(PopupHit::FilterChip(chip));
            }
        }
        if popup_storage_link_rect(width, height).contains(x, y) {
            return Some(PopupHit::StorageLink);
        }
        if popup_preview_toggle_rect(width, height).contains(x, y) {
            return Some(PopupHit::PreviewToggle);
        }
        if self.preview_open {
            for (mode, _, rect) in Self::preview_mode_rects(width, height) {
                if rect.contains(x, y) {
                    return Some(PopupHit::PreviewMode(mode));
                }
            }
            if self.selected_row().is_some()
                && popup_paste_button_rect(width, height).contains(x, y)
            {
                return Some(PopupHit::PasteButton);
            }
        }
        if self.show_group_bar() {
            for (hit, _, rect) in self.group_bar_items(width) {
                if rect.contains(x, y) {
                    return Some(hit);
                }
            }
        }
        let list_rect = popup_list_rect_for(width, height, self.preview_open, self.show_group_bar());
        if let Some((track, thumb)) = self.scrollbar_metrics(width, height) {
            if thumb.contains(x, y) {
                return Some(PopupHit::ScrollbarThumb);
            }
            if track.contains(x, y) {
                return Some(PopupHit::ScrollbarTrack);
            }
        }
        if list_rect.contains(x, y) {
            for (idx, rect) in self.visible_layout(width, height) {
                if rect.contains(x, y) {
                    return Some(PopupHit::Row(idx));
                }
            }
        }
        None
    }
}

#[must_use]
pub fn popup_list_rect(width: f32, height: f32, preview_open: bool) -> RectF {
    popup_list_rect_for(width, height, preview_open, false)
}

#[must_use]
pub fn popup_list_rect_for(
    width: f32,
    height: f32,
    preview_open: bool,
    groups_bar_open: bool,
) -> RectF {
    let top = POPUP_HEADER_HEIGHT
        + if groups_bar_open {
            POPUP_GROUP_BAR_HEIGHT
        } else {
            0.0
        };
    let right = if preview_open {
        (width * 0.50).round()
    } else {
        width
    };
    RectF::new(0.0, top, right, (height - POPUP_FOOTER_HEIGHT).max(top))
}

#[must_use]
pub fn popup_preview_rect(width: f32, height: f32, preview_open: bool) -> RectF {
    let left = if preview_open {
        (width * 0.50).round()
    } else {
        width
    };
    RectF::new(
        left,
        POPUP_HEADER_HEIGHT,
        width,
        (height - POPUP_FOOTER_HEIGHT).max(POPUP_HEADER_HEIGHT),
    )
}

#[must_use]
pub fn popup_chip_rects() -> Vec<(FilterChip, RectF)> {
    let mut x = spacing::SM;
    let top = 45.0;
    let bottom = 67.0;
    FilterChip::ALL
        .into_iter()
        .map(|chip| {
            let w = (chip.label().len() as f32 * 7.0 + 14.0).max(36.0);
            let rect = RectF::new(x, top, x + w, bottom);
            x += w + 4.0;
            (chip, rect)
        })
        .collect()
}

#[must_use]
pub fn popup_paste_button_rect(width: f32, height: f32) -> RectF {
    let preview = popup_preview_rect(width, height, true);
    RectF::new(
        preview.left + spacing::MD,
        preview.bottom - spacing::MD - 32.0,
        preview.right - spacing::MD,
        preview.bottom - spacing::MD,
    )
}

#[must_use]
pub fn popup_storage_link_rect(width: f32, height: f32) -> RectF {
    RectF::new(
        width - 58.0,
        height - POPUP_FOOTER_HEIGHT,
        width - spacing::SM - 2.0,
        height,
    )
}

#[must_use]
pub fn popup_preview_toggle_rect(width: f32, height: f32) -> RectF {
    RectF::new(
        width - 134.0,
        height - POPUP_FOOTER_HEIGHT,
        width - 64.0,
        height,
    )
}

#[derive(Debug, Clone)]
pub struct StorageRow {
    pub id: ClipId,
    pub preview: String,
    pub source_app: String,
    pub kind: ClipKind,
    pub size_bytes: u64,
    pub raw_size_bytes: u64,
    pub date_label: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageSortChoice {
    #[default]
    SizeDesc,
    LastUsedDesc,
    CreatedDesc,
}

impl StorageSortChoice {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::SizeDesc => Self::LastUsedDesc,
            Self::LastUsedDesc => Self::CreatedDesc,
            Self::CreatedDesc => Self::SizeDesc,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SizeDesc => "Sort: Largest",
            Self::LastUsedDesc => "Sort: Recent",
            Self::CreatedDesc => "Sort: Newest",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StorageAgeFilter {
    #[default]
    Any,
    Older7d,
    Older30d,
}

impl StorageAgeFilter {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Any => Self::Older7d,
            Self::Older7d => Self::Older30d,
            Self::Older30d => Self::Any,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "Any age",
            Self::Older7d => "> 7 days",
            Self::Older30d => "> 30 days",
        }
    }

    #[must_use]
    pub const fn older_than_ms(self) -> Option<i64> {
        match self {
            Self::Any => None,
            Self::Older7d => Some(7 * 86_400_000),
            Self::Older30d => Some(30 * 86_400_000),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageHit {
    FilterChip(StorageChip),
    SearchBox,
    SearchClear,
    CycleAge,
    CycleSort,
    ScrollbarTrack,
    ScrollbarThumb,
    Checkbox(ClipId),
    InspectFormats(ClipId),
    SelectVisible,
    DeleteSelected,
    Undo,
}

#[derive(Debug, Default)]
pub struct StorageState {
    pub chip: StorageChip,
    pub sort: StorageSortChoice,
    pub age_filter: StorageAgeFilter,
    pub query: String,
    pub search_focused: bool,
    pub caret_visible: bool,
    pub rows: Vec<StorageRow>,
    pub selected: HashSet<ClipId>,
    pub selection_anchor: Option<usize>,
    pub expanded: Option<ClipId>,
    pub expanded_detail: String,
    pub sqlite_bytes: u64,
    pub external_blob_bytes: u64,
    pub total_clips: usize,
    pub scroll_px: f32,
    pub scrollbar_dragging: bool,
    pub scrollbar_drag_offset_y: f32,
    pub undo_count: usize,
    pub undo_bytes: u64,
    pub busy: bool,
    pub status_message: Option<String>,
    pub hovered: Option<StorageHit>,
}

impl StorageState {
    #[must_use]
    pub fn selected_summary(&self) -> (usize, u64) {
        let mut count = 0usize;
        let mut bytes = 0u64;
        for row in &self.rows {
            if self.selected.contains(&row.id) {
                count += 1;
                bytes = bytes.saturating_add(row.size_bytes);
            }
        }
        (count, bytes)
    }

    pub fn toggle_select(&mut self, id: ClipId) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.selection_anchor = self.rows.iter().position(|r| r.id == id);
    }

    pub fn select_range_to(&mut self, id: ClipId) {
        let Some(target) = self.rows.iter().position(|r| r.id == id) else {
            return;
        };
        let anchor = self.selection_anchor.unwrap_or(target).min(self.rows.len() - 1);
        self.selection_anchor = Some(anchor);
        let (lo, hi) = if anchor <= target {
            (anchor, target)
        } else {
            (target, anchor)
        };
        for row in &self.rows[lo..=hi] {
            self.selected.insert(row.id);
        }
    }

    pub fn toggle_visible(&mut self) {
        let all_selected =
            !self.rows.is_empty() && self.rows.iter().all(|r| self.selected.contains(&r.id));
        if all_selected {
            for row in &self.rows {
                self.selected.remove(&row.id);
            }
        } else {
            for row in &self.rows {
                self.selected.insert(row.id);
            }
        }
    }

    #[must_use]
    pub fn visible_thumb_ids(&self, width: f32, height: f32) -> Vec<ClipId> {
        self.row_layout(width, height)
            .into_iter()
            .filter_map(|(idx, _, _, _)| {
                let row = &self.rows[idx];
                matches!(row.kind, ClipKind::Image | ClipKind::Video | ClipKind::Mixed)
                    .then_some(row.id)
            })
            .collect()
    }

    #[must_use]
    pub fn row_layout(&self, width: f32, height: f32) -> Vec<(usize, RectF, RectF, RectF)> {
        let list_top = STORAGE_SUMMARY_HEIGHT + STORAGE_FILTER_HEIGHT;
        let list_bottom = (height - STORAGE_FOOTER_HEIGHT).max(list_top);
        let mut y = list_top - self.scroll_px;
        let mut out = Vec::new();
        for (idx, row) in self.rows.iter().enumerate() {
            let h = STORAGE_ROW_HEIGHT
                + if self.expanded == Some(row.id) {
                    STORAGE_EXPANDED_EXTRA
                } else {
                    0.0
                };
            if y + h >= list_top && y <= list_bottom {
                let row_rect = RectF::new(0.0, y, width, y + h);
                let check_rect = RectF::new(spacing::MD, y + 18.0, spacing::MD + 22.0, y + 40.0);
                let inspect_rect = RectF::new(width - 235.0, y + 16.0, width - 115.0, y + 42.0);
                out.push((idx, row_rect, check_rect, inspect_rect));
            }
            y += h;
        }
        out
    }

    #[must_use]
    pub fn content_height(&self) -> f32 {
        self.rows
            .iter()
            .map(|r| {
                STORAGE_ROW_HEIGHT
                    + if self.expanded == Some(r.id) {
                        STORAGE_EXPANDED_EXTRA
                    } else {
                        0.0
                    }
            })
            .sum()
    }

    #[must_use]
    pub fn max_scroll_px(&self, height: f32) -> f32 {
        let list_h = (height - STORAGE_SUMMARY_HEIGHT - STORAGE_FILTER_HEIGHT - STORAGE_FOOTER_HEIGHT).max(0.0);
        (self.content_height() - list_h).max(0.0)
    }

    pub fn scroll_to_ratio(&mut self, ratio: f32, height: f32) -> bool {
        let max_px = self.max_scroll_px(height);
        let next = (ratio.clamp(0.0, 1.0) * max_px).round();
        if (next - self.scroll_px).abs() > 0.5 {
            self.scroll_px = next;
            return true;
        }
        false
    }

    #[must_use]
    pub fn scrollbar_metrics(&self, width: f32, height: f32) -> Option<(RectF, RectF)> {
        let list_top = STORAGE_SUMMARY_HEIGHT + STORAGE_FILTER_HEIGHT;
        let list_bottom = (height - STORAGE_FOOTER_HEIGHT).max(list_top);
        let track_h = list_bottom - list_top;
        let total_h = self.content_height();
        let max_px = (total_h - track_h).max(0.0);
        if max_px <= 1.0 || track_h <= 1.0 {
            return None;
        }
        let track = RectF::new(width - POPUP_SCROLLBAR_WIDTH, list_top, width, list_bottom);
        let thumb_h = ((track_h / total_h) * track_h).clamp(28.0, track_h);
        let progress = (self.scroll_px / max_px).clamp(0.0, 1.0);
        let thumb_top = list_top + (track_h - thumb_h) * progress;
        Some((track, RectF::new(track.left, thumb_top, track.right, thumb_top + thumb_h)))
    }

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<StorageHit> {
        for (chip, rect) in storage_chip_rects() {
            if rect.contains(x, y) {
                return Some(StorageHit::FilterChip(chip));
            }
        }
        if !self.query.is_empty() && storage_search_clear_rect(width).contains(x, y) {
            return Some(StorageHit::SearchClear);
        }
        if storage_search_rect(width).contains(x, y) {
            return Some(StorageHit::SearchBox);
        }
        if storage_age_rect(width).contains(x, y) {
            return Some(StorageHit::CycleAge);
        }
        if storage_sort_rect(width).contains(x, y) {
            return Some(StorageHit::CycleSort);
        }
        if storage_delete_button_rect(width, height).contains(x, y) && !self.selected.is_empty() {
            return Some(StorageHit::DeleteSelected);
        }
        if storage_select_visible_rect(width, height).contains(x, y) {
            return Some(StorageHit::SelectVisible);
        }
        if self.undo_count > 0 && storage_undo_button_rect(width, height).contains(x, y) {
            return Some(StorageHit::Undo);
        }
        if let Some((track, thumb)) = self.scrollbar_metrics(width, height) {
            if thumb.contains(x, y) {
                return Some(StorageHit::ScrollbarThumb);
            }
            if track.contains(x, y) {
                return Some(StorageHit::ScrollbarTrack);
            }
        }
        let list_top = STORAGE_SUMMARY_HEIGHT + STORAGE_FILTER_HEIGHT;
        let list_bottom = (height - STORAGE_FOOTER_HEIGHT).max(list_top);
        if y < list_top || y > list_bottom {
            return None;
        }
        for (idx, row_rect, check_rect, inspect_rect) in self.row_layout(width, height) {
            if !row_rect.contains(x, y) {
                continue;
            }
            let id = self.rows[idx].id;
            if inspect_rect.contains(x, y) {
                return Some(StorageHit::InspectFormats(id));
            }
            if check_rect.contains(x, y) || x < width - 115.0 {
                return Some(StorageHit::Checkbox(id));
            }
        }
        None
    }

    #[must_use]
    pub fn footer_tally_text(&self) -> String {
        let (count, bytes) = self.selected_summary();
        format!("Selected: {count}  ·  {}", format_bytes(bytes))
    }
}

#[must_use]
pub fn storage_chip_rects() -> Vec<(StorageChip, RectF)> {
    let mut x = spacing::MD;
    let top = STORAGE_SUMMARY_HEIGHT + 9.0;
    let bottom = STORAGE_SUMMARY_HEIGHT + 35.0;
    StorageChip::ALL
        .into_iter()
        .map(|chip| {
            let w = (chip.label().len() as f32 * 7.6 + 24.0).max(52.0);
            let rect = RectF::new(x, top, x + w, bottom);
            x += w + spacing::SM - 2.0;
            (chip, rect)
        })
        .collect()
}

#[must_use]
pub fn storage_delete_button_rect(width: f32, height: f32) -> RectF {
    let top = height - STORAGE_FOOTER_HEIGHT + 11.0;
    RectF::new(
        width - spacing::MD - 134.0,
        top,
        width - spacing::MD,
        top + 32.0,
    )
}

#[must_use]
pub fn storage_select_visible_rect(width: f32, height: f32) -> RectF {
    let top = height - STORAGE_FOOTER_HEIGHT + 11.0;
    RectF::new(
        width - spacing::MD - 134.0 - spacing::SM - 114.0,
        top,
        width - spacing::MD - 134.0 - spacing::SM,
        top + 32.0,
    )
}

#[must_use]
pub fn storage_sort_rect(width: f32) -> RectF {
    let top = STORAGE_SUMMARY_HEIGHT + 9.0;
    let bottom = STORAGE_SUMMARY_HEIGHT + 35.0;
    RectF::new(width - spacing::MD - 102.0, top, width - spacing::MD, bottom)
}

#[must_use]
pub fn storage_age_rect(width: f32) -> RectF {
    let sort = storage_sort_rect(width);
    RectF::new(sort.left - 8.0 - 78.0, sort.top, sort.left - 8.0, sort.bottom)
}

#[must_use]
pub fn storage_search_rect(width: f32) -> RectF {
    let age = storage_age_rect(width);
    let left = (age.left - 8.0 - 200.0).max(408.0);
    RectF::new(left, age.top, (age.left - 8.0).max(left + 60.0), age.bottom)
}

#[must_use]
pub fn storage_search_clear_rect(width: f32) -> RectF {
    let sr = storage_search_rect(width);
    RectF::new(sr.right - 22.0, sr.top + 2.0, sr.right - 2.0, sr.bottom - 2.0)
}

pub const COMPARE_WIDTH: f32 = 600.0;
pub const COMPARE_HEIGHT: f32 = 440.0;
pub const COMPARE_HEADER_HEIGHT: f32 = 46.0;
pub const COMPARE_LINE_HEIGHT: f32 = 20.0;

pub const TOOLTIP_MIN_WIDTH: f32 = 180.0;
pub const TOOLTIP_MAX_WIDTH: f32 = 300.0;
pub const TOOLTIP_MIN_HEIGHT: f32 = 56.0;
pub const TOOLTIP_MAX_IMAGE_W: f32 = 280.0;
pub const TOOLTIP_MAX_IMAGE_H: f32 = 190.0;
pub const TOOLTIP_MAX_TEXT_H: f32 = 180.0;
pub const TOOLTIP_FOOTER_HEIGHT: f32 = 22.0;
pub const TOOLTIP_PAD: f32 = 8.0;

#[derive(Debug, Clone, Default)]
pub struct TooltipState {
    pub clip_id: Option<ClipId>,
    pub text: Option<String>,
    pub img_dims: Option<(u32, u32)>,
    pub footer: String,
}

#[derive(Debug, Clone, Default)]
pub struct CompareState {
    pub left_label: String,
    pub right_label: String,
    pub lines: Vec<crate::diff::DiffLine>,
    pub added: usize,
    pub removed: usize,
    pub scroll_px: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertiesHit {
    TogglePin,
    CycleGroup,
    TextInput,
    Cancel,
    Save,
    SaveAndPaste,
}

#[derive(Debug, Clone, Default)]
pub struct PropertiesState {
    pub clip_id: Option<ClipId>,
    pub kind_label: String,
    pub source_app: String,
    pub age_label: String,
    pub stored_bytes: u64,
    pub raw_bytes: u64,
    pub formats_text: String,
    pub pinned: bool,
    pub group_id: Option<GroupId>,
    pub groups: Vec<PopupGroup>,
    pub editable_text: Option<String>,
    pub editing_text: bool,
    pub caret_visible: bool,
    pub hovered: Option<PropertiesHit>,
    pub status: Option<String>,
}

impl PropertiesState {
    #[must_use]
    pub fn group_label(&self) -> String {
        match self.group_id {
            Some(gid) => self
                .groups
                .iter()
                .find(|g| g.id == gid)
                .map_or_else(|| "Group: None".to_string(), |g| format!("Group: {}", g.name)),
            None => "Group: None".to_string(),
        }
    }

    pub fn cycle_group(&mut self) {
        if self.groups.is_empty() {
            self.group_id = None;
            return;
        }
        self.group_id = match self.group_id {
            None => Some(self.groups[0].id),
            Some(cur) => {
                let next = self
                    .groups
                    .iter()
                    .position(|g| g.id == cur)
                    .map(|i| i + 1);
                match next {
                    Some(i) if i < self.groups.len() => Some(self.groups[i].id),
                    _ => None,
                }
            }
        };
    }

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<PropertiesHit> {
        if properties_pin_rect().contains(x, y) {
            return Some(PropertiesHit::TogglePin);
        }
        if properties_group_rect(width).contains(x, y) {
            return Some(PropertiesHit::CycleGroup);
        }
        if self.editable_text.is_some() && properties_text_rect(width, height).contains(x, y) {
            return Some(PropertiesHit::TextInput);
        }
        if properties_cancel_rect(width, height).contains(x, y) {
            return Some(PropertiesHit::Cancel);
        }
        if properties_save_rect(width, height).contains(x, y) {
            return Some(PropertiesHit::Save);
        }
        if properties_save_paste_rect(width, height).contains(x, y) {
            return Some(PropertiesHit::SaveAndPaste);
        }
        None
    }
}

#[must_use]
pub fn properties_pin_rect() -> RectF {
    RectF::new(spacing::LG, 108.0, 124.0, 134.0)
}

#[must_use]
pub fn properties_group_rect(width: f32) -> RectF {
    RectF::new(134.0, 108.0, (width - spacing::LG).max(240.0), 134.0)
}

#[must_use]
pub fn properties_text_rect(width: f32, height: f32) -> RectF {
    RectF::new(
        spacing::LG,
        204.0,
        (width - spacing::LG).max(240.0),
        (height - PROPERTIES_FOOTER_HEIGHT - 12.0).max(260.0),
    )
}

#[must_use]
pub fn properties_save_paste_rect(width: f32, height: f32) -> RectF {
    let top = height - PROPERTIES_FOOTER_HEIGHT + 8.0;
    RectF::new(width - spacing::LG - 114.0, top, width - spacing::LG, top + 32.0)
}

#[must_use]
pub fn properties_save_rect(width: f32, height: f32) -> RectF {
    let sp = properties_save_paste_rect(width, height);
    RectF::new(sp.left - 8.0 - 72.0, sp.top, sp.left - 8.0, sp.bottom)
}

#[must_use]
pub fn properties_cancel_rect(width: f32, height: f32) -> RectF {
    let save = properties_save_rect(width, height);
    RectF::new(save.left - 8.0 - 72.0, save.top, save.left - 8.0, save.bottom)
}

#[must_use]
pub fn storage_undo_button_rect(width: f32, height: f32) -> RectF {
    let top = height - STORAGE_FOOTER_HEIGHT - 36.0;
    RectF::new(
        width - spacing::MD - 96.0,
        top + 5.0,
        width - spacing::MD,
        top + 31.0,
    )
}

pub const SETTINGS_WIDTH: f32 = 640.0;
pub const SETTINGS_HEIGHT: f32 = 560.0;
pub const SETTINGS_HEADER_HEIGHT: f32 = 48.0;
pub const SETTINGS_TAB_HEIGHT: f32 = 38.0;
pub const SETTINGS_FOOTER_HEIGHT: f32 = 48.0;

pub const MAX_CLIP_PRESETS: [Option<usize>; 5] = [
    Some(5_000),
    Some(10_000),
    Some(25_000),
    Some(50_000),
    None,
];
pub const MAX_BYTES_PRESETS: [Option<u64>; 5] = [
    Some(512 * 1024 * 1024),
    Some(1024 * 1024 * 1024),
    Some(2 * 1024 * 1024 * 1024),
    Some(5 * 1024 * 1024 * 1024),
    None,
];
pub const MAX_AGE_PRESETS: [Option<u64>; 5] = [None, Some(7), Some(30), Some(90), Some(365)];
pub const FONT_FAMILY_PRESETS: [&str; 8] = [
    "Segoe UI",
    "Segoe UI Variable",
    "Cascadia Mono",
    "Consolas",
    "Calibri",
    "Arial",
    "Tahoma",
    "Verdana",
];
pub const FONT_SIZE_PRESETS: [f32; 5] = [12.0, 13.0, 14.0, 15.0, 16.0];
pub const TYPES_VISIBLE_ROWS: usize = 8;
pub const PER_APP_VISIBLE_ROWS: usize = 7;
pub const POPUP_KEY_COUNT: usize = 18;

pub const PER_APP_PRESETS: [(&str, &str); 3] = [
    ("WindowsTerminal.exe", "Ctrl+Shift+V"),
    ("cmd.exe", "Shift+Insert"),
    ("powershell.exe", "Ctrl+Shift+V"),
];

pub const POPUP_KEY_LABELS: [&str; POPUP_KEY_COUNT] = [
    "Toggle Preview",
    "Paste Plain",
    "Special Paste",
    "Paste Format",
    "Compare Clips",
    "Properties / Edit",
    "Groups Strip",
    "Move to Group",
    "New Group (Sel)",
    "New Group",
    "Pin / Unpin",
    "Export Clip",
    "Copy Only",
    "Select All",
    "Undo Delete",
    "Delete Clip",
    "Keep on Top",
    "Storage Manager",
];

pub const DEFAULT_POPUP_KEYS: [&str; POPUP_KEY_COUNT] = [
    "F3",
    "Shift+Enter",
    "Alt+P",
    "Alt+F",
    "Alt+D",
    "Alt+Enter",
    "Ctrl+G",
    "Ctrl+M",
    "F7",
    "Ctrl+F7",
    "Ctrl+P",
    "Ctrl+S",
    "Ctrl+C",
    "Ctrl+A",
    "Ctrl+Z",
    "Delete",
    "Ctrl+Space",
    "",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortcutsPage {
    #[default]
    Main,
    PerAppPaste,
    QuickPasteKeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Shortcuts,
    CopyBuffers,
    Types,
    StatsAbout,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Shortcuts,
        Self::CopyBuffers,
        Self::Types,
        Self::StatsAbout,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::CopyBuffers => "Copy Buffers",
            Self::Types => "Supported Types",
            Self::StatsAbout => "Stats & About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeySlot {
    PrimaryActivate,
    ExtraActivate(usize),
    TextOnlyPaste,
    SaveClipboard,
    CopyAndSave,
    LastTen(usize),
    BufferCopy(usize),
    BufferPaste(usize),
    BufferCut(usize),
    PerAppDraft,
    PopupKey(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    IncludedApps,
    ExcludedApps,
    CustomFormat,
    PerAppExe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlacementChoice {
    #[default]
    Caret,
    Cursor,
    Center,
    Previous,
}

impl PlacementChoice {
    pub const ALL: [Self; 4] = [Self::Caret, Self::Cursor, Self::Center, Self::Previous];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Caret => "Caret",
            Self::Cursor => "Cursor",
            Self::Center => "Center",
            Self::Previous => "Previous",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsHit {
    Tab(SettingsTab),
    HotkeySlot(HotkeySlot),
    HotkeyWin(HotkeySlot),
    Theme(crate::theme::ThemeMode),
    Placement(PlacementChoice),
    ToggleAutostart,
    ToggleStartMenu,
    ToggleHideOnHotkey,
    TogglePasteAfterSelect,
    ToggleUpdateOrderOnPaste,
    ToggleLastTenSendPaste,
    ToggleLastTenUpdateOrder,
    ToggleLastTenUseGroup,
    OpenPerAppPaste,
    OpenQuickPasteKeys,
    BackToShortcuts,
    PerAppExeInput,
    AddPerAppPaste,
    RemovePerAppPaste(usize),
    ApplyPerAppPreset(usize),
    ToggleShowSlotNumbers,
    ToggleEnableCtrlNumPaste,
    ResetQuickPasteKeys,
    CycleMaxClips,
    CycleMaxBytes,
    CycleMaxAge,
    CycleFontFamily,
    CycleFontSize,
    ResetFont,
    BrowseDbFolder,
    ResetDbFolder,
    IncludedAppsInput,
    ExcludedAppsInput,
    CustomFormatInput,
    AddCustomFormat,
    RemoveCustomFormat(usize),
    RefreshClipboardFormats,
    AddClipboardFormat(usize),
    RefreshStats,
    ResetTripOdometer,
    Cancel,
    Save,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsState {
    pub active_tab: SettingsTab,
    pub shortcuts_page: ShortcutsPage,
    pub hotkey_label: String,
    pub extra_activate_hotkeys: [String; 2],
    pub text_only_paste_hotkey: String,
    pub save_clipboard_hotkey: String,
    pub copy_and_save_hotkey: String,
    pub last_ten_hotkeys: [String; 10],
    pub last_ten_send_paste: bool,
    pub last_ten_update_order: bool,
    pub last_ten_use_active_group: bool,
    pub per_app_entries: Vec<(String, String)>,
    pub per_app_exe_draft: String,
    pub per_app_combo_draft: String,
    pub popup_keys: [String; POPUP_KEY_COUNT],
    pub show_slot_numbers: bool,
    pub enable_ctrl_num_paste: bool,
    pub buffer_hotkeys: [[String; 3]; 3],
    pub buffer_filled: [bool; 3],
    pub recording_slot: Option<HotkeySlot>,
    pub recording_live_label: String,
    pub recording_win: bool,
    pub hotkey_error: Option<String>,
    pub theme: crate::theme::ThemeMode,
    pub placement: PlacementChoice,
    pub font_family: String,
    pub font_size: f32,
    pub autostart: bool,
    pub show_in_start_menu: bool,
    pub hide_on_hotkey_if_visible: bool,
    pub paste_after_select: bool,
    pub update_order_on_paste: bool,
    pub max_clips: Option<usize>,
    pub max_total_bytes: Option<u64>,
    pub max_age_days: Option<u64>,
    pub data_dir_override: Option<String>,
    pub active_db_path: String,
    pub db_dir_changed: bool,
    pub included_apps: String,
    pub excluded_apps: String,
    pub custom_formats: Vec<String>,
    pub custom_format_draft: String,
    pub live_clipboard_formats: Vec<String>,
    pub stats_clip_count: usize,
    pub stats_pinned_count: usize,
    pub stats_group_count: usize,
    pub stats_sqlite_bytes: u64,
    pub stats_external_bytes: u64,
    pub stats_external_files: usize,
    pub stats_copies: u64,
    pub stats_pastes: u64,
    pub stats_trip_copies: u64,
    pub stats_trip_pastes: u64,
    pub app_version: String,
    pub active_field: Option<SettingsField>,
    pub caret_visible: bool,
    pub hovered: Option<SettingsHit>,
    pub config_path: String,
}

impl SettingsState {
    #[must_use]
    pub fn is_recording(&self) -> bool {
        self.recording_slot.is_some()
    }

    #[must_use]
    pub fn slot_value(&self, slot: HotkeySlot) -> &str {
        match slot {
            HotkeySlot::PrimaryActivate => &self.hotkey_label,
            HotkeySlot::ExtraActivate(i) => {
                self.extra_activate_hotkeys.get(i).map_or("", String::as_str)
            }
            HotkeySlot::TextOnlyPaste => &self.text_only_paste_hotkey,
            HotkeySlot::SaveClipboard => &self.save_clipboard_hotkey,
            HotkeySlot::CopyAndSave => &self.copy_and_save_hotkey,
            HotkeySlot::LastTen(i) => self.last_ten_hotkeys.get(i).map_or("", String::as_str),
            HotkeySlot::BufferCopy(b) => self
                .buffer_hotkeys
                .get(b)
                .map_or("", |arr| arr[0].as_str()),
            HotkeySlot::BufferPaste(b) => self
                .buffer_hotkeys
                .get(b)
                .map_or("", |arr| arr[1].as_str()),
            HotkeySlot::BufferCut(b) => self
                .buffer_hotkeys
                .get(b)
                .map_or("", |arr| arr[2].as_str()),
            HotkeySlot::PerAppDraft => &self.per_app_combo_draft,
            HotkeySlot::PopupKey(i) => self.popup_keys.get(i).map_or("", String::as_str),
        }
    }

    pub fn set_slot_value(&mut self, slot: HotkeySlot, value: String) {
        match slot {
            HotkeySlot::PrimaryActivate => self.hotkey_label = value,
            HotkeySlot::ExtraActivate(i) => {
                if let Some(s) = self.extra_activate_hotkeys.get_mut(i) {
                    *s = value;
                }
            }
            HotkeySlot::TextOnlyPaste => self.text_only_paste_hotkey = value,
            HotkeySlot::SaveClipboard => self.save_clipboard_hotkey = value,
            HotkeySlot::CopyAndSave => self.copy_and_save_hotkey = value,
            HotkeySlot::LastTen(i) => {
                if let Some(s) = self.last_ten_hotkeys.get_mut(i) {
                    *s = value;
                }
            }
            HotkeySlot::BufferCopy(b) => {
                if let Some(arr) = self.buffer_hotkeys.get_mut(b) {
                    arr[0] = value;
                }
            }
            HotkeySlot::BufferPaste(b) => {
                if let Some(arr) = self.buffer_hotkeys.get_mut(b) {
                    arr[1] = value;
                }
            }
            HotkeySlot::BufferCut(b) => {
                if let Some(arr) = self.buffer_hotkeys.get_mut(b) {
                    arr[2] = value;
                }
            }
            HotkeySlot::PerAppDraft => self.per_app_combo_draft = value,
            HotkeySlot::PopupKey(i) => {
                if let Some(s) = self.popup_keys.get_mut(i) {
                    *s = value;
                }
            }
        }
    }

    pub fn upsert_per_app_paste(&mut self, exe: &str, combo: &str) -> bool {
        let exe = exe.trim();
        let combo = combo.trim();
        if exe.is_empty() || combo.is_empty() {
            return false;
        }
        if let Some(existing) = self
            .per_app_entries
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(exe))
        {
            existing.0 = exe.to_string();
            existing.1 = combo.to_string();
        } else {
            self.per_app_entries.push((exe.to_string(), combo.to_string()));
        }
        self.per_app_entries
            .sort_by_key(|(k, _)| k.to_ascii_lowercase());
        true
    }

    pub fn reset_popup_keys(&mut self) {
        self.popup_keys = std::array::from_fn(|i| DEFAULT_POPUP_KEYS[i].to_string());
        self.show_slot_numbers = true;
        self.enable_ctrl_num_paste = true;
    }

    #[must_use]
    pub fn slot_has_win(&self, slot: HotkeySlot) -> bool {
        if self.recording_slot == Some(slot) {
            return self.recording_win;
        }
        self.slot_value(slot)
            .split('+')
            .any(|tok| tok.trim().eq_ignore_ascii_case("win"))
    }

    pub fn cycle_max_clips(&mut self) {
        let next = MAX_CLIP_PRESETS
            .iter()
            .position(|&p| p == self.max_clips)
            .map_or(0, |i| (i + 1) % MAX_CLIP_PRESETS.len());
        self.max_clips = MAX_CLIP_PRESETS[next];
    }

    pub fn cycle_max_bytes(&mut self) {
        let next = MAX_BYTES_PRESETS
            .iter()
            .position(|&p| p == self.max_total_bytes)
            .map_or(0, |i| (i + 1) % MAX_BYTES_PRESETS.len());
        self.max_total_bytes = MAX_BYTES_PRESETS[next];
    }

    pub fn cycle_max_age(&mut self) {
        let next = MAX_AGE_PRESETS
            .iter()
            .position(|&p| p == self.max_age_days)
            .map_or(0, |i| (i + 1) % MAX_AGE_PRESETS.len());
        self.max_age_days = MAX_AGE_PRESETS[next];
    }

    pub fn cycle_font_family(&mut self) {
        let current = if self.font_family.trim().is_empty() {
            FONT_FAMILY_PRESETS[0]
        } else {
            self.font_family.trim()
        };
        let next = FONT_FAMILY_PRESETS
            .iter()
            .position(|&f| f.eq_ignore_ascii_case(current))
            .map_or(0, |i| (i + 1) % FONT_FAMILY_PRESETS.len());
        self.font_family = FONT_FAMILY_PRESETS[next].to_string();
    }

    pub fn cycle_font_size(&mut self) {
        let cur = if self.font_size <= 0.0 {
            13.0
        } else {
            self.font_size
        };
        let next = FONT_SIZE_PRESETS
            .iter()
            .position(|&s| (s - cur).abs() < 0.25)
            .map_or(0, |i| (i + 1) % FONT_SIZE_PRESETS.len());
        self.font_size = FONT_SIZE_PRESETS[next];
    }

    pub fn reset_font(&mut self) {
        self.font_family = FONT_FAMILY_PRESETS[0].to_string();
        self.font_size = 13.0;
    }

    pub fn add_custom_format(&mut self, name: &str) -> bool {
        let trimmed = name.trim();
        if trimmed.is_empty()
            || self
                .custom_formats
                .iter()
                .any(|f| f.eq_ignore_ascii_case(trimmed))
        {
            return false;
        }
        self.custom_formats.push(trimmed.to_string());
        true
    }

    #[must_use]
    pub fn font_family_label(&self) -> String {
        let name = if self.font_family.trim().is_empty() {
            FONT_FAMILY_PRESETS[0]
        } else {
            self.font_family.trim()
        };
        format!("Font: {name}")
    }

    #[must_use]
    pub fn font_size_label(&self) -> String {
        let sz = if self.font_size <= 0.0 {
            13.0
        } else {
            self.font_size
        };
        format!("Size: {:.0} pt", sz)
    }

    #[must_use]
    pub fn db_folder_display(&self) -> &str {
        if let Some(dir) = self.data_dir_override.as_deref().filter(|s| !s.is_empty()) {
            dir
        } else if !self.active_db_path.is_empty() {
            &self.active_db_path
        } else {
            "(Default AppData\\Local\\Diptych)"
        }
    }

    #[must_use]
    pub fn max_clips_label(&self) -> String {
        match self.max_clips {
            Some(n) => format!("Max clips: {n}"),
            None => "Max clips: Unlimited".to_string(),
        }
    }

    #[must_use]
    pub fn max_bytes_label(&self) -> String {
        match self.max_total_bytes {
            Some(b) => format!("Max storage: {}", format_bytes(b)),
            None => "Max storage: Unlimited".to_string(),
        }
    }

    #[must_use]
    pub fn max_age_label(&self) -> String {
        match self.max_age_days {
            Some(d) => format!("Expire: {d} days"),
            None => "Expire: Never".to_string(),
        }
    }

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<SettingsHit> {
        for (tab, rect) in settings_tab_rects(width) {
            if rect.contains(x, y) {
                return Some(SettingsHit::Tab(tab));
            }
        }
        if settings_cancel_rect(width, height).contains(x, y) {
            return Some(SettingsHit::Cancel);
        }
        if settings_save_rect(width, height).contains(x, y) {
            return Some(SettingsHit::Save);
        }

        match self.active_tab {
            SettingsTab::General => {
                for (mode, rect) in settings_theme_rects() {
                    if rect.contains(x, y) {
                        return Some(SettingsHit::Theme(mode));
                    }
                }
                for (choice, rect) in settings_placement_rects() {
                    if rect.contains(x, y) {
                        return Some(SettingsHit::Placement(choice));
                    }
                }
                if settings_font_family_rect().contains(x, y) {
                    return Some(SettingsHit::CycleFontFamily);
                }
                if settings_font_size_rect().contains(x, y) {
                    return Some(SettingsHit::CycleFontSize);
                }
                if settings_font_reset_rect().contains(x, y) {
                    return Some(SettingsHit::ResetFont);
                }
                let toggles = [
                    (settings_toggle_rect(0, width), SettingsHit::ToggleAutostart),
                    (settings_toggle_rect(1, width), SettingsHit::ToggleHideOnHotkey),
                    (settings_toggle_rect(2, width), SettingsHit::TogglePasteAfterSelect),
                    (settings_toggle_rect(3, width), SettingsHit::ToggleUpdateOrderOnPaste),
                ];
                for (rect, hit) in toggles {
                    if rect.contains(x, y) {
                        return Some(hit);
                    }
                }
                if settings_max_clips_rect(width).contains(x, y) {
                    return Some(SettingsHit::CycleMaxClips);
                }
                if settings_max_bytes_rect(width).contains(x, y) {
                    return Some(SettingsHit::CycleMaxBytes);
                }
                if settings_max_age_rect(width).contains(x, y) {
                    return Some(SettingsHit::CycleMaxAge);
                }
                if settings_db_browse_rect(width).contains(x, y) {
                    return Some(SettingsHit::BrowseDbFolder);
                }
                if settings_db_reset_rect(width).contains(x, y) {
                    return Some(SettingsHit::ResetDbFolder);
                }
                if settings_included_rect(width).contains(x, y) {
                    return Some(SettingsHit::IncludedAppsInput);
                }
                if settings_excluded_rect(width).contains(x, y) {
                    return Some(SettingsHit::ExcludedAppsInput);
                }
                if settings_start_menu_rect().contains(x, y) {
                    return Some(SettingsHit::ToggleStartMenu);
                }
            }
            SettingsTab::Shortcuts => match self.shortcuts_page {
                ShortcutsPage::Main => {
                    for (slot, box_rect, win_rect) in settings_shortcut_slots(width) {
                        if box_rect.contains(x, y) {
                            return Some(SettingsHit::HotkeySlot(slot));
                        }
                        if win_rect.contains(x, y) {
                            return Some(SettingsHit::HotkeyWin(slot));
                        }
                    }
                    let checks = [
                        (
                            settings_last_ten_check_rect(0, width),
                            SettingsHit::ToggleLastTenSendPaste,
                        ),
                        (
                            settings_last_ten_check_rect(1, width),
                            SettingsHit::ToggleLastTenUpdateOrder,
                        ),
                        (
                            settings_last_ten_check_rect(2, width),
                            SettingsHit::ToggleLastTenUseGroup,
                        ),
                    ];
                    for (rect, hit) in checks {
                        if rect.contains(x, y) {
                            return Some(hit);
                        }
                    }
                    if settings_per_app_open_rect().contains(x, y) {
                        return Some(SettingsHit::OpenPerAppPaste);
                    }
                    if settings_popup_keys_open_rect().contains(x, y) {
                        return Some(SettingsHit::OpenQuickPasteKeys);
                    }
                }
                ShortcutsPage::PerAppPaste => {
                    if settings_subpage_back_rect().contains(x, y) {
                        return Some(SettingsHit::BackToShortcuts);
                    }
                    if settings_per_app_exe_rect(width).contains(x, y) {
                        return Some(SettingsHit::PerAppExeInput);
                    }
                    if settings_per_app_combo_rect(width).contains(x, y) {
                        return Some(SettingsHit::HotkeySlot(HotkeySlot::PerAppDraft));
                    }
                    if settings_per_app_add_rect(width).contains(x, y) {
                        return Some(SettingsHit::AddPerAppPaste);
                    }
                    for (idx, rect) in settings_per_app_preset_rects() {
                        if rect.contains(x, y) {
                            return Some(SettingsHit::ApplyPerAppPreset(idx));
                        }
                    }
                    for (idx, rect) in
                        settings_per_app_remove_rects(width, self.per_app_entries.len())
                    {
                        if rect.contains(x, y) {
                            return Some(SettingsHit::RemovePerAppPaste(idx));
                        }
                    }
                }
                ShortcutsPage::QuickPasteKeys => {
                    if settings_subpage_back_rect().contains(x, y) {
                        return Some(SettingsHit::BackToShortcuts);
                    }
                    if settings_popup_keys_reset_rect(width).contains(x, y) {
                        return Some(SettingsHit::ResetQuickPasteKeys);
                    }
                    if settings_popup_keys_check_rect(0, width).contains(x, y) {
                        return Some(SettingsHit::ToggleShowSlotNumbers);
                    }
                    if settings_popup_keys_check_rect(1, width).contains(x, y) {
                        return Some(SettingsHit::ToggleEnableCtrlNumPaste);
                    }
                    for (idx, rect) in settings_popup_key_slots(width) {
                        if rect.contains(x, y) {
                            return Some(SettingsHit::HotkeySlot(HotkeySlot::PopupKey(idx)));
                        }
                    }
                }
            },
            SettingsTab::CopyBuffers => {
                for (slot, box_rect, win_rect) in settings_buffer_slots(width) {
                    if box_rect.contains(x, y) {
                        return Some(SettingsHit::HotkeySlot(slot));
                    }
                    if win_rect.contains(x, y) {
                        return Some(SettingsHit::HotkeyWin(slot));
                    }
                }
            }
            SettingsTab::Types => {
                if settings_custom_fmt_input_rect(width).contains(x, y) {
                    return Some(SettingsHit::CustomFormatInput);
                }
                if settings_custom_fmt_add_rect(width).contains(x, y) {
                    return Some(SettingsHit::AddCustomFormat);
                }
                if settings_clip_fmt_refresh_rect(width).contains(x, y) {
                    return Some(SettingsHit::RefreshClipboardFormats);
                }
                for (idx, remove_rect) in
                    settings_custom_fmt_remove_rects(width, self.custom_formats.len())
                {
                    if remove_rect.contains(x, y) {
                        return Some(SettingsHit::RemoveCustomFormat(idx));
                    }
                }
                for (idx, add_rect) in
                    settings_clip_fmt_add_rects(width, self.live_clipboard_formats.len())
                {
                    if add_rect.contains(x, y) {
                        return Some(SettingsHit::AddClipboardFormat(idx));
                    }
                }
            }
            SettingsTab::StatsAbout => {
                if settings_stats_refresh_rect(width).contains(x, y) {
                    return Some(SettingsHit::RefreshStats);
                }
                if settings_stats_reset_trip_rect(width).contains(x, y) {
                    return Some(SettingsHit::ResetTripOdometer);
                }
            }
        }
        None
    }
}

#[must_use]
pub fn popup_search_rect(width: f32) -> RectF {
    RectF::new(spacing::SM + 32.0, 7.0, width - spacing::SM - 2.0, 37.0)
}

#[must_use]
pub fn popup_search_clear_rect(width: f32) -> RectF {
    let sr = popup_search_rect(width);
    RectF::new(sr.right - 26.0, sr.top + 4.0, sr.right - 4.0, sr.bottom - 4.0)
}

#[must_use]
pub fn popup_search_text_rect(width: f32, has_query: bool, always_on_top: bool) -> RectF {
    let sr = popup_search_rect(width);
    let right_pad = match (has_query, always_on_top) {
        (true, true) => 68.0,
        (true, false) => 30.0,
        (false, true) => 46.0,
        (false, false) => 10.0,
    };
    let left = sr.left + 10.0;
    let right = (sr.right - right_pad).max(left + 10.0);
    RectF::new(left, sr.top, right, sr.bottom)
}

#[must_use]
pub fn is_popup_header_drag(width: f32, x: f32, y: f32) -> bool {
    if !(0.0..=POPUP_HEADER_HEIGHT).contains(&y) {
        return false;
    }
    if popup_search_rect(width).contains(x, y) {
        return false;
    }
    !popup_chip_rects().into_iter().any(|(_, r)| r.contains(x, y))
}

#[must_use]
pub fn settings_tab_rects(width: f32) -> [(SettingsTab, RectF); 5] {
    let top = SETTINGS_HEADER_HEIGHT + 6.0;
    let bottom = SETTINGS_HEADER_HEIGHT + SETTINGS_TAB_HEIGHT - 6.0;
    let mut x = spacing::LG;
    let avail = (width - spacing::LG * 2.0).max(400.0);
    let widths = [74.0, 84.0, 104.0, 126.0, 112.0];
    let total_w: f32 = widths.iter().sum::<f32>() + 4.0 * 6.0;
    let scale = if total_w > avail { avail / total_w } else { 1.0 };
    let mut i = 0usize;
    SettingsTab::ALL.map(|tab| {
        let w = (widths[i] * scale).floor();
        let rect = RectF::new(x, top, x + w, bottom);
        x += w + 6.0;
        i += 1;
        (tab, rect)
    })
}

#[must_use]
pub fn settings_theme_rects() -> [(crate::theme::ThemeMode, RectF); 3] {
    use crate::theme::ThemeMode;
    let modes = [ThemeMode::System, ThemeMode::Dark, ThemeMode::Light];
    let mut x = 172.0;
    modes.map(|m| {
        let w = 78.0;
        let rect = RectF::new(x, 94.0, x + w, 118.0);
        x += w + 8.0;
        (m, rect)
    })
}

#[must_use]
pub fn settings_placement_rects() -> [(PlacementChoice, RectF); 4] {
    let mut x = 172.0;
    PlacementChoice::ALL.map(|p| {
        let w = 76.0;
        let rect = RectF::new(x, 126.0, x + w, 150.0);
        x += w + 8.0;
        (p, rect)
    })
}

#[must_use]
pub fn settings_font_family_rect() -> RectF {
    RectF::new(172.0, 158.0, 348.0, 184.0)
}

#[must_use]
pub fn settings_font_size_rect() -> RectF {
    RectF::new(356.0, 158.0, 452.0, 184.0)
}

#[must_use]
pub fn settings_font_reset_rect() -> RectF {
    RectF::new(460.0, 158.0, 526.0, 184.0)
}

#[must_use]
pub fn settings_toggle_rect(index: usize, width: f32) -> RectF {
    let mid = width * 0.5;
    let row = index / 2;
    let top = 194.0 + row as f32 * 28.0;
    if index.is_multiple_of(2) {
        RectF::new(spacing::LG, top, mid - 8.0, top + 24.0)
    } else {
        RectF::new(mid + 8.0, top, width - spacing::LG, top + 24.0)
    }
}

#[must_use]
pub fn settings_max_clips_rect(width: f32) -> RectF {
    let each = ((width - spacing::LG * 2.0 - 20.0) / 3.0).max(120.0);
    RectF::new(spacing::LG, 256.0, spacing::LG + each, 284.0)
}

#[must_use]
pub fn settings_max_bytes_rect(width: f32) -> RectF {
    let first = settings_max_clips_rect(width);
    let each = first.width();
    RectF::new(first.right + 10.0, 256.0, first.right + 10.0 + each, 284.0)
}

#[must_use]
pub fn settings_max_age_rect(width: f32) -> RectF {
    let second = settings_max_bytes_rect(width);
    RectF::new(second.right + 10.0, 256.0, (width - spacing::LG).max(second.right + 100.0), 284.0)
}

#[must_use]
pub fn settings_db_path_rect(width: f32) -> RectF {
    let browse = settings_db_browse_rect(width);
    RectF::new(spacing::LG, 312.0, (browse.left - 8.0).max(200.0), 340.0)
}

#[must_use]
pub fn settings_db_browse_rect(width: f32) -> RectF {
    let reset = settings_db_reset_rect(width);
    RectF::new(reset.left - 6.0 - 80.0, 312.0, reset.left - 6.0, 340.0)
}

#[must_use]
pub fn settings_db_reset_rect(width: f32) -> RectF {
    RectF::new(width - spacing::LG - 68.0, 312.0, width - spacing::LG, 340.0)
}

#[must_use]
pub fn settings_included_rect(width: f32) -> RectF {
    RectF::new(spacing::LG, 368.0, (width - spacing::LG).max(240.0), 396.0)
}

#[must_use]
pub fn settings_excluded_rect(width: f32) -> RectF {
    RectF::new(spacing::LG, 424.0, (width - spacing::LG).max(240.0), 452.0)
}

#[must_use]
pub fn settings_start_menu_rect() -> RectF {
    RectF::new(spacing::LG, 464.0, 310.0, 488.0)
}

#[must_use]
pub fn settings_custom_fmt_input_rect(width: f32) -> RectF {
    let mid = width * 0.5;
    RectF::new(spacing::LG, 186.0, mid - 8.0 - 62.0, 214.0)
}

#[must_use]
pub fn settings_custom_fmt_add_rect(width: f32) -> RectF {
    let mid = width * 0.5;
    RectF::new(mid - 8.0 - 56.0, 186.0, mid - 8.0, 214.0)
}

#[must_use]
pub fn settings_custom_fmt_remove_rects(width: f32, count: usize) -> Vec<(usize, RectF)> {
    let mid = width * 0.5;
    let right = mid - 14.0;
    (0..count.min(TYPES_VISIBLE_ROWS))
        .map(|i| {
            let top = 228.0 + i as f32 * 30.0;
            (i, RectF::new(right - 28.0, top + 2.0, right, top + 26.0))
        })
        .collect()
}

#[must_use]
pub fn settings_clip_fmt_refresh_rect(width: f32) -> RectF {
    RectF::new(width - spacing::LG - 76.0, 162.0, width - spacing::LG, 184.0)
}

#[must_use]
pub fn settings_clip_fmt_add_rects(width: f32, count: usize) -> Vec<(usize, RectF)> {
    let right = width - spacing::LG - 8.0;
    (0..count.min(TYPES_VISIBLE_ROWS))
        .map(|i| {
            let top = 228.0 + i as f32 * 30.0;
            (i, RectF::new(right - 52.0, top + 2.0, right, top + 26.0))
        })
        .collect()
}

#[must_use]
pub fn settings_stats_refresh_rect(width: f32) -> RectF {
    RectF::new(width - spacing::LG - 84.0, 104.0, width - spacing::LG - 10.0, 128.0)
}

#[must_use]
pub fn settings_stats_reset_trip_rect(width: f32) -> RectF {
    RectF::new(width - spacing::LG - 98.0, 242.0, width - spacing::LG - 10.0, 266.0)
}

#[must_use]
pub fn settings_per_app_open_rect() -> RectF {
    RectF::new(spacing::LG, 452.0, spacing::LG + 174.0, 480.0)
}

#[must_use]
pub fn settings_popup_keys_open_rect() -> RectF {
    RectF::new(spacing::LG + 184.0, 452.0, spacing::LG + 322.0, 480.0)
}

#[must_use]
pub fn settings_subpage_back_rect() -> RectF {
    RectF::new(spacing::LG, 96.0, spacing::LG + 72.0, 122.0)
}

#[must_use]
pub fn settings_per_app_exe_rect(width: f32) -> RectF {
    let right = (width - spacing::LG).max(400.0);
    let combo_left = (right - 98.0 - 8.0 - 208.0).max(220.0);
    RectF::new(spacing::LG, 174.0, combo_left - 8.0, 202.0)
}

#[must_use]
pub fn settings_per_app_combo_rect(width: f32) -> RectF {
    let add = settings_per_app_add_rect(width);
    let left = (add.left - 8.0 - 208.0).max(220.0);
    RectF::new(left, 174.0, add.left - 8.0, 202.0)
}

#[must_use]
pub fn settings_per_app_add_rect(width: f32) -> RectF {
    let right = (width - spacing::LG).max(400.0);
    RectF::new(right - 98.0, 174.0, right, 202.0)
}

#[must_use]
pub fn settings_per_app_preset_rects() -> [(usize, RectF); 3] {
    let mut x = spacing::LG + 56.0;
    let widths = [140.0, 68.0, 110.0];
    let mut i = 0usize;
    widths.map(|w| {
        let idx = i;
        i += 1;
        let rect = RectF::new(x, 211.0, x + w, 233.0);
        x += w + 6.0;
        (idx, rect)
    })
}

#[must_use]
pub fn settings_per_app_remove_rects(width: f32, count: usize) -> Vec<(usize, RectF)> {
    let right = width - spacing::LG - 10.0;
    (0..count.min(PER_APP_VISIBLE_ROWS))
        .map(|i| {
            let top = 250.0 + i as f32 * 30.0;
            (i, RectF::new(right - 28.0, top + 2.0, right, top + 26.0))
        })
        .collect()
}

#[must_use]
pub fn settings_popup_keys_reset_rect(width: f32) -> RectF {
    RectF::new(width - spacing::LG - 112.0, 96.0, width - spacing::LG, 122.0)
}

#[must_use]
pub fn settings_popup_keys_check_rect(index: usize, width: f32) -> RectF {
    let mid = width * 0.5;
    if index == 0 {
        RectF::new(spacing::LG, 129.0, mid - 8.0, 151.0)
    } else {
        RectF::new(mid + 8.0, 129.0, width - spacing::LG, 151.0)
    }
}

/// Returns `(action_index, hotkey_box_rect)` for the 18 Popup Keyboard actions (9×2 grid).
#[must_use]
pub fn settings_popup_key_slots(width: f32) -> Vec<(usize, RectF)> {
    let mid = width * 0.5;
    let col_left_end = mid - 8.0;
    let col_right_start = mid + 8.0;
    let mut out = Vec::with_capacity(POPUP_KEY_COUNT);
    for idx in 0..POPUP_KEY_COUNT {
        let (col_start, col_end, row) = if idx < 9 {
            (spacing::LG, col_left_end, idx)
        } else {
            (col_right_start, width - spacing::LG, idx - 9)
        };
        let top = 158.0 + row as f32 * 31.0;
        let box_rect = RectF::new(col_start + 114.0, top, col_end, top + 25.0);
        out.push((idx, box_rect));
    }
    out
}

#[must_use]
pub fn settings_last_ten_check_rect(index: usize, width: f32) -> RectF {
    let mid = width * 0.5;
    match index {
        0 => RectF::new(spacing::LG, 228.0, mid - 8.0, 250.0),
        1 => RectF::new(mid + 8.0, 228.0, width - spacing::LG, 250.0),
        _ => RectF::new(spacing::LG, 254.0, width - spacing::LG, 276.0),
    }
}

/// Returns `(slot, hotkey_box_rect, win_checkbox_rect)` for every field on the Shortcuts tab.
#[must_use]
pub fn settings_shortcut_slots(width: f32) -> Vec<(HotkeySlot, RectF, RectF)> {
    let mut out = Vec::with_capacity(16);
    let mid = width * 0.5;
    let col_left_end = mid - 8.0;
    let col_right_start = mid + 8.0;
    let win_w = 50.0;

    let top_left = [
        HotkeySlot::PrimaryActivate,
        HotkeySlot::ExtraActivate(0),
        HotkeySlot::ExtraActivate(1),
    ];
    for (row, slot) in top_left.into_iter().enumerate() {
        let top = 98.0 + row as f32 * 32.0;
        let win_rect = RectF::new(col_left_end - win_w, top, col_left_end, top + 26.0);
        let box_rect = RectF::new(spacing::LG + 104.0, top, win_rect.left - 6.0, top + 26.0);
        out.push((slot, box_rect, win_rect));
    }

    let top_right = [
        HotkeySlot::TextOnlyPaste,
        HotkeySlot::SaveClipboard,
        HotkeySlot::CopyAndSave,
    ];
    for (row, slot) in top_right.into_iter().enumerate() {
        let top = 98.0 + row as f32 * 32.0;
        let right_end = width - spacing::LG;
        let win_rect = RectF::new(right_end - win_w, top, right_end, top + 26.0);
        let box_rect = RectF::new(col_right_start + 104.0, top, win_rect.left - 6.0, top + 26.0);
        out.push((slot, box_rect, win_rect));
    }

    for pos in 0..10 {
        let (col_start, col_end, row) = if pos < 5 {
            (spacing::LG, col_left_end, pos)
        } else {
            (col_right_start, width - spacing::LG, pos - 5)
        };
        let top = 286.0 + row as f32 * 32.0;
        let win_rect = RectF::new(col_end - win_w, top, col_end, top + 26.0);
        let box_rect = RectF::new(col_start + 54.0, top, win_rect.left - 6.0, top + 26.0);
        out.push((HotkeySlot::LastTen(pos), box_rect, win_rect));
    }
    out
}

/// Returns `(slot, hotkey_box_rect, win_checkbox_rect)` for the 3 Copy Buffer cards (9 slots).
#[must_use]
pub fn settings_buffer_slots(width: f32) -> Vec<(HotkeySlot, RectF, RectF)> {
    let mut out = Vec::with_capacity(9);
    let inner_left = spacing::LG + 12.0;
    let inner_w = (width - spacing::LG * 2.0 - 24.0).max(360.0);
    let col_gap = 12.0;
    let col_w = ((inner_w - col_gap * 2.0) / 3.0).floor();
    let win_w = 48.0;

    for buf in 0..3 {
        let card_top = 100.0 + buf as f32 * 116.0;
        let box_top = card_top + 56.0;
        let slots = [
            HotkeySlot::BufferCopy(buf),
            HotkeySlot::BufferPaste(buf),
            HotkeySlot::BufferCut(buf),
        ];
        for (c, slot) in slots.into_iter().enumerate() {
            let x0 = inner_left + c as f32 * (col_w + col_gap);
            let x1 = x0 + col_w;
            let win_rect = RectF::new(x1 - win_w, box_top, x1, box_top + 28.0);
            let box_rect = RectF::new(x0, box_top, win_rect.left - 4.0, box_top + 28.0);
            out.push((slot, box_rect, win_rect));
        }
    }
    out
}

#[must_use]
pub fn settings_save_rect(width: f32, height: f32) -> RectF {
    let top = height - SETTINGS_FOOTER_HEIGHT + 8.0;
    RectF::new(width - spacing::LG - 88.0, top, width - spacing::LG, top + 32.0)
}

#[must_use]
pub fn settings_cancel_rect(width: f32, height: f32) -> RectF {
    let save = settings_save_rect(width, height);
    RectF::new(save.left - 8.0 - 80.0, save.top, save.left - 8.0, save.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: i64, kind: ClipKind, bytes: u64) -> PopupRow {
        PopupRow {
            id: ClipId(id),
            preview: format!("clip {id}"),
            source_app: "Code.exe".to_string(),
            kind,
            size_bytes: bytes,
            raw_size_bytes: bytes,
            age_label: "1m".to_string(),
            pinned: false,
            was_pasted: false,
            group_id: None,
        }
    }

    #[test]
    fn slots_show_only_on_unfiltered_all() {
        let mut state = PopupState::default();
        assert!(state.should_show_slots());
        state.chip = FilterChip::Images;
        assert!(!state.should_show_slots());
        state.chip = FilterChip::All;
        state.query = "foo".to_string();
        assert!(!state.should_show_slots());
    }

    #[test]
    fn multi_select_returns_ids_in_list_order() {
        let mut state = PopupState {
            rows: vec![
                row(1, ClipKind::Text, 10),
                row(2, ClipKind::Text, 10),
                row(3, ClipKind::Text, 10),
                row(4, ClipKind::Text, 10),
            ],
            selected: 1,
            ..PopupState::default()
        };
        state.select_range_to(3);
        assert_eq!(state.selected_ids(), vec![ClipId(2), ClipId(3), ClipId(4)]);
        state.select_range_to(0);
        assert_eq!(state.selected_ids(), vec![ClipId(1), ClipId(2)]);
        state.clear_multi_select();
        assert_eq!(state.selected_ids(), vec![ClipId(1)]);

        state.toggle_multi_select(2);
        assert_eq!(state.selected_ids(), vec![ClipId(1), ClipId(3)]);
        state.select_all();
        assert_eq!(state.selected_ids().len(), 4);
    }

    #[test]
    fn wheel_scroll_moves_viewport_without_changing_selection() {
        let mut state = PopupState {
            rows: (1..=30).map(|i| row(i, ClipKind::Text, 64)).collect(),
            selected: 0,
            ..PopupState::default()
        };
        let max_off = state.max_scroll_offset(POPUP_COMPACT_WIDTH, POPUP_HEIGHT);
        assert!(max_off > 0);
        assert!(state.scroll_by(3, POPUP_COMPACT_WIDTH, POPUP_HEIGHT));
        assert_eq!(state.scroll_offset, 3);
        assert_eq!(state.selected, 0);
        assert!(state.scrollbar_metrics(POPUP_COMPACT_WIDTH, POPUP_HEIGHT).is_some());
        assert!(state.scroll_to_ratio(1.0, POPUP_COMPACT_WIDTH, POPUP_HEIGHT));
        assert_eq!(state.scroll_offset, max_off);
        assert!(!state.scroll_by(5, POPUP_COMPACT_WIDTH, POPUP_HEIGHT));
        assert_eq!(state.selected, 0);
    }

    #[test]
    fn wide_image_rows_adapt_height_to_aspect_ratio() {
        let mut state = PopupState {
            rows: vec![row(1, ClipKind::Image, 1000), row(2, ClipKind::Image, 1000)],
            ..PopupState::default()
        };
        state.thumb_dims.insert(ClipId(1), (1000, 100));
        state.thumb_dims.insert(ClipId(2), (800, 800));
        let banner_h = state.row_height(&state.rows[0], 360.0);
        let square_h = state.row_height(&state.rows[1], 360.0);
        assert!(banner_h < square_h);
        assert!(square_h <= POPUP_IMG_ROW_MAX);
    }

    #[test]
    fn quick_slot_mapping_covers_one_through_zero() {
        assert_eq!(quick_slot_label(0), Some("1"));
        assert_eq!(quick_slot_label(8), Some("9"));
        assert_eq!(quick_slot_label(9), Some("0"));
        assert_eq!(quick_slot_label(10), None);
        assert_eq!(quick_slot_index_for_vk(b'1' as u16), Some(0));
        assert_eq!(quick_slot_index_for_vk(b'9' as u16), Some(8));
        assert_eq!(quick_slot_index_for_vk(b'0' as u16), Some(9));
        assert_eq!(quick_slot_index_for_vk(b'A' as u16), None);
    }

    #[test]
    fn popup_defaults_compact_and_toggles_preview_hit_tests() {
        let mut state = PopupState {
            rows: vec![row(1, ClipKind::Image, 1024), row(2, ClipKind::Text, 64)],
            ..PopupState::default()
        };
        assert!(!state.preview_open);
        assert_eq!(state.desired_width(), POPUP_COMPACT_WIDTH);

        state.move_selection(1, POPUP_COMPACT_WIDTH, POPUP_HEIGHT);
        assert_eq!(state.selected, 1);

        let chips = popup_chip_rects();
        let img_rect = chips[1].1;
        assert_eq!(
            state.hit_test(
                POPUP_COMPACT_WIDTH,
                POPUP_HEIGHT,
                img_rect.left + 4.0,
                img_rect.top + 4.0
            ),
            Some(PopupHit::FilterChip(FilterChip::Images))
        );
        assert_eq!(
            state.hit_test(
                POPUP_COMPACT_WIDTH,
                POPUP_HEIGHT,
                POPUP_COMPACT_WIDTH - 20.0,
                POPUP_HEIGHT - 10.0
            ),
            Some(PopupHit::StorageLink)
        );
        assert_eq!(
            state.hit_test(
                POPUP_COMPACT_WIDTH,
                POPUP_HEIGHT,
                POPUP_COMPACT_WIDTH - 90.0,
                POPUP_HEIGHT - 10.0
            ),
            Some(PopupHit::PreviewToggle)
        );

        state.preview_open = true;
        assert_eq!(state.desired_width(), POPUP_EXPANDED_WIDTH);
    }

    #[test]
    fn header_drag_excludes_search_and_chips() {
        assert!(is_popup_header_drag(POPUP_COMPACT_WIDTH, 16.0, 18.0));
        assert!(is_popup_header_drag(POPUP_COMPACT_WIDTH, POPUP_COMPACT_WIDTH - 4.0, 56.0));
        assert!(!is_popup_header_drag(POPUP_COMPACT_WIDTH, 160.0, 20.0));
        let first_chip = popup_chip_rects()[0].1;
        assert!(!is_popup_header_drag(
            POPUP_COMPACT_WIDTH,
            first_chip.left + 4.0,
            first_chip.top + 4.0
        ));
        assert!(!is_popup_header_drag(POPUP_COMPACT_WIDTH, 16.0, POPUP_HEADER_HEIGHT + 10.0));
    }

    #[test]
    fn settings_hit_test_and_presets_cycle() {
        let mut s = SettingsState {
            max_clips: Some(25_000),
            max_total_bytes: Some(1024 * 1024 * 1024),
            ..SettingsState::default()
        };
        s.cycle_max_clips();
        assert_eq!(s.max_clips, Some(50_000));
        s.cycle_max_bytes();
        assert_eq!(s.max_total_bytes, Some(2 * 1024 * 1024 * 1024));
        s.cycle_max_age();
        assert_eq!(s.max_age_days, Some(7));

        let save = settings_save_rect(SETTINGS_WIDTH, SETTINGS_HEIGHT);
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, save.left + 8.0, save.top + 8.0),
            Some(SettingsHit::Save)
        );
        let shortcuts_tab = settings_tab_rects(SETTINGS_WIDTH)[1].1;
        assert_eq!(
            s.hit_test(
                SETTINGS_WIDTH,
                SETTINGS_HEIGHT,
                shortcuts_tab.left + 8.0,
                shortcuts_tab.top + 8.0
            ),
            Some(SettingsHit::Tab(SettingsTab::Shortcuts))
        );
        s.active_tab = SettingsTab::Shortcuts;
        let slots = settings_shortcut_slots(SETTINGS_WIDTH);
        assert_eq!(slots.len(), 16);
        let (slot, box_r, win_r) = slots[6];
        assert_eq!(slot, HotkeySlot::LastTen(0));
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, box_r.left + 6.0, box_r.top + 6.0),
            Some(SettingsHit::HotkeySlot(HotkeySlot::LastTen(0)))
        );
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, win_r.left + 6.0, win_r.top + 6.0),
            Some(SettingsHit::HotkeyWin(HotkeySlot::LastTen(0)))
        );

        s.cycle_font_family();
        assert_eq!(s.font_family, "Segoe UI Variable");
        s.cycle_font_size();
        assert!((s.font_size - 14.0).abs() < 0.01);
        assert!(s.add_custom_format("application/json"));
        assert!(!s.add_custom_format("APPLICATION/JSON"));
        s.active_tab = SettingsTab::StatsAbout;
        let reset_r = settings_stats_reset_trip_rect(SETTINGS_WIDTH);
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, reset_r.left + 6.0, reset_r.top + 6.0),
            Some(SettingsHit::ResetTripOdometer)
        );

        s.active_tab = SettingsTab::Shortcuts;
        let pa_btn = settings_per_app_open_rect();
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, pa_btn.left + 6.0, pa_btn.top + 6.0),
            Some(SettingsHit::OpenPerAppPaste)
        );
        s.shortcuts_page = ShortcutsPage::PerAppPaste;
        assert!(s.upsert_per_app_paste("WindowsTerminal.exe", "Ctrl+Shift+V"));
        assert!(s.upsert_per_app_paste("windowsterminal.exe", "Shift+Insert"));
        assert_eq!(s.per_app_entries.len(), 1);
        assert_eq!(s.per_app_entries[0].1, "Shift+Insert");

        s.shortcuts_page = ShortcutsPage::QuickPasteKeys;
        s.reset_popup_keys();
        assert_eq!(s.popup_keys[0], "F3");
        assert!(s.show_slot_numbers && s.enable_ctrl_num_paste);
        let pk_slots = settings_popup_key_slots(SETTINGS_WIDTH);
        assert_eq!(pk_slots.len(), POPUP_KEY_COUNT);
        let (_, slot_r) = pk_slots[0];
        assert_eq!(
            s.hit_test(SETTINGS_WIDTH, SETTINGS_HEIGHT, slot_r.left + 6.0, slot_r.top + 6.0),
            Some(SettingsHit::HotkeySlot(HotkeySlot::PopupKey(0)))
        );
    }

    #[test]
    fn storage_selection_tallies_in_memory() {
        let mut state = StorageState {
            rows: vec![
                StorageRow {
                    id: ClipId(10),
                    preview: "big.png".to_string(),
                    source_app: "SnippingTool.exe".to_string(),
                    kind: ClipKind::Image,
                    size_bytes: 4 * 1024 * 1024,
                    raw_size_bytes: 80 * 1024 * 1024,
                    date_label: "Dec 24".to_string(),
                    pinned: false,
                },
                StorageRow {
                    id: ClipId(11),
                    preview: "tiny.txt".to_string(),
                    source_app: "Code.exe".to_string(),
                    kind: ClipKind::Text,
                    size_bytes: 1024,
                    raw_size_bytes: 1024,
                    date_label: "Dec 25".to_string(),
                    pinned: false,
                },
            ],
            ..StorageState::default()
        };

        state.toggle_select(ClipId(10));
        assert_eq!(state.selected_summary(), (1, 4 * 1024 * 1024));
        state.toggle_visible();
        assert_eq!(state.selected_summary(), (2, 4 * 1024 * 1024 + 1024));
        state.toggle_visible();
        assert_eq!(state.selected_summary(), (0, 0));
    }

    #[test]
    fn text_input_cursor_handles_selection_words_utf8_and_paste() {
        let mut text = String::new();
        let mut ed = TextInputCursor::default();
        assert!(ed.insert_text(&mut text, "hello\r\nworld\t🦀 foo"));
        assert_eq!(text, "hello world 🦀 foo");
        assert_eq!(ed.caret, text.len());

        ed.move_left(&text, true, true);
        assert_eq!(ed.selected_text(&text), Some("foo"));
        ed.insert_char(&mut text, '!');
        assert_eq!(text, "hello world 🦀 !");
        assert!(!ed.has_selection(&text));

        assert!(ed.backspace(&mut text, true));
        assert_eq!(text, "hello world 🦀 ");
        assert!(ed.backspace(&mut text, true));
        assert_eq!(text, "hello world ");

        ed.move_home(&text, false);
        ed.move_right(&text, false, true);
        ed.move_right(&text, false, true);
        assert_eq!(ed.selected_text(&text), Some("he"));
        ed.move_left(&text, false, false);
        assert_eq!(ed.caret, 0);
        assert!(!ed.has_selection(&text));

        assert!(ed.delete(&mut text, true));
        assert_eq!(text, "world ");

        ed.select_word_at(&text, 2);
        assert_eq!(ed.selected_text(&text), Some("world"));
        ed.select_all(&text);
        assert_eq!(ed.selected_text(&text), Some("world "));

        ed.ensure_visible(260.0, 100.0, 300.0);
        assert!((ed.scroll_x - 162.0).abs() < 0.01);
        ed.ensure_visible(40.0, 100.0, 300.0);
        assert!((ed.scroll_x - 40.0).abs() < 0.01);
        ed.ensure_visible(20.0, 300.0, 100.0);
        assert_eq!(ed.scroll_x, 0.0);
    }
}
