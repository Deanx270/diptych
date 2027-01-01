//! Native Win32 + Direct2D/DirectWrite UI layer for Diptych.

pub mod d2d;
pub mod diff;
pub mod render;
pub mod state;
pub mod theme;

pub use d2d::{
    D2dResources, TextAlign, TextStyle, apply_dwm_chrome, byte_for_point_x, caret_x_for_byte,
    create_bitmap_from_png, decode_png_premul_bgra, measure_text_width, measure_wrapped_text_size,
};
pub use diff::{DiffKind, DiffLine, compute_line_diff};
pub use render::{
    render_compare, render_popup, render_properties, render_settings, render_storage,
    render_tooltip,
};
pub use state::{
    COMPARE_HEIGHT, COMPARE_LINE_HEIGHT, COMPARE_WIDTH, CompareState, DEFAULT_POPUP_KEYS,
    FilterChip, GroupPrompt, HotkeySlot, PER_APP_PRESETS, POPUP_CHIP_ROW_HEIGHT,
    POPUP_COMPACT_WIDTH, POPUP_CORE_HEIGHT, POPUP_EXPANDED_WIDTH, POPUP_FOOTER_HEIGHT,
    POPUP_GROUP_BAR_HEIGHT, POPUP_HEADER_HEIGHT, POPUP_HEIGHT, POPUP_IMG_ROW_MAX,
    POPUP_IMG_ROW_MIN, POPUP_KEY_COUNT, POPUP_KEY_LABELS, POPUP_MAX_HEIGHT, POPUP_MAX_WIDTH,
    POPUP_MIN_HEIGHT, POPUP_MIN_WIDTH, POPUP_PREVIEW_EXTRA, POPUP_SCROLLBAR_WIDTH,
    POPUP_SLOT_GUTTER, POPUP_TEXT_ROW_DOUBLE, POPUP_TEXT_ROW_SINGLE, PROPERTIES_FOOTER_HEIGHT,
    PROPERTIES_HEADER_HEIGHT, PROPERTIES_HEIGHT, PROPERTIES_WIDTH, PlacementChoice, PopupGroup,
    PopupHit, PopupRow, PopupState, PreviewContent, PreviewMode, PropertiesHit, PropertiesState,
    RectF, SETTINGS_FOOTER_HEIGHT, SETTINGS_HEADER_HEIGHT, SETTINGS_HEIGHT, SETTINGS_TAB_HEIGHT,
    SETTINGS_WIDTH, STORAGE_EXPANDED_EXTRA, STORAGE_FILTER_HEIGHT, STORAGE_FOOTER_HEIGHT,
    STORAGE_HEIGHT, STORAGE_ROW_HEIGHT, STORAGE_SUMMARY_HEIGHT, STORAGE_WIDTH, SettingsField,
    SettingsHit, SettingsState, SettingsTab, ShortcutsPage, StorageAgeFilter, StorageChip,
    StorageHit, StorageRow, StorageSortChoice, StorageState, TOOLTIP_FOOTER_HEIGHT,
    TOOLTIP_MAX_IMAGE_H, TOOLTIP_MAX_IMAGE_W, TOOLTIP_MAX_TEXT_H, TOOLTIP_MAX_WIDTH,
    TOOLTIP_MIN_HEIGHT, TOOLTIP_MIN_WIDTH, TOOLTIP_PAD, TextInputCursor, TooltipState, is_popup_header_drag,
    popup_chip_rects, popup_list_rect, popup_list_rect_for, popup_paste_button_rect,
    popup_preview_rect, popup_preview_toggle_rect, popup_search_clear_rect, popup_search_rect,
    popup_search_text_rect, popup_storage_link_rect, quick_slot_index_for_vk, quick_slot_label, storage_chip_rects,
    storage_delete_button_rect, storage_select_visible_rect, storage_undo_button_rect,
};
pub use theme::{ColorRgba, ThemeMode, ThemePalette, contrast_ratio, font_sizes, radii, spacing};
