use std::collections::{HashMap, HashSet};

use diptych_core::{ClipId, ClipKind, format_bytes};

use crate::theme::spacing;

pub const POPUP_COMPACT_WIDTH: f32 = 376.0;
pub const POPUP_EXPANDED_WIDTH: f32 = 760.0;
pub const POPUP_CORE_HEIGHT: f32 = 340.0;
pub const POPUP_CHIP_ROW_HEIGHT: f32 = 28.0;
pub const POPUP_HEIGHT: f32 = POPUP_CORE_HEIGHT + POPUP_CHIP_ROW_HEIGHT;
pub const POPUP_HEADER_HEIGHT: f32 = 44.0 + POPUP_CHIP_ROW_HEIGHT;
pub const POPUP_FOOTER_HEIGHT: f32 = 28.0;
pub const POPUP_TEXT_ROW_SINGLE: f32 = 34.0;
pub const POPUP_TEXT_ROW_DOUBLE: f32 = 50.0;
pub const POPUP_IMG_ROW_MIN: f32 = 36.0;
pub const POPUP_IMG_ROW_MAX: f32 = 68.0;
pub const POPUP_SLOT_GUTTER: f32 = 22.0;

pub const STORAGE_WIDTH: f32 = 900.0;
pub const STORAGE_HEIGHT: f32 = 600.0;
pub const STORAGE_SUMMARY_HEIGHT: f32 = 80.0;
pub const STORAGE_FILTER_HEIGHT: f32 = 44.0;
pub const STORAGE_FOOTER_HEIGHT: f32 = 54.0;
pub const STORAGE_ROW_HEIGHT: f32 = 58.0;
pub const STORAGE_EXPANDED_EXTRA: f32 = 44.0;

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
}

#[derive(Debug, Clone, Default)]
pub enum PreviewContent {
    #[default]
    Empty,
    Text(String),
    ImageMeta {
        width: u32,
        height: u32,
        png_bytes: Vec<u8>,
    },
    Note(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupHit {
    FilterChip(FilterChip),
    Row(usize),
    PasteButton,
    PreviewToggle,
    StorageLink,
}

#[derive(Debug, Default)]
pub struct PopupState {
    pub query: String,
    pub chip: FilterChip,
    pub rows: Vec<PopupRow>,
    pub thumb_dims: HashMap<ClipId, (u32, u32)>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub always_on_top: bool,
    pub preview_open: bool,
    pub preview_clip_id: Option<ClipId>,
    pub preview: PreviewContent,
    pub preview_formats: Vec<String>,
    pub status_hint: Option<String>,
}

impl PopupState {
    #[must_use]
    pub fn desired_width(&self) -> f32 {
        if self.preview_open {
            POPUP_EXPANDED_WIDTH
        } else {
            POPUP_COMPACT_WIDTH
        }
    }

    #[must_use]
    pub fn should_show_slots(&self) -> bool {
        self.chip == FilterChip::All && self.query.trim().is_empty()
    }

    #[must_use]
    pub fn effective_query(&self) -> String {
        format!("{}{}", self.chip.query_prefix(), self.query)
    }

    #[must_use]
    pub fn selected_row(&self) -> Option<&PopupRow> {
        self.rows.get(self.selected)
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
                if row.preview.chars().count() > 46 {
                    POPUP_TEXT_ROW_DOUBLE
                } else {
                    POPUP_TEXT_ROW_SINGLE
                }
            }
            ClipKind::Files => POPUP_TEXT_ROW_SINGLE,
        }
    }

    #[must_use]
    pub fn visible_layout(&self, width: f32, height: f32) -> Vec<(usize, RectF)> {
        let list_rect = popup_list_rect(width, height, self.preview_open);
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
        let list_rect = popup_list_rect(width, height, self.preview_open);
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

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<PopupHit> {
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
        if self.preview_open
            && self.selected_row().is_some()
            && popup_paste_button_rect(width, height).contains(x, y)
        {
            return Some(PopupHit::PasteButton);
        }
        let list_rect = popup_list_rect(width, height, self.preview_open);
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
    let right = if preview_open {
        (width * 0.50).round()
    } else {
        width
    };
    RectF::new(
        0.0,
        POPUP_HEADER_HEIGHT,
        right,
        (height - POPUP_FOOTER_HEIGHT).max(POPUP_HEADER_HEIGHT),
    )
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
    let mut x = spacing::SM + 2.0;
    let top = 45.0;
    let bottom = 67.0;
    FilterChip::ALL
        .into_iter()
        .map(|chip| {
            let w = (chip.label().len() as f32 * 7.2 + 18.0).max(40.0);
            let rect = RectF::new(x, top, x + w, bottom);
            x += w + 5.0;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageHit {
    FilterChip(StorageChip),
    Checkbox(ClipId),
    InspectFormats(ClipId),
    SelectVisible,
    DeleteSelected,
    Undo,
}

#[derive(Debug, Default)]
pub struct StorageState {
    pub chip: StorageChip,
    pub rows: Vec<StorageRow>,
    pub selected: HashSet<ClipId>,
    pub expanded: Option<ClipId>,
    pub expanded_detail: String,
    pub sqlite_bytes: u64,
    pub external_blob_bytes: u64,
    pub total_clips: usize,
    pub scroll_px: f32,
    pub undo_count: usize,
    pub undo_bytes: u64,
    pub busy: bool,
    pub status_message: Option<String>,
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
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<StorageHit> {
        for (chip, rect) in storage_chip_rects() {
            if rect.contains(x, y) {
                return Some(StorageHit::FilterChip(chip));
            }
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
pub fn storage_undo_button_rect(width: f32, height: f32) -> RectF {
    let top = height - STORAGE_FOOTER_HEIGHT - 36.0;
    RectF::new(
        width - spacing::MD - 96.0,
        top + 5.0,
        width - spacing::MD,
        top + 31.0,
    )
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
}
