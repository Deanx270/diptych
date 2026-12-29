use std::collections::HashSet;

use diptych_core::{ClipId, ClipKind, format_bytes};

use crate::theme::spacing;

pub const POPUP_WIDTH: f32 = 820.0;
pub const POPUP_HEIGHT: f32 = 520.0;
pub const POPUP_HEADER_HEIGHT: f32 = 86.0;
pub const POPUP_FOOTER_HEIGHT: f32 = 34.0;
pub const POPUP_ROW_HEIGHT: f32 = 54.0;

pub const STORAGE_WIDTH: f32 = 880.0;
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
    StorageLink,
}

#[derive(Debug, Default)]
pub struct PopupState {
    pub query: String,
    pub chip: FilterChip,
    pub rows: Vec<PopupRow>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub always_on_top: bool,
    pub peek_mode: bool,
    pub preview_clip_id: Option<ClipId>,
    pub preview: PreviewContent,
    pub preview_formats: Vec<String>,
    pub status_hint: Option<String>,
}

impl PopupState {
    #[must_use]
    pub fn effective_query(&self) -> String {
        format!("{}{}", self.chip.query_prefix(), self.query)
    }

    #[must_use]
    pub fn selected_row(&self) -> Option<&PopupRow> {
        self.rows.get(self.selected)
    }

    pub fn clamp_selection(&mut self, visible_rows: usize) {
        if self.rows.is_empty() {
            self.selected = 0;
            self.scroll_offset = 0;
            return;
        }
        if self.selected >= self.rows.len() {
            self.selected = self.rows.len() - 1;
        }
        if visible_rows == 0 {
            return;
        }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if self.selected >= self.scroll_offset + visible_rows {
            self.scroll_offset = self.selected + 1 - visible_rows;
        }
    }

    pub fn move_selection(&mut self, delta: isize, visible_rows: usize) {
        if self.rows.is_empty() {
            return;
        }
        let next = (self.selected as isize + delta).clamp(0, self.rows.len() as isize - 1);
        self.selected = next as usize;
        self.clamp_selection(visible_rows);
    }

    #[must_use]
    pub fn hit_test(&self, width: f32, height: f32, x: f32, y: f32) -> Option<PopupHit> {
        for (chip, rect) in popup_chip_rects() {
            if rect.contains(x, y) {
                return Some(PopupHit::FilterChip(chip));
            }
        }
        let storage_rect = popup_storage_link_rect(width, height);
        if storage_rect.contains(x, y) {
            return Some(PopupHit::StorageLink);
        }
        if self.selected_row().is_some() && popup_paste_button_rect(width, height).contains(x, y) {
            return Some(PopupHit::PasteButton);
        }
        let list_rect = popup_list_rect(width, height);
        if list_rect.contains(x, y) {
            let local_y = y - list_rect.top;
            let row_idx = self.scroll_offset + (local_y / POPUP_ROW_HEIGHT) as usize;
            if row_idx < self.rows.len() {
                return Some(PopupHit::Row(row_idx));
            }
        }
        None
    }
}

#[must_use]
pub fn popup_list_rect(width: f32, height: f32) -> RectF {
    let split = (width * 0.58).round();
    RectF::new(0.0, POPUP_HEADER_HEIGHT, split, (height - POPUP_FOOTER_HEIGHT).max(POPUP_HEADER_HEIGHT))
}

#[must_use]
pub fn popup_preview_rect(width: f32, height: f32) -> RectF {
    let split = (width * 0.58).round();
    RectF::new(split, POPUP_HEADER_HEIGHT, width, (height - POPUP_FOOTER_HEIGHT).max(POPUP_HEADER_HEIGHT))
}

#[must_use]
pub fn popup_chip_rects() -> Vec<(FilterChip, RectF)> {
    let mut x = spacing::MD;
    let top = 50.0;
    let bottom = 76.0;
    FilterChip::ALL
        .into_iter()
        .map(|chip| {
            let w = (chip.label().len() as f32 * 7.6 + 22.0).max(48.0);
            let rect = RectF::new(x, top, x + w, bottom);
            x += w + spacing::SM - 2.0;
            (chip, rect)
        })
        .collect()
}

#[must_use]
pub fn popup_paste_button_rect(width: f32, height: f32) -> RectF {
    let preview = popup_preview_rect(width, height);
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
        width - 88.0,
        height - POPUP_FOOTER_HEIGHT,
        width - spacing::MD,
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
        let all_selected = !self.rows.is_empty() && self.rows.iter().all(|r| self.selected.contains(&r.id));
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
    RectF::new(width - spacing::MD - 134.0, top, width - spacing::MD, top + 32.0)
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
    RectF::new(width - spacing::MD - 96.0, top + 5.0, width - spacing::MD, top + 31.0)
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
    fn popup_navigation_and_hit_testing_work() {
        let mut state = PopupState {
            rows: vec![row(1, ClipKind::Image, 1024), row(2, ClipKind::Text, 64)],
            ..PopupState::default()
        };
        state.move_selection(1, 5);
        assert_eq!(state.selected, 1);
        state.move_selection(5, 5);
        assert_eq!(state.selected, 1);

        let chips = popup_chip_rects();
        let img_rect = chips[1].1;
        assert_eq!(
            state.hit_test(POPUP_WIDTH, POPUP_HEIGHT, img_rect.left + 4.0, img_rect.top + 4.0),
            Some(PopupHit::FilterChip(FilterChip::Images))
        );
        assert_eq!(
            state.hit_test(POPUP_WIDTH, POPUP_HEIGHT, 100.0, POPUP_HEADER_HEIGHT + 10.0),
            Some(PopupHit::Row(0))
        );
        assert_eq!(
            state.hit_test(POPUP_WIDTH, POPUP_HEIGHT, POPUP_WIDTH - 30.0, POPUP_HEIGHT - 10.0),
            Some(PopupHit::StorageLink)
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
}
