//! Native Win32 + Direct2D/DirectWrite UI layer for Diptych.

pub mod state;
pub mod theme;

pub use state::{
    FilterChip, POPUP_FOOTER_HEIGHT, POPUP_HEADER_HEIGHT, POPUP_HEIGHT, POPUP_ROW_HEIGHT,
    POPUP_WIDTH, PopupHit, PopupRow, PopupState, PreviewContent, RectF, STORAGE_EXPANDED_EXTRA,
    STORAGE_FILTER_HEIGHT, STORAGE_FOOTER_HEIGHT, STORAGE_HEIGHT, STORAGE_ROW_HEIGHT,
    STORAGE_SUMMARY_HEIGHT, STORAGE_WIDTH, StorageChip, StorageHit, StorageRow, StorageState,
    popup_chip_rects, popup_list_rect, popup_paste_button_rect, popup_preview_rect,
    popup_storage_link_rect, storage_chip_rects, storage_delete_button_rect,
    storage_select_visible_rect, storage_undo_button_rect,
};
pub use theme::{ColorRgba, ThemeMode, ThemePalette, contrast_ratio, font_sizes, radii, spacing};
