use std::collections::HashMap;

use diptych_core::{ClipId, ClipKind, format_bytes};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, ID2D1Bitmap, ID2D1HwndRenderTarget,
};

use crate::d2d::{
    D2dResources, TextAlign, TextStyle, caret_x_for_byte, colorf, d2d_rect, draw_line, draw_text,
    fill_rect, fill_round, measure_text_width, pop_clip, push_clip, stroke_round, with_frame_brush,
};
use crate::diff::DiffKind;
use crate::state::{
    COMPARE_HEADER_HEIGHT, COMPARE_LINE_HEIGHT, CompareState, FilterChip, HotkeySlot,
    PER_APP_PRESETS, PER_APP_VISIBLE_ROWS, POPUP_FOOTER_HEIGHT, POPUP_GROUP_BAR_HEIGHT,
    POPUP_HEADER_HEIGHT, POPUP_KEY_LABELS, POPUP_SLOT_GUTTER, POPUP_TEXT_ROW_DOUBLE,
    PROPERTIES_FOOTER_HEIGHT, PROPERTIES_HEADER_HEIGHT, PopupHit, PopupState, PreviewContent,
    PropertiesHit, PropertiesState, RectF, SETTINGS_FOOTER_HEIGHT, SETTINGS_HEADER_HEIGHT,
    SETTINGS_TAB_HEIGHT, STORAGE_EXPANDED_EXTRA, STORAGE_FILTER_HEIGHT, STORAGE_FOOTER_HEIGHT,
    STORAGE_ROW_HEIGHT, STORAGE_SUMMARY_HEIGHT, SettingsField, SettingsHit, SettingsState,
    SettingsTab, ShortcutsPage, StorageChip, StorageHit, StorageState, TOOLTIP_FOOTER_HEIGHT,
    TOOLTIP_PAD, TYPES_VISIBLE_ROWS, TooltipState,
    popup_chip_rects, popup_list_rect_for, popup_paste_button_rect, popup_preview_rect,
    popup_preview_toggle_rect, popup_search_clear_rect, popup_search_rect, popup_search_text_rect,
    popup_storage_link_rect,
    properties_cancel_rect, properties_group_rect, properties_pin_rect, properties_save_paste_rect,
    properties_save_rect, properties_text_rect, quick_slot_label, settings_buffer_slots,
    settings_cancel_rect, settings_clip_fmt_add_rects, settings_clip_fmt_refresh_rect,
    settings_custom_fmt_add_rect, settings_custom_fmt_input_rect, settings_custom_fmt_remove_rects,
    settings_db_browse_rect, settings_db_path_rect, settings_db_reset_rect, settings_excluded_rect,
    settings_font_family_rect, settings_font_reset_rect, settings_font_size_rect,
    settings_included_rect, settings_last_ten_check_rect, settings_max_age_rect,
    settings_max_bytes_rect, settings_max_clips_rect, settings_per_app_add_rect,
    settings_per_app_combo_rect, settings_per_app_exe_rect, settings_per_app_open_rect,
    settings_per_app_preset_rects, settings_per_app_remove_rects, settings_placement_rects,
    settings_popup_key_slots, settings_popup_keys_check_rect, settings_popup_keys_open_rect,
    settings_popup_keys_reset_rect, settings_save_rect, settings_shortcut_slots,
    settings_start_menu_rect, settings_stats_refresh_rect, settings_stats_reset_trip_rect, settings_subpage_back_rect,
    settings_tab_rects, settings_theme_rects, settings_toggle_rect, storage_age_rect,
    storage_chip_rects, storage_delete_button_rect, storage_search_clear_rect, storage_search_rect,
    storage_select_visible_rect, storage_sort_rect, storage_undo_button_rect,
};
use crate::theme::{ThemeMode, ThemePalette, radii, spacing};

#[allow(clippy::too_many_arguments)]
pub fn render_popup(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PopupState,
    thumbs: &HashMap<ClipId, ID2D1Bitmap>,
    preview_bmp: Option<&ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_popup_inner(target, res, palette, state, thumbs, preview_bmp, width, height);
    });
}

#[allow(clippy::too_many_arguments)]
fn render_popup_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PopupState,
    thumbs: &HashMap<ClipId, ID2D1Bitmap>,
    preview_bmp: Option<&ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    let clear: D2D1_COLOR_F = colorf(palette.bg_canvas);
    // SAFETY: Caller invokes `render_popup` on a valid render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    let header = RectF::new(0.0, 0.0, width, POPUP_HEADER_HEIGHT);
    fill_rect(target, header, palette.bg_elevated);
    draw_line(
        target,
        0.0,
        POPUP_HEADER_HEIGHT,
        width,
        POPUP_HEADER_HEIGHT,
        palette.border_subtle,
    );

    draw_brand_mark(
        target,
        RectF::new(spacing::SM + 2.0, 11.0, spacing::SM + 24.0, 33.0),
        palette,
    );

    let search_rect = popup_search_rect(width);
    let search_hovered = state.hovered == Some(PopupHit::SearchBox);
    let search_fill = if palette.is_dark {
        palette.bg_sunken
    } else {
        palette.bg_surface
    };
    fill_round(target, search_rect, radii::WELL, search_fill);
    let (search_stroke_w, search_stroke_col) = if state.search_focused {
        (1.5, palette.accent_ring)
    } else if search_hovered {
        (1.25, palette.text_secondary)
    } else {
        (1.25, palette.border_strong)
    };
    stroke_round(
        target,
        search_rect,
        radii::WELL,
        search_stroke_w,
        search_stroke_col,
    );

    let has_query = !state.query.is_empty();
    let view_rect = popup_search_text_rect(width, has_query, state.always_on_top);
    if !has_query {
        draw_text(
            target,
            res,
            "Search...",
            view_rect,
            TextStyle::Input,
            TextAlign::Leading,
            palette.text_muted,
        );
        if state.search_focused && state.caret_visible {
            fill_rect(
                target,
                RectF::new(
                    view_rect.left,
                    search_rect.top + 7.0,
                    view_rect.left + 1.5,
                    search_rect.bottom - 7.0,
                ),
                palette.accent_ring,
            );
        }
    } else {
        let scroll_x = state.search_edit.scroll_x.max(0.0);
        let draw_left = view_rect.left - scroll_x;
        let full_rect = RectF::new(
            draw_left,
            search_rect.top,
            draw_left + 8192.0,
            search_rect.bottom,
        );
        let sel_span = state
            .search_edit
            .selection_range(&state.query)
            .map(|(s, e)| {
                let x0 = (draw_left + caret_x_for_byte(res, &state.query, s, TextStyle::Input))
                    .max(view_rect.left);
                let x1 = (draw_left + caret_x_for_byte(res, &state.query, e, TextStyle::Input))
                    .min(view_rect.right);
                (x0, x1)
            });
        push_clip(target, view_rect);
        if let Some((x0, x1)) = sel_span
            && x1 > x0
        {
            fill_rect(
                target,
                RectF::new(x0, search_rect.top + 5.0, x1, search_rect.bottom - 5.0),
                palette.accent_solid,
            );
        }
        draw_text(
            target,
            res,
            state.query.as_str(),
            full_rect,
            TextStyle::Input,
            TextAlign::Leading,
            palette.text_primary,
        );
        if let Some((x0, x1)) = sel_span
            && x1 > x0
        {
            push_clip(target, RectF::new(x0, search_rect.top, x1, search_rect.bottom));
            draw_text(
                target,
                res,
                state.query.as_str(),
                full_rect,
                TextStyle::Input,
                TextAlign::Leading,
                palette.on_accent,
            );
            pop_clip(target);
        }
        if state.search_focused && state.caret_visible && sel_span.is_none() {
            let raw_cx = draw_left
                + caret_x_for_byte(
                    res,
                    &state.query,
                    state.search_edit.caret,
                    TextStyle::Input,
                );
            let caret_x = raw_cx.clamp(view_rect.left, view_rect.right - 1.5);
            fill_rect(
                target,
                RectF::new(
                    caret_x,
                    search_rect.top + 7.0,
                    caret_x + 1.5,
                    search_rect.bottom - 7.0,
                ),
                palette.accent_ring,
            );
        }
        pop_clip(target);
    }
    if has_query {
        let clear_rect = popup_search_clear_rect(width);
        if state.hovered == Some(PopupHit::SearchClear) {
            fill_round(target, clear_rect, clear_rect.height() * 0.5, palette.bg_hover);
        }
        draw_text(
            target,
            res,
            "×",
            clear_rect,
            TextStyle::Input,
            TextAlign::Center,
            if state.hovered == Some(PopupHit::SearchClear) {
                palette.text_primary
            } else {
                palette.text_muted
            },
        );
    }
    if state.always_on_top {
        let pin_right = if has_query {
            search_rect.right - 30.0
        } else {
            search_rect.right - 10.0
        };
        draw_text(
            target,
            res,
            "PIN",
            RectF::new(
                pin_right - 34.0,
                search_rect.top,
                pin_right,
                search_rect.bottom,
            ),
            TextStyle::Meta,
            TextAlign::Trailing,
            palette.accent_text,
        );
    }

    for (chip, rect) in popup_chip_rects() {
        draw_chip_hovered(
            target,
            res,
            rect,
            FilterChip::label(chip),
            state.chip == chip,
            state.hovered == Some(PopupHit::FilterChip(chip)),
            palette,
        );
    }

    let group_bar_open = state.show_group_bar();
    if group_bar_open {
        let bar_rect = RectF::new(
            0.0,
            POPUP_HEADER_HEIGHT,
            width,
            POPUP_HEADER_HEIGHT + POPUP_GROUP_BAR_HEIGHT,
        );
        fill_rect(target, bar_rect, palette.bg_elevated);
        draw_line(
            target,
            0.0,
            bar_rect.bottom,
            width,
            bar_rect.bottom,
            palette.border_subtle,
        );
        if let Some(prompt) = &state.group_prompt {
            let input_rect = RectF::new(
                spacing::SM + 2.0,
                bar_rect.top + 3.0,
                width - spacing::SM - 2.0,
                bar_rect.bottom - 3.0,
            );
            fill_round(
                target,
                input_rect,
                radii::BUTTON,
                if palette.is_dark {
                    palette.bg_sunken
                } else {
                    palette.bg_surface
                },
            );
            stroke_round(target, input_rect, radii::BUTTON, 1.5, palette.accent_ring);
            let placeholder = if prompt.rename_group.is_some() {
                "Rename group (Enter/Esc)..."
            } else if prompt.assign_clip.is_some() {
                "New group for selected clip (Enter/Esc)..."
            } else {
                "New group name (Enter/Esc)..."
            };
            let (label, col) = if prompt.text.is_empty() {
                (placeholder, palette.text_muted)
            } else {
                (prompt.text.as_str(), palette.text_primary)
            };
            draw_text(
                target,
                res,
                label,
                RectF::new(
                    input_rect.left + 8.0,
                    input_rect.top,
                    input_rect.right - 8.0,
                    input_rect.bottom,
                ),
                TextStyle::Meta,
                TextAlign::Leading,
                col,
            );
            if state.caret_visible {
                let w = measure_text_width(res, &prompt.text, TextStyle::Meta);
                let cx = (input_rect.left + 8.0 + w)
                    .clamp(input_rect.left + 8.0, input_rect.right - 9.5);
                fill_rect(
                    target,
                    RectF::new(cx, input_rect.top + 5.0, cx + 1.5, input_rect.bottom - 5.0),
                    palette.accent_ring,
                );
            }
        } else {
            for (hit, label, rect) in state.group_bar_items(width) {
                let active = match hit {
                    PopupHit::GroupChip(gid) => gid == state.active_group,
                    PopupHit::MoveTarget(gid) => {
                        state.selected_row().map(|r| r.group_id) == Some(gid)
                    }
                    _ => false,
                };
                let hovered = state.hovered == Some(hit);
                if matches!(hit, PopupHit::GroupDelete(_)) {
                    fill_round(
                        target,
                        rect,
                        rect.height() * 0.5,
                        if hovered {
                            palette.danger_tint
                        } else {
                            palette.bg_surface
                        },
                    );
                    stroke_round(
                        target,
                        rect,
                        rect.height() * 0.5,
                        1.0,
                        if hovered {
                            palette.danger
                        } else {
                            palette.border_subtle
                        },
                    );
                    draw_text(
                        target,
                        res,
                        &label,
                        rect,
                        TextStyle::Meta,
                        TextAlign::Center,
                        palette.danger,
                    );
                } else {
                    draw_chip_hovered(target, res, rect, &label, active, hovered, palette);
                }
            }
        }
    }

    let list_rect = popup_list_rect_for(width, height, state.preview_open, group_bar_open);
    fill_rect(target, list_rect, palette.bg_surface);

    if state.preview_open {
        let raw_preview = popup_preview_rect(width, height, true);
        let preview_rect = RectF::new(
            raw_preview.left,
            list_rect.top,
            raw_preview.right,
            raw_preview.bottom,
        );
        fill_rect(target, preview_rect, palette.bg_elevated);
        draw_line(
            target,
            list_rect.right,
            list_rect.top,
            list_rect.right,
            list_rect.bottom,
            palette.border_subtle,
        );
        render_preview_pane(
            target,
            res,
            palette,
            state,
            preview_bmp,
            preview_rect,
            width,
            height,
        );
    }

    let show_slots = state.should_show_slots();
    let gutter_x = list_rect.left + POPUP_SLOT_GUTTER;
    let scrollbar = state.scrollbar_metrics(width, height);
    let sb_inset = if scrollbar.is_some() {
        crate::state::POPUP_SCROLLBAR_WIDTH
    } else {
        0.0
    };
    let row_right_edge = list_rect.right - sb_inset;

    if state.rows.is_empty() {
        draw_line(
            target,
            gutter_x,
            list_rect.top,
            gutter_x,
            list_rect.bottom,
            palette.border_subtle,
        );
        draw_text(
            target,
            res,
            "No clips match this filter.",
            list_rect,
            TextStyle::Body,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        push_clip(target, list_rect);
        let mut last_bottom = list_rect.top;
        let mut prev_selected = false;

        for (draw_i, (idx, row_rect)) in state.visible_layout(width, height).into_iter().enumerate() {
            let row = &state.rows[idx];
            let selected = idx == state.selected;
            let in_multi = state.multi_selected.contains(&row.id);
            let paint_rect = RectF::new(
                row_rect.left,
                row_rect.top,
                row_right_edge,
                row_rect.bottom.min(list_rect.bottom),
            );
            last_bottom = paint_rect.bottom;

            if selected || in_multi {
                let sel_rect = RectF::new(
                    paint_rect.left + 1.0,
                    paint_rect.top + 1.0,
                    paint_rect.right - 1.0,
                    paint_rect.bottom - 1.0,
                );
                fill_round(target, sel_rect, radii::ROW, palette.accent_tint);
                draw_line(
                    target,
                    gutter_x,
                    sel_rect.top,
                    gutter_x,
                    sel_rect.bottom,
                    palette.accent_ring.with_alpha(115),
                );
                stroke_round(
                    target,
                    sel_rect,
                    radii::ROW,
                    if selected { 1.5 } else { 1.0 },
                    if selected {
                        palette.accent_ring
                    } else {
                        palette.accent_ring.with_alpha(160)
                    },
                );
            } else {
                if state.hovered == Some(PopupHit::Row(idx)) {
                    fill_rect(target, paint_rect, palette.bg_hover);
                }
                if draw_i > 0 && !prev_selected {
                    draw_line(
                        target,
                        gutter_x,
                        row_rect.top,
                        row_right_edge,
                        row_rect.top,
                        palette.border_subtle,
                    );
                }
                draw_line(
                    target,
                    gutter_x,
                    row_rect.top,
                    gutter_x,
                    paint_rect.bottom,
                    palette.border_subtle,
                );
            }
            prev_selected = selected || in_multi;

            if show_slots && let Some(slot) = quick_slot_label(idx) {
                draw_text(
                    target,
                    res,
                    slot,
                    RectF::new(row_rect.left, row_rect.top, gutter_x, row_rect.bottom),
                    TextStyle::Meta,
                    TextAlign::Center,
                    if selected {
                        palette.accent_tint_text
                    } else {
                        palette.text_muted
                    },
                );
            }

            let content_left = gutter_x + spacing::SM;
            let content_right = row_right_edge - spacing::SM - if row.pinned { 28.0 } else { 0.0 };
            if row.pinned {
                draw_text(
                    target,
                    res,
                    "PIN",
                    RectF::new(
                        row_right_edge - 34.0,
                        row_rect.top + 2.0,
                        row_right_edge - spacing::SM,
                        row_rect.top + 18.0,
                    ),
                    TextStyle::Meta,
                    TextAlign::Trailing,
                    if selected {
                        palette.accent_tint_text
                    } else {
                        palette.accent_text
                    },
                );
            }
            let content_rect = RectF::new(
                content_left,
                row_rect.top + 4.0,
                content_right,
                row_rect.bottom - 4.0,
            );

            match row.kind {
                ClipKind::Image | ClipKind::Mixed => {
                    if let Some(bmp) = thumbs.get(&row.id) {
                        // SAFETY: Valid bitmap created against this render target.
                        let size = unsafe { bmp.GetSize() };
                        let dest = fit_bitmap_leading(
                            size.width.max(1.0) as u32,
                            size.height.max(1.0) as u32,
                            content_rect,
                        );
                        unsafe {
                            target.DrawBitmap(
                                bmp,
                                Some(&d2d_rect(dest)),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                    } else {
                        draw_text(
                            target,
                            res,
                            &row.preview,
                            content_rect,
                            TextStyle::Body,
                            TextAlign::Leading,
                            palette.text_muted,
                        );
                    }
                }
                ClipKind::Video => {
                    let thumb_box = RectF::new(
                        content_rect.left,
                        content_rect.top,
                        (content_rect.left + 72.0).min(content_rect.right),
                        content_rect.bottom,
                    );
                    if let Some(bmp) = thumbs.get(&row.id) {
                        let size = unsafe { bmp.GetSize() };
                        let dest = fit_bitmap_leading(
                            size.width.max(1.0) as u32,
                            size.height.max(1.0) as u32,
                            thumb_box,
                        );
                        unsafe {
                            target.DrawBitmap(
                                bmp,
                                Some(&d2d_rect(dest)),
                                1.0,
                                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                    } else {
                        fill_round(target, thumb_box, radii::THUMB, palette.bg_sunken);
                    }
                    let label_left = thumb_box.right + spacing::SM;
                    draw_text(
                        target,
                        res,
                        &row.preview,
                        RectF::new(label_left, content_rect.top, content_rect.right, content_rect.bottom),
                        TextStyle::Body,
                        TextAlign::Leading,
                        palette.text_primary,
                    );
                }
                ClipKind::Text | ClipKind::Files => {
                    let (style, text_rect) = if row_rect.height() >= POPUP_TEXT_ROW_DOUBLE - 1.0 {
                        let pad = ((row_rect.height() - f32::from(state.effective_lines_per_clip()) * 18.0) * 0.5)
                            .max(4.0);
                        (
                            TextStyle::BodyWrap,
                            RectF::new(
                                content_left,
                                row_rect.top + pad,
                                content_right,
                                row_rect.bottom - pad,
                            ),
                        )
                    } else {
                        (TextStyle::Body, content_rect)
                    };
                    draw_text(
                        target,
                        res,
                        &row.preview,
                        text_rect,
                        style,
                        TextAlign::Leading,
                        palette.text_primary,
                    );
                }
            }
            if state.show_pasted_indicator && row.was_pasted && !row.pinned {
                let dot = RectF::new(
                    row_rect.right - 9.0,
                    row_rect.top + 5.0,
                    row_rect.right - 5.0,
                    row_rect.top + 9.0,
                );
                fill_round(target, dot, 2.0, palette.accent_ring.with_alpha(180));
            }
        }

        if last_bottom < list_rect.bottom {
            draw_line(
                target,
                gutter_x,
                last_bottom,
                gutter_x,
                list_rect.bottom,
                palette.border_subtle,
            );
        }
        pop_clip(target);
    }

    if let Some((track, thumb)) = scrollbar {
        let active = state.scrollbar_dragging
            || matches!(
                state.hovered,
                Some(PopupHit::ScrollbarThumb | PopupHit::ScrollbarTrack)
            );
        if active {
            fill_rect(target, track, palette.bg_elevated);
        }
        let thumb_w = if active { 6.0 } else { 4.0 };
        let cx = (track.left + track.right) * 0.5;
        let pill = RectF::new(
            cx - thumb_w * 0.5,
            thumb.top + 2.0,
            cx + thumb_w * 0.5,
            (thumb.bottom - 2.0).max(thumb.top + 10.0),
        );
        let color = if state.scrollbar_dragging {
            palette.accent_ring
        } else if active {
            palette.border_strong
        } else {
            palette.border_strong.with_alpha(150)
        };
        fill_round(target, pill, thumb_w * 0.5, color);
    }

    let footer_top = height - POPUP_FOOTER_HEIGHT;
    fill_rect(
        target,
        RectF::new(0.0, footer_top, width, height),
        palette.bg_elevated,
    );
    draw_line(target, 0.0, footer_top, width, footer_top, palette.border_subtle);
    let count_hint;
    let hint = if state.multi_selected.len() >= 2 {
        count_hint = format!("{} selected — Enter to paste", state.multi_selected.len());
        &count_hint
    } else if let Some(msg) = state.status_hint.as_deref() {
        msg
    } else if !state.query.is_empty() || state.chip != FilterChip::All {
        count_hint = match state.rows.len() {
            0 => "No matches".to_string(),
            1 => "1 match".to_string(),
            n => format!("{n} matches"),
        };
        &count_hint
    } else {
        ""
    };
    draw_text(
        target,
        res,
        hint,
        RectF::new(spacing::SM + 2.0, footer_top, width - 142.0, height),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    let preview_hovered = state.hovered == Some(PopupHit::PreviewToggle);
    draw_text(
        target,
        res,
        if state.preview_open {
            "F3 Hide"
        } else {
            "F3 Preview"
        },
        popup_preview_toggle_rect(width, height),
        TextStyle::Meta,
        TextAlign::Trailing,
        if preview_hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        },
    );
    let storage_hovered = state.hovered == Some(PopupHit::StorageLink);
    draw_text(
        target,
        res,
        "Storage",
        popup_storage_link_rect(width, height),
        TextStyle::Meta,
        TextAlign::Trailing,
        if storage_hovered {
            palette.accent_hover
        } else {
            palette.accent_text
        },
    );

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_preview_pane(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PopupState,
    preview_bmp: Option<&ID2D1Bitmap>,
    rect: RectF,
    width: f32,
    height: f32,
) {
    let pad = spacing::MD;
    for (mode, label, pill) in PopupState::preview_mode_rects(width, height) {
        let active = state.preview_mode == mode;
        let hovered = state.hovered == Some(PopupHit::PreviewMode(mode));
        fill_round(
            target,
            pill,
            pill.height() * 0.5,
            if active {
                palette.accent_tint
            } else if hovered {
                palette.bg_elevated
            } else {
                palette.bg_surface
            },
        );
        stroke_round(
            target,
            pill,
            pill.height() * 0.5,
            1.0,
            if active {
                palette.accent_ring
            } else {
                palette.border_subtle
            },
        );
        draw_text(
            target,
            res,
            label,
            pill,
            TextStyle::Meta,
            TextAlign::Center,
            if active {
                palette.accent_tint_text
            } else {
                palette.text_secondary
            },
        );
    }
    let content_rect = RectF::new(
        rect.left + pad,
        rect.top + 36.0,
        rect.right - pad,
        rect.bottom - pad - 42.0,
    );

    let meta_top = content_rect.bottom - 42.0;

    match &state.preview {
        PreviewContent::Empty => {
            draw_text(
                target,
                res,
                "Select a clip to preview",
                content_rect,
                TextStyle::Body,
                TextAlign::Center,
                palette.text_muted,
            );
        }
        PreviewContent::Note(msg) => {
            draw_text(
                target,
                res,
                msg,
                content_rect,
                TextStyle::Body,
                TextAlign::Leading,
                palette.text_secondary,
            );
        }
        PreviewContent::Text(snippet) => {
            let box_rect = RectF::new(
                content_rect.left,
                content_rect.top,
                content_rect.right,
                (meta_top - 8.0).max(content_rect.top + 28.0),
            );
            fill_round(target, box_rect, radii::WELL, palette.bg_sunken);
            stroke_round(target, box_rect, radii::WELL, 1.0, palette.border_subtle);
            draw_text(
                target,
                res,
                snippet,
                RectF::new(
                    box_rect.left + spacing::SM,
                    box_rect.top + spacing::SM,
                    box_rect.right - spacing::SM,
                    box_rect.bottom - spacing::SM,
                ),
                TextStyle::Mono,
                TextAlign::Leading,
                palette.text_primary,
            );
        }
        PreviewContent::ImageMeta {
            width: img_w,
            height: img_h,
        } => {
            let img_box = RectF::new(
                content_rect.left,
                content_rect.top,
                content_rect.right,
                (meta_top - 26.0).max(content_rect.top + 36.0),
            );
            fill_round(target, img_box, radii::WELL, palette.bg_sunken);
            stroke_round(target, img_box, radii::WELL, 1.0, palette.border_subtle);

            if let Some(bitmap) = preview_bmp {
                let dest = fit_bitmap_rect(*img_w, *img_h, img_box, spacing::SM);
                // SAFETY: Valid cached bitmap created against this render target.
                unsafe {
                    target.DrawBitmap(
                        bitmap,
                        Some(&d2d_rect(dest)),
                        1.0,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
            draw_text(
                target,
                res,
                &format!("{img_w} × {img_h} px · lossless"),
                RectF::new(
                    content_rect.left,
                    img_box.bottom + 4.0,
                    content_rect.right,
                    meta_top - 2.0,
                ),
                TextStyle::Meta,
                TextAlign::Leading,
                palette.text_secondary,
            );
        }
    }

    if let Some(row) = state.selected_row() {
        let meta = format!("{} · {} · {}", row.source_app, row.age_label, format_bytes(row.size_bytes));
        draw_text(
            target,
            res,
            &meta,
            RectF::new(
                content_rect.left,
                content_rect.bottom - 42.0,
                content_rect.right,
                content_rect.bottom - 22.0,
            ),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_secondary,
        );
        let info = if !state.preview_formats.is_empty() {
            state.preview_formats.join(" · ")
        } else {
            row.kind.badge().to_string()
        };
        draw_text(
            target,
            res,
            &info,
            RectF::new(
                content_rect.left,
                content_rect.bottom - 22.0,
                content_rect.right,
                content_rect.bottom,
            ),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_muted,
        );

        let btn = popup_paste_button_rect(width, height);
        fill_round(
            target,
            btn,
            radii::BUTTON,
            if state.hovered == Some(PopupHit::PasteButton) {
                palette.accent_hover
            } else {
                palette.accent_solid
            },
        );
        draw_text(
            target,
            res,
            "Paste (Enter)",
            btn,
            TextStyle::BodyStrong,
            TextAlign::Center,
            palette.on_accent,
        );
    }
}

pub fn render_storage(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &StorageState,
    thumbs: &HashMap<ClipId, ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_storage_inner(target, res, palette, state, thumbs, width, height);
    });
}

fn render_storage_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &StorageState,
    thumbs: &HashMap<ClipId, ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    let clear = colorf(palette.bg_canvas);
    // SAFETY: Caller invokes `render_storage` on a live render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    fill_rect(
        target,
        RectF::new(0.0, 0.0, width, STORAGE_SUMMARY_HEIGHT),
        palette.bg_elevated,
    );
    let card_w = ((width - spacing::MD * 4.0) / 3.0).max(120.0);
    let cards = [
        (
            "SQLite Metadata + Thumbs",
            format_bytes(state.sqlite_bytes),
            palette.success,
        ),
        (
            "External Media Blobs",
            format_bytes(state.external_blob_bytes),
            palette.text_primary,
        ),
        ("Stored Clips", state.total_clips.to_string(), palette.text_primary),
    ];
    for (i, (label, value, color)) in cards.into_iter().enumerate() {
        let left = spacing::MD + i as f32 * (card_w + spacing::MD);
        let r = RectF::new(left, 12.0, left + card_w, STORAGE_SUMMARY_HEIGHT - 12.0);
        fill_round(target, r, radii::WELL, palette.bg_surface);
        stroke_round(target, r, radii::WELL, 1.0, palette.border_subtle);
        draw_text(
            target,
            res,
            label,
            RectF::new(r.left + spacing::MD, r.top + 8.0, r.right - spacing::MD, r.top + 26.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_muted,
        );
        draw_text(
            target,
            res,
            &value,
            RectF::new(r.left + spacing::MD, r.top + 26.0, r.right - spacing::MD, r.bottom - 6.0),
            TextStyle::Title,
            TextAlign::Leading,
            color,
        );
    }

    let filter_top = STORAGE_SUMMARY_HEIGHT;
    fill_rect(
        target,
        RectF::new(0.0, filter_top, width, filter_top + STORAGE_FILTER_HEIGHT),
        palette.bg_elevated,
    );
    draw_line(
        target,
        0.0,
        filter_top + STORAGE_FILTER_HEIGHT,
        width,
        filter_top + STORAGE_FILTER_HEIGHT,
        palette.border_subtle,
    );
    for (chip, rect) in storage_chip_rects() {
        draw_chip_hovered(
            target,
            res,
            rect,
            StorageChip::label(chip),
            state.chip == chip,
            state.hovered == Some(StorageHit::FilterChip(chip)),
            palette,
        );
    }
    let search_rect = storage_search_rect(width);
    fill_round(
        target,
        search_rect,
        radii::BUTTON,
        if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_surface
        },
    );
    stroke_round(
        target,
        search_rect,
        radii::BUTTON,
        if state.search_focused { 1.5 } else { 1.0 },
        if state.search_focused {
            palette.accent_ring
        } else if state.hovered == Some(StorageHit::SearchBox) {
            palette.text_secondary
        } else {
            palette.border_strong
        },
    );
    let has_q = !state.query.is_empty();
    let q_right = search_rect.right - if has_q { 24.0 } else { 8.0 };
    draw_text(
        target,
        res,
        if has_q {
            state.query.as_str()
        } else {
            "Filter title or app..."
        },
        RectF::new(search_rect.left + 8.0, search_rect.top, q_right, search_rect.bottom),
        TextStyle::Meta,
        TextAlign::Leading,
        if has_q {
            palette.text_primary
        } else {
            palette.text_muted
        },
    );
    if state.search_focused && state.caret_visible {
        let qw = measure_text_width(res, &state.query, TextStyle::Meta);
        let cx = (search_rect.left + 8.0 + qw).clamp(search_rect.left + 8.0, q_right - 1.5);
        fill_rect(
            target,
            RectF::new(cx, search_rect.top + 5.0, cx + 1.5, search_rect.bottom - 5.0),
            palette.accent_ring,
        );
    }
    if has_q {
        let cr = storage_search_clear_rect(width);
        if state.hovered == Some(StorageHit::SearchClear) {
            fill_round(target, cr, cr.height() * 0.5, palette.bg_hover);
        }
        draw_text(
            target,
            res,
            "×",
            cr,
            TextStyle::Body,
            TextAlign::Center,
            palette.text_secondary,
        );
    }

    let age_rect = storage_age_rect(width);
    draw_chip_hovered(
        target,
        res,
        age_rect,
        state.age_filter.label(),
        state.age_filter != crate::state::StorageAgeFilter::Any,
        state.hovered == Some(StorageHit::CycleAge),
        palette,
    );
    let sort_rect = storage_sort_rect(width);
    draw_chip_hovered(
        target,
        res,
        sort_rect,
        state.sort.label(),
        false,
        state.hovered == Some(StorageHit::CycleSort),
        palette,
    );

    let list_top = STORAGE_SUMMARY_HEIGHT + STORAGE_FILTER_HEIGHT;
    let list_bottom = height - STORAGE_FOOTER_HEIGHT;
    let list_rect = RectF::new(0.0, list_top, width, list_bottom);
    fill_rect(target, list_rect, palette.bg_surface);

    if state.rows.is_empty() {
        draw_text(
            target,
            res,
            "No clips match this filter.",
            list_rect,
            TextStyle::Body,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        push_clip(target, list_rect);
        for (idx, row_rect, check_rect, inspect_rect) in state.row_layout(width, height) {
            let row = &state.rows[idx];
            let checked = state.selected.contains(&row.id);
            let row_hovered = matches!(
                state.hovered,
                Some(StorageHit::Checkbox(id) | StorageHit::InspectFormats(id)) if id == row.id
            );
            if checked {
                fill_rect(target, row_rect, palette.accent_tint);
            } else if row_hovered {
                fill_rect(target, row_rect, palette.bg_hover);
            }
            draw_line(
                target,
                row_rect.left,
                row_rect.bottom,
                row_rect.right,
                row_rect.bottom,
                palette.border_subtle,
            );

            if checked {
                fill_round(target, check_rect, 4.0, palette.accent_solid);
                draw_text(
                    target,
                    res,
                    "✓",
                    check_rect,
                    TextStyle::Meta,
                    TextAlign::Center,
                    palette.on_accent,
                );
            } else {
                stroke_round(target, check_rect, 4.0, 1.5, palette.border_strong);
            }

            let thumb_rect = RectF::new(
                check_rect.right + spacing::SM + 2.0,
                row_rect.top + 10.0,
                check_rect.right + spacing::SM + 40.0,
                row_rect.top + 48.0,
            );
            draw_thumb_or_badge(
                target,
                res,
                thumb_rect,
                thumbs.get(&row.id),
                row.kind.badge(),
                checked,
                palette,
            );

            let text_left = thumb_rect.right + spacing::MD;
            draw_text(
                target,
                res,
                &row.preview,
                RectF::new(text_left, row_rect.top + 8.0, inspect_rect.left - 8.0, row_rect.top + 30.0),
                TextStyle::BodyStrong,
                TextAlign::Leading,
                palette.text_primary,
            );
            draw_text(
                target,
                res,
                &format!(
                    "#{} · {} · {} · {}",
                    row.id.0,
                    row.kind.badge(),
                    row.source_app,
                    row.date_label
                ),
                RectF::new(text_left, row_rect.top + 30.0, inspect_rect.left - 8.0, row_rect.top + 50.0),
                TextStyle::Meta,
                TextAlign::Leading,
                if checked {
                    palette.accent_tint_text
                } else {
                    palette.text_muted
                },
            );

            draw_text(
                target,
                res,
                if state.expanded == Some(row.id) {
                    "Hide formats"
                } else {
                    "Inspect formats"
                },
                inspect_rect,
                TextStyle::Meta,
                TextAlign::Trailing,
                palette.accent_text,
            );

            draw_text(
                target,
                res,
                &format_bytes(row.size_bytes),
                RectF::new(width - 108.0, row_rect.top + 10.0, width - spacing::MD, row_rect.top + 32.0),
                TextStyle::BodyStrong,
                TextAlign::Trailing,
                palette.text_primary,
            );
            if row.raw_size_bytes > row.size_bytes {
                draw_text(
                    target,
                    res,
                    &format!("raw {}", format_bytes(row.raw_size_bytes)),
                    RectF::new(width - 116.0, row_rect.top + 30.0, width - spacing::MD, row_rect.top + 50.0),
                    TextStyle::Meta,
                    TextAlign::Trailing,
                    palette.text_muted,
                );
            }

            if state.expanded == Some(row.id) {
                let detail_rect = RectF::new(
                    text_left,
                    row_rect.top + STORAGE_ROW_HEIGHT,
                    width - spacing::MD,
                    row_rect.top + STORAGE_ROW_HEIGHT + STORAGE_EXPANDED_EXTRA - 8.0,
                );
                fill_round(target, detail_rect, radii::THUMB, palette.bg_sunken);
                stroke_round(target, detail_rect, radii::THUMB, 1.0, palette.border_subtle);
                draw_text(
                    target,
                    res,
                    &state.expanded_detail,
                    RectF::new(
                        detail_rect.left + spacing::SM,
                        detail_rect.top,
                        detail_rect.right - spacing::SM,
                        detail_rect.bottom,
                    ),
                    TextStyle::Meta,
                    TextAlign::Leading,
                    palette.text_secondary,
                );
            }
        }
        pop_clip(target);
    }

    if let Some((track, thumb)) = state.scrollbar_metrics(width, height) {
        let active = state.scrollbar_dragging
            || matches!(
                state.hovered,
                Some(StorageHit::ScrollbarThumb | StorageHit::ScrollbarTrack)
            );
        if active {
            fill_rect(target, track, palette.bg_elevated);
        }
        let thumb_w = if active { 6.0 } else { 4.0 };
        let cx = (track.left + track.right) * 0.5;
        let pill = RectF::new(
            cx - thumb_w * 0.5,
            thumb.top + 2.0,
            cx + thumb_w * 0.5,
            (thumb.bottom - 2.0).max(thumb.top + 12.0),
        );
        let color = if state.scrollbar_dragging {
            palette.accent_ring
        } else if active {
            palette.border_strong
        } else {
            palette.border_strong.with_alpha(150)
        };
        fill_round(target, pill, thumb_w * 0.5, color);
    }

    if state.undo_count > 0 {
        let bar_top = list_bottom - 36.0;
        fill_rect(
            target,
            RectF::new(0.0, bar_top, width, list_bottom),
            palette.warning_tint,
        );
        draw_line(target, 0.0, bar_top, width, bar_top, palette.border_subtle);
        draw_text(
            target,
            res,
            &format!(
                "Removed {} clip(s) ({}). Blobs await sweep — click Undo to restore.",
                state.undo_count,
                format_bytes(state.undo_bytes)
            ),
            RectF::new(spacing::MD, bar_top, width - 120.0, list_bottom),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.warning,
        );
        let undo_btn = storage_undo_button_rect(width, height);
        fill_round(target, undo_btn, radii::BUTTON, palette.bg_surface);
        stroke_round(target, undo_btn, radii::BUTTON, 1.0, palette.border_strong);
        draw_text(
            target,
            res,
            "Undo",
            undo_btn,
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_primary,
        );
    }

    fill_rect(
        target,
        RectF::new(0.0, list_bottom, width, height),
        palette.bg_elevated,
    );
    draw_line(target, 0.0, list_bottom, width, list_bottom, palette.border_subtle);
    let footer_msg = state
        .status_message
        .clone()
        .unwrap_or_else(|| state.footer_tally_text());
    draw_text(
        target,
        res,
        &footer_msg,
        RectF::new(spacing::MD, list_bottom, width - 280.0, height),
        TextStyle::Body,
        TextAlign::Leading,
        palette.text_primary,
    );

    let sel_btn = storage_select_visible_rect(width, height);
    fill_round(
        target,
        sel_btn,
        radii::BUTTON,
        if state.hovered == Some(StorageHit::SelectVisible) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, sel_btn, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Toggle Visible",
        sel_btn,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    let del_btn = storage_delete_button_rect(width, height);
    let del_enabled = !state.selected.is_empty() && !state.busy;
    fill_round(
        target,
        del_btn,
        radii::BUTTON,
        if del_enabled {
            if state.hovered == Some(StorageHit::DeleteSelected) {
                palette.accent_hover
            } else {
                palette.accent_solid
            }
        } else {
            palette.bg_hover
        },
    );
    draw_text(
        target,
        res,
        if state.busy {
            "Deleting..."
        } else {
            "Delete Selected"
        },
        del_btn,
        TextStyle::BodyStrong,
        TextAlign::Center,
        if del_enabled {
            palette.on_accent
        } else {
            palette.text_muted
        },
    );

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

pub fn render_settings(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_settings_inner(target, res, palette, state, width, height);
    });
}

fn render_settings_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
    height: f32,
) {
    let clear = colorf(palette.bg_surface);
    // SAFETY: Caller invokes `render_settings` on a live render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    fill_rect(
        target,
        RectF::new(0.0, 0.0, width, SETTINGS_HEADER_HEIGHT),
        palette.bg_elevated,
    );
    draw_line(
        target,
        0.0,
        SETTINGS_HEADER_HEIGHT,
        width,
        SETTINGS_HEADER_HEIGHT,
        palette.border_subtle,
    );
    draw_text(
        target,
        res,
        "Settings",
        RectF::new(spacing::LG, 0.0, 200.0, SETTINGS_HEADER_HEIGHT),
        TextStyle::Title,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Saved to config.toml",
        RectF::new(width - 200.0, 0.0, width - spacing::LG, SETTINGS_HEADER_HEIGHT),
        TextStyle::Meta,
        TextAlign::Trailing,
        palette.text_muted,
    );

    let tab_bottom = SETTINGS_HEADER_HEIGHT + SETTINGS_TAB_HEIGHT;
    fill_rect(
        target,
        RectF::new(0.0, SETTINGS_HEADER_HEIGHT, width, tab_bottom),
        palette.bg_canvas,
    );
    draw_line(target, 0.0, tab_bottom, width, tab_bottom, palette.border_subtle);
    for (tab, rect) in settings_tab_rects(width) {
        draw_chip_hovered(
            target,
            res,
            rect,
            tab.label(),
            state.active_tab == tab,
            state.hovered == Some(SettingsHit::Tab(tab)),
            palette,
        );
    }

    match state.active_tab {
        SettingsTab::General => render_settings_general(target, res, palette, state, width),
        SettingsTab::Shortcuts => render_settings_shortcuts(target, res, palette, state, width),
        SettingsTab::CopyBuffers => render_settings_copy_buffers(target, res, palette, state, width),
        SettingsTab::Types => render_settings_types(target, res, palette, state, width),
        SettingsTab::StatsAbout => render_settings_stats_about(target, res, palette, state, width),
    }

    let footer_top = height - SETTINGS_FOOTER_HEIGHT;
    fill_rect(
        target,
        RectF::new(0.0, footer_top, width, height),
        palette.bg_elevated,
    );
    draw_line(target, 0.0, footer_top, width, footer_top, palette.border_subtle);
    draw_text(
        target,
        res,
        &state.config_path,
        RectF::new(spacing::LG, footer_top, width - 208.0, height),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );

    let cancel_rect = settings_cancel_rect(width, height);
    fill_round(
        target,
        cancel_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::Cancel) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, cancel_rect, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Cancel",
        cancel_rect,
        TextStyle::Body,
        TextAlign::Center,
        palette.text_primary,
    );

    let save_rect = settings_save_rect(width, height);
    fill_round(
        target,
        save_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::Save) {
            palette.accent_hover
        } else {
            palette.accent_solid
        },
    );
    draw_text(
        target,
        res,
        "Save",
        save_rect,
        TextStyle::BodyStrong,
        TextAlign::Center,
        palette.on_accent,
    );

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_settings_checkbox(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    row: RectF,
    checked: bool,
    hovered: bool,
    label: &str,
    small: bool,
) {
    if hovered {
        fill_round(target, row, radii::ROW, palette.bg_hover);
    }
    let sz = if small { 16.0 } else { 18.0 };
    let top = row.top + (row.height() - sz) * 0.5;
    let box_rect = RectF::new(row.left + 2.0, top, row.left + 2.0 + sz, top + sz);
    if checked {
        fill_round(target, box_rect, 4.0, palette.accent_solid);
        draw_text(
            target,
            res,
            "✓",
            box_rect,
            TextStyle::Meta,
            TextAlign::Center,
            palette.on_accent,
        );
    } else {
        stroke_round(target, box_rect, 4.0, 1.5, palette.border_strong);
    }
    draw_text(
        target,
        res,
        label,
        RectF::new(box_rect.right + 8.0, row.top, row.right, row.bottom),
        if small { TextStyle::Meta } else { TextStyle::Body },
        TextAlign::Leading,
        palette.text_primary,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_settings_text_input(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    rect: RectF,
    value: &str,
    placeholder_idle: &str,
    placeholder_active: &str,
    active: bool,
    caret_visible: bool,
) {
    fill_round(
        target,
        rect,
        radii::BUTTON,
        if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_surface
        },
    );
    stroke_round(
        target,
        rect,
        radii::BUTTON,
        if active { 1.5 } else { 1.0 },
        if active {
            palette.accent_ring
        } else {
            palette.border_strong
        },
    );
    let (text, color) = if value.is_empty() {
        (
            if active { placeholder_active } else { placeholder_idle },
            palette.text_muted,
        )
    } else {
        (value, palette.text_primary)
    };
    draw_text(
        target,
        res,
        text,
        RectF::new(rect.left + 10.0, rect.top, rect.right - 10.0, rect.bottom),
        TextStyle::Body,
        TextAlign::Leading,
        color,
    );
    if active && caret_visible {
        let w = measure_text_width(res, value, TextStyle::Body);
        let cx = (rect.left + 10.0 + w).clamp(rect.left + 10.0, rect.right - 11.5);
        fill_rect(
            target,
            RectF::new(cx, rect.top + 7.0, cx + 1.5, rect.bottom - 7.0),
            palette.accent_ring,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_hotkey_slot_control(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    slot: HotkeySlot,
    box_rect: RectF,
    win_rect: RectF,
) {
    let recording = state.recording_slot == Some(slot);
    let hovered = state.hovered == Some(SettingsHit::HotkeySlot(slot));
    fill_round(
        target,
        box_rect,
        radii::BUTTON,
        if recording {
            palette.accent_tint
        } else if hovered {
            palette.bg_hover
        } else if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(
        target,
        box_rect,
        radii::BUTTON,
        if recording { 1.5 } else { 1.0 },
        if recording {
            palette.accent_ring
        } else if hovered {
            palette.text_secondary
        } else {
            palette.border_strong
        },
    );
    let raw = state.slot_value(slot);
    let (label, color) = if recording {
        (state.recording_live_label.as_str(), palette.accent_tint_text)
    } else if raw.is_empty() {
        ("None", palette.text_muted)
    } else {
        (raw, palette.text_primary)
    };
    draw_text(
        target,
        res,
        label,
        RectF::new(box_rect.left + 6.0, box_rect.top, box_rect.right - 6.0, box_rect.bottom),
        TextStyle::Meta,
        TextAlign::Center,
        color,
    );
    draw_settings_checkbox(
        target,
        res,
        palette,
        win_rect,
        state.slot_has_win(slot),
        state.hovered == Some(SettingsHit::HotkeyWin(slot)),
        "Win",
        true,
    );
}

fn render_settings_general(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    draw_text(
        target,
        res,
        "Theme",
        RectF::new(spacing::LG, 94.0, 166.0, 118.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    for (mode, rect) in settings_theme_rects() {
        let label = match mode {
            ThemeMode::System => "System",
            ThemeMode::Dark => "Dark",
            ThemeMode::Light => "Light",
        };
        draw_chip_hovered(
            target,
            res,
            rect,
            label,
            state.theme == mode,
            state.hovered == Some(SettingsHit::Theme(mode)),
            palette,
        );
    }

    draw_text(
        target,
        res,
        "Popup placement",
        RectF::new(spacing::LG, 126.0, 166.0, 150.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    for (choice, rect) in settings_placement_rects() {
        draw_chip_hovered(
            target,
            res,
            rect,
            choice.label(),
            state.placement == choice,
            state.hovered == Some(SettingsHit::Placement(choice)),
            palette,
        );
    }

    draw_text(
        target,
        res,
        "Display font",
        RectF::new(spacing::LG, 158.0, 166.0, 184.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    let font_buttons = [
        (
            settings_font_family_rect(),
            state.font_family_label(),
            SettingsHit::CycleFontFamily,
        ),
        (
            settings_font_size_rect(),
            state.font_size_label(),
            SettingsHit::CycleFontSize,
        ),
        (
            settings_font_reset_rect(),
            "Reset".to_string(),
            SettingsHit::ResetFont,
        ),
    ];
    for (rect, label, hit) in font_buttons {
        fill_round(
            target,
            rect,
            radii::BUTTON,
            if state.hovered == Some(hit) {
                palette.bg_hover
            } else {
                palette.bg_elevated
            },
        );
        stroke_round(target, rect, radii::BUTTON, 1.0, palette.border_strong);
        draw_text(
            target,
            res,
            &label,
            RectF::new(rect.left + 6.0, rect.top, rect.right - 6.0, rect.bottom),
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_primary,
        );
    }

    let toggles = [
        (state.autostart, "Start Diptych with Windows", SettingsHit::ToggleAutostart),
        (
            state.hide_on_hotkey_if_visible,
            "Hide popup on hotkey if open",
            SettingsHit::ToggleHideOnHotkey,
        ),
        (
            state.paste_after_select,
            "Paste immediately on select",
            SettingsHit::TogglePasteAfterSelect,
        ),
        (
            state.update_order_on_paste,
            "Move pasted clip to top",
            SettingsHit::ToggleUpdateOrderOnPaste,
        ),
    ];
    for (i, (checked, label, hit)) in toggles.into_iter().enumerate() {
        draw_settings_checkbox(
            target,
            res,
            palette,
            settings_toggle_rect(i, width),
            checked,
            state.hovered == Some(hit),
            label,
            true,
        );
    }

    let presets = [
        (
            settings_max_clips_rect(width),
            state.max_clips_label(),
            SettingsHit::CycleMaxClips,
        ),
        (
            settings_max_bytes_rect(width),
            state.max_bytes_label(),
            SettingsHit::CycleMaxBytes,
        ),
        (
            settings_max_age_rect(width),
            state.max_age_label(),
            SettingsHit::CycleMaxAge,
        ),
    ];
    for (rect, label, hit) in presets {
        fill_round(
            target,
            rect,
            radii::BUTTON,
            if state.hovered == Some(hit) {
                palette.bg_hover
            } else {
                palette.bg_elevated
            },
        );
        stroke_round(target, rect, radii::BUTTON, 1.0, palette.border_strong);
        draw_text(
            target,
            res,
            &label,
            RectF::new(rect.left + 6.0, rect.top, rect.right - 6.0, rect.bottom),
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_primary,
        );
    }

    draw_text(
        target,
        res,
        "Database folder (applies on next restart)",
        RectF::new(spacing::LG, 294.0, width - spacing::LG, 310.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    let db_rect = settings_db_path_rect(width);
    fill_round(target, db_rect, radii::BUTTON, palette.bg_sunken);
    stroke_round(target, db_rect, radii::BUTTON, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        state.db_folder_display(),
        RectF::new(db_rect.left + 8.0, db_rect.top, db_rect.right - 8.0, db_rect.bottom),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    for (rect, label, hit) in [
        (settings_db_browse_rect(width), "Browse...", SettingsHit::BrowseDbFolder),
        (settings_db_reset_rect(width), "Default", SettingsHit::ResetDbFolder),
    ] {
        fill_round(
            target,
            rect,
            radii::BUTTON,
            if state.hovered == Some(hit) {
                palette.bg_hover
            } else {
                palette.bg_elevated
            },
        );
        stroke_round(target, rect, radii::BUTTON, 1.0, palette.border_strong);
        draw_text(
            target,
            res,
            label,
            rect,
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_primary,
        );
    }

    draw_text(
        target,
        res,
        "Accepted apps — Include (* = all apps, semicolon-separated)",
        RectF::new(spacing::LG, 350.0, width - spacing::LG, 366.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_settings_text_input(
        target,
        res,
        palette,
        settings_included_rect(width),
        &state.included_apps,
        "* (all apps — click to restrict)",
        "Type exe name or *...",
        state.active_field == Some(SettingsField::IncludedApps),
        state.caret_visible,
    );

    draw_text(
        target,
        res,
        "Excluded apps (semicolon-separated, e.g. KeePass.exe; 1Password.exe)",
        RectF::new(spacing::LG, 406.0, width - spacing::LG, 422.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_settings_text_input(
        target,
        res,
        palette,
        settings_excluded_rect(width),
        &state.excluded_apps,
        "None (click to edit)",
        "Type exe name...",
        state.active_field == Some(SettingsField::ExcludedApps),
        state.caret_visible,
    );

    draw_settings_checkbox(
        target,
        res,
        palette,
        settings_start_menu_rect(),
        state.show_in_start_menu,
        state.hovered == Some(SettingsHit::ToggleStartMenu),
        "Show in Start Menu (Windows Search)",
        true,
    );
    let (hint, hint_color) = if state.db_dir_changed {
        (
            "Restart Diptych to use new DB folder.",
            palette.accent_text,
        )
    } else {
        ("Font applies on Save · DB on restart", palette.text_muted)
    };
    draw_text(
        target,
        res,
        hint,
        RectF::new(322.0, 464.0, width - spacing::LG, 488.0),
        TextStyle::Meta,
        TextAlign::Trailing,
        hint_color,
    );
}

fn render_settings_shortcuts(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    match state.shortcuts_page {
        ShortcutsPage::Main => render_settings_shortcuts_main(target, res, palette, state, width),
        ShortcutsPage::PerAppPaste => render_settings_per_app_paste(target, res, palette, state, width),
        ShortcutsPage::QuickPasteKeys => {
            render_settings_quick_paste_keys(target, res, palette, state, width)
        }
    }
}

fn render_settings_shortcuts_main(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let mid = width * 0.5;
    let labels = [
        ("Open Diptych", spacing::LG, 98.0),
        ("Open (Alt 2)", spacing::LG, 130.0),
        ("Open (Alt 3)", spacing::LG, 162.0),
        ("Text Only Paste", mid + 8.0, 98.0),
        ("Save Clipboard", mid + 8.0, 130.0),
        ("Copy & Save", mid + 8.0, 162.0),
    ];
    for (text, x, y) in labels {
        draw_text(
            target,
            res,
            text,
            RectF::new(x, y, x + 100.0, y + 26.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_primary,
        );
    }

    draw_line(target, spacing::LG, 198.0, width - spacing::LG, 198.0, palette.border_subtle);
    draw_text(
        target,
        res,
        "Global Hotkeys — Last 10 Items Copied",
        RectF::new(spacing::LG, 204.0, mid + 40.0, 224.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Click box to record · Del clears",
        RectF::new(mid + 40.0, 204.0, width - spacing::LG, 224.0),
        TextStyle::Meta,
        TextAlign::Trailing,
        palette.text_muted,
    );

    let checks = [
        (
            state.last_ten_send_paste,
            "Send Paste (uncheck = copy only)",
            SettingsHit::ToggleLastTenSendPaste,
        ),
        (
            state.last_ten_update_order,
            "Move pasted clip to top",
            SettingsHit::ToggleLastTenUpdateOrder,
        ),
        (
            state.last_ten_use_active_group,
            "Use currently selected group for Last 10 clips",
            SettingsHit::ToggleLastTenUseGroup,
        ),
    ];
    for (i, (checked, label, hit)) in checks.into_iter().enumerate() {
        draw_settings_checkbox(
            target,
            res,
            palette,
            settings_last_ten_check_rect(i, width),
            checked,
            state.hovered == Some(hit),
            label,
            true,
        );
    }

    for pos in 0..10 {
        let (x, row) = if pos < 5 {
            (spacing::LG, pos)
        } else {
            (mid + 8.0, pos - 5)
        };
        let top = 286.0 + row as f32 * 32.0;
        draw_text(
            target,
            res,
            &format!("Pos {}", pos + 1),
            RectF::new(x, top, x + 50.0, top + 26.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_secondary,
        );
    }

    for (slot, box_rect, win_rect) in settings_shortcut_slots(width) {
        draw_hotkey_slot_control(target, res, palette, state, slot, box_rect, win_rect);
    }

    let pa_rect = settings_per_app_open_rect();
    let pa_label = if state.per_app_entries.is_empty() {
        "Per-App Paste...".to_string()
    } else {
        format!("Per-App Paste ({})...", state.per_app_entries.len())
    };
    fill_round(
        target,
        pa_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::OpenPerAppPaste) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, pa_rect, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        &pa_label,
        pa_rect,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    let pk_rect = settings_popup_keys_open_rect();
    fill_round(
        target,
        pk_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::OpenQuickPasteKeys) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, pk_rect, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Popup Keys...",
        pk_rect,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    if let Some(err) = &state.hotkey_error {
        draw_text(
            target,
            res,
            err,
            RectF::new(spacing::LG, 486.0, width - spacing::LG, 506.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.danger,
        );
    } else {
        draw_text(
            target,
            res,
            "Check Win to include the Windows key without opening Start.",
            RectF::new(spacing::LG, 486.0, width - spacing::LG, 506.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_muted,
        );
    }
}

fn draw_settings_key_box(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    slot: HotkeySlot,
    box_rect: RectF,
    placeholder: &str,
) {
    let recording = state.recording_slot == Some(slot);
    let hovered = state.hovered == Some(SettingsHit::HotkeySlot(slot));
    fill_round(
        target,
        box_rect,
        radii::BUTTON,
        if recording {
            palette.accent_tint
        } else if hovered {
            palette.bg_hover
        } else if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(
        target,
        box_rect,
        radii::BUTTON,
        if recording { 1.5 } else { 1.0 },
        if recording {
            palette.accent_ring
        } else if hovered {
            palette.text_secondary
        } else {
            palette.border_strong
        },
    );
    let raw = state.slot_value(slot);
    let (label, color) = if recording {
        (state.recording_live_label.as_str(), palette.accent_tint_text)
    } else if raw.is_empty() {
        (placeholder, palette.text_muted)
    } else {
        (raw, palette.text_primary)
    };
    draw_text(
        target,
        res,
        label,
        RectF::new(box_rect.left + 6.0, box_rect.top, box_rect.right - 6.0, box_rect.bottom),
        TextStyle::Meta,
        TextAlign::Center,
        color,
    );
}

fn render_settings_per_app_paste(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let back = settings_subpage_back_rect();
    fill_round(
        target,
        back,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::BackToShortcuts) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, back, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "← Back",
        back,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Per-App Paste Overrides",
        RectF::new(back.right + 12.0, 96.0, width - spacing::LG, 122.0),
        TextStyle::Title,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Send a custom paste shortcut when pasting into specific apps (default is Ctrl+V).",
        RectF::new(spacing::LG, 128.0, width - spacing::LG, 146.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );

    let exe_rect = settings_per_app_exe_rect(width);
    let combo_rect = settings_per_app_combo_rect(width);
    let add_rect = settings_per_app_add_rect(width);
    draw_text(
        target,
        res,
        "Executable name",
        RectF::new(exe_rect.left, 155.0, exe_rect.right, 171.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_text(
        target,
        res,
        "Paste shortcut (click to record)",
        RectF::new(combo_rect.left, 155.0, combo_rect.right, 171.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_settings_text_input(
        target,
        res,
        palette,
        exe_rect,
        &state.per_app_exe_draft,
        "e.g. WindowsTerminal.exe",
        "Type exe name...",
        state.active_field == Some(SettingsField::PerAppExe),
        state.caret_visible,
    );
    draw_settings_key_box(
        target,
        res,
        palette,
        state,
        HotkeySlot::PerAppDraft,
        combo_rect,
        "Click to record...",
    );
    fill_round(
        target,
        add_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::AddPerAppPaste) {
            palette.accent_hover
        } else {
            palette.accent_solid
        },
    );
    draw_text(
        target,
        res,
        "Add / Update",
        add_rect,
        TextStyle::Meta,
        TextAlign::Center,
        palette.on_accent,
    );

    draw_text(
        target,
        res,
        "Presets:",
        RectF::new(spacing::LG, 211.0, spacing::LG + 54.0, 233.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    for (idx, rect) in settings_per_app_preset_rects() {
        let (exe, _) = PER_APP_PRESETS[idx];
        fill_round(
            target,
            rect,
            rect.height() * 0.5,
            if state.hovered == Some(SettingsHit::ApplyPerAppPreset(idx)) {
                palette.accent_tint
            } else {
                palette.bg_elevated
            },
        );
        stroke_round(target, rect, rect.height() * 0.5, 1.0, palette.border_subtle);
        draw_text(
            target,
            res,
            exe,
            RectF::new(rect.left + 6.0, rect.top, rect.right - 6.0, rect.bottom),
            TextStyle::Meta,
            TextAlign::Center,
            palette.accent_text,
        );
    }

    let list_box = RectF::new(spacing::LG, 244.0, width - spacing::LG, 470.0);
    fill_round(target, list_box, radii::WELL, palette.bg_sunken);
    stroke_round(target, list_box, radii::WELL, 1.0, palette.border_subtle);
    if state.per_app_entries.is_empty() {
        draw_text(
            target,
            res,
            "No per-app overrides yet — pick a preset above or enter an executable name.",
            list_box,
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        for (i, rem_rect) in settings_per_app_remove_rects(width, state.per_app_entries.len()) {
            let (exe, combo) = &state.per_app_entries[i];
            let top = 250.0 + i as f32 * 30.0;
            draw_text(
                target,
                res,
                exe,
                RectF::new(spacing::LG + 12.0, top, width * 0.54, top + 28.0),
                TextStyle::Body,
                TextAlign::Leading,
                palette.text_primary,
            );
            draw_text(
                target,
                res,
                combo,
                RectF::new(width * 0.54 + 8.0, top, rem_rect.left - 12.0, top + 28.0),
                TextStyle::Meta,
                TextAlign::Trailing,
                palette.accent_text,
            );
            fill_round(
                target,
                rem_rect,
                radii::BUTTON,
                if state.hovered == Some(SettingsHit::RemovePerAppPaste(i)) {
                    palette.danger_tint
                } else {
                    palette.bg_elevated
                },
            );
            stroke_round(target, rem_rect, radii::BUTTON, 1.0, palette.border_subtle);
            draw_text(
                target,
                res,
                "×",
                rem_rect,
                TextStyle::Meta,
                TextAlign::Center,
                palette.danger,
            );
        }
    }

    let (hint, color) = if let Some(err) = &state.hotkey_error {
        (err.as_str(), palette.danger)
    } else if state.per_app_entries.len() > PER_APP_VISIBLE_ROWS {
        (
            "Showing first 7 overrides — click Save to persist changes to config.toml.",
            palette.text_muted,
        )
    } else {
        (
            "Matching is case-insensitive on executable filename. Click Save to apply.",
            palette.text_muted,
        )
    };
    draw_text(
        target,
        res,
        hint,
        RectF::new(spacing::LG, 478.0, width - spacing::LG, 504.0),
        TextStyle::Meta,
        TextAlign::Leading,
        color,
    );
}

fn render_settings_quick_paste_keys(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let back = settings_subpage_back_rect();
    fill_round(
        target,
        back,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::BackToShortcuts) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, back, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "← Back",
        back,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Popup Keyboard Shortcuts",
        RectF::new(back.right + 12.0, 96.0, width - 140.0, 122.0),
        TextStyle::Title,
        TextAlign::Leading,
        palette.text_primary,
    );
    let reset = settings_popup_keys_reset_rect(width);
    fill_round(
        target,
        reset,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::ResetQuickPasteKeys) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, reset, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Reset Defaults",
        reset,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    draw_settings_checkbox(
        target,
        res,
        palette,
        settings_popup_keys_check_rect(0, width),
        state.show_slot_numbers,
        state.hovered == Some(SettingsHit::ToggleShowSlotNumbers),
        "Show 1–9, 0 slot numbers",
        true,
    );
    draw_settings_checkbox(
        target,
        res,
        palette,
        settings_popup_keys_check_rect(1, width),
        state.enable_ctrl_num_paste,
        state.hovered == Some(SettingsHit::ToggleEnableCtrlNumPaste),
        "Enable Ctrl+1..0 quick paste",
        true,
    );

    let mid = width * 0.5;
    for (idx, box_rect) in settings_popup_key_slots(width) {
        let col_start = if idx < 9 { spacing::LG } else { mid + 8.0 };
        draw_text(
            target,
            res,
            POPUP_KEY_LABELS[idx],
            RectF::new(col_start, box_rect.top, col_start + 110.0, box_rect.bottom),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_primary,
        );
        draw_settings_key_box(
            target,
            res,
            palette,
            state,
            HotkeySlot::PopupKey(idx),
            box_rect,
            "Unbound",
        );
    }

    let (hint, color) = if let Some(err) = &state.hotkey_error {
        (err.as_str(), palette.danger)
    } else {
        (
            "Click any box to rebind (Del clears). Arrows, Enter, Esc, and Backspace stay reserved for navigation.",
            palette.text_muted,
        )
    };
    draw_text(
        target,
        res,
        hint,
        RectF::new(spacing::LG, 448.0, width - spacing::LG, 496.0),
        TextStyle::Meta,
        TextAlign::Leading,
        color,
    );
}

fn render_settings_copy_buffers(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let inner_left = spacing::LG + 12.0;
    let inner_w = (width - spacing::LG * 2.0 - 24.0).max(360.0);
    let col_gap = 12.0;
    let col_w = ((inner_w - col_gap * 2.0) / 3.0).floor();

    for (buf, &filled) in state.buffer_filled.iter().enumerate() {
        let card_top = 100.0 + buf as f32 * 116.0;
        let card = RectF::new(spacing::LG, card_top, width - spacing::LG, card_top + 104.0);
        fill_round(target, card, radii::WELL, palette.bg_elevated);
        stroke_round(target, card, radii::WELL, 1.0, palette.border_subtle);

        draw_text(
            target,
            res,
            &format!("Copy Buffer {}", buf + 1),
            RectF::new(inner_left, card_top + 8.0, inner_left + 160.0, card_top + 28.0),
            TextStyle::BodyStrong,
            TextAlign::Leading,
            palette.text_primary,
        );
        let status = if filled { "Has saved clip" } else { "Empty" };
        draw_text(
            target,
            res,
            status,
            RectF::new(width - spacing::LG - 140.0, card_top + 8.0, width - spacing::LG - 12.0, card_top + 28.0),
            TextStyle::Meta,
            TextAlign::Trailing,
            if filled {
                palette.accent_text
            } else {
                palette.text_muted
            },
        );
        for (c, lbl) in ["Copy", "Paste", "Cut"].into_iter().enumerate() {
            let x0 = inner_left + c as f32 * (col_w + col_gap);
            draw_text(
                target,
                res,
                lbl,
                RectF::new(x0, card_top + 34.0, x0 + col_w, card_top + 52.0),
                TextStyle::Meta,
                TextAlign::Leading,
                palette.text_secondary,
            );
        }
    }

    for (slot, box_rect, win_rect) in settings_buffer_slots(width) {
        draw_hotkey_slot_control(target, res, palette, state, slot, box_rect, win_rect);
    }

    if let Some(err) = &state.hotkey_error {
        draw_text(
            target,
            res,
            err,
            RectF::new(spacing::LG, 456.0, width - spacing::LG, 502.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.danger,
        );
    } else {
        draw_text(
            target,
            res,
            "Click any slot to record a global shortcut (Del clears). Buffers are also in each clip's right-click menu.",
            RectF::new(spacing::LG, 456.0, width - spacing::LG, 502.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_muted,
        );
    }
}

fn is_builtin_format_name(name: &str) -> bool {
    matches!(
        name,
        "CF_UNICODETEXT"
            | "CF_TEXT"
            | "CF_OEMTEXT"
            | "PNG"
            | "CF_DIB"
            | "CF_DIBV5"
            | "HTML Format"
            | "Rich Text Format"
            | "CF_HDROP"
    )
}

fn render_settings_types(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let mid = width * 0.5;
    let info_card = RectF::new(spacing::LG, 96.0, width - spacing::LG, 152.0);
    fill_round(target, info_card, radii::WELL, palette.bg_elevated);
    stroke_round(target, info_card, radii::WELL, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        "Built-in lossless formats (always captured)",
        RectF::new(spacing::LG + 12.0, 102.0, width - spacing::LG - 12.0, 120.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "CF_UNICODETEXT · PNG · CF_DIB / CF_DIBV5 · HTML Format · Rich Text Format · CF_HDROP",
        RectF::new(spacing::LG + 12.0, 122.0, width - spacing::LG - 12.0, 146.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );

    draw_text(
        target,
        res,
        "Custom Format Allowlist",
        RectF::new(spacing::LG, 164.0, mid - 8.0, 182.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_settings_text_input(
        target,
        res,
        palette,
        settings_custom_fmt_input_rect(width),
        &state.custom_format_draft,
        "Format name...",
        "Type format name...",
        state.active_field == Some(SettingsField::CustomFormat),
        state.caret_visible,
    );
    let add_btn = settings_custom_fmt_add_rect(width);
    fill_round(
        target,
        add_btn,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::AddCustomFormat) {
            palette.accent_hover
        } else {
            palette.accent_solid
        },
    );
    draw_text(
        target,
        res,
        "Add",
        add_btn,
        TextStyle::Meta,
        TextAlign::Center,
        palette.on_accent,
    );

    let left_box = RectF::new(spacing::LG, 222.0, mid - 8.0, 476.0);
    fill_round(target, left_box, radii::WELL, palette.bg_sunken);
    stroke_round(target, left_box, radii::WELL, 1.0, palette.border_subtle);
    if state.custom_formats.is_empty() {
        draw_text(
            target,
            res,
            "No custom formats added yet",
            left_box,
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        for (i, rem_rect) in settings_custom_fmt_remove_rects(width, state.custom_formats.len()) {
            let top = 228.0 + i as f32 * 30.0;
            draw_text(
                target,
                res,
                &state.custom_formats[i],
                RectF::new(spacing::LG + 10.0, top, rem_rect.left - 6.0, top + 28.0),
                TextStyle::Meta,
                TextAlign::Leading,
                palette.text_primary,
            );
            fill_round(
                target,
                rem_rect,
                radii::BUTTON,
                if state.hovered == Some(SettingsHit::RemoveCustomFormat(i)) {
                    palette.danger_tint
                } else {
                    palette.bg_elevated
                },
            );
            stroke_round(target, rem_rect, radii::BUTTON, 1.0, palette.border_subtle);
            draw_text(
                target,
                res,
                "×",
                rem_rect,
                TextStyle::Meta,
                TextAlign::Center,
                palette.danger,
            );
        }
    }

    draw_text(
        target,
        res,
        "On Clipboard Now",
        RectF::new(mid + 8.0, 164.0, width - spacing::LG - 84.0, 182.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    let ref_btn = settings_clip_fmt_refresh_rect(width);
    fill_round(
        target,
        ref_btn,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::RefreshClipboardFormats) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, ref_btn, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Refresh",
        ref_btn,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Click + Add to allowlist an unlisted clipboard format",
        RectF::new(mid + 8.0, 190.0, width - spacing::LG, 212.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );

    let right_box = RectF::new(mid + 8.0, 222.0, width - spacing::LG, 476.0);
    fill_round(target, right_box, radii::WELL, palette.bg_sunken);
    stroke_round(target, right_box, radii::WELL, 1.0, palette.border_subtle);
    if state.live_clipboard_formats.is_empty() {
        draw_text(
            target,
            res,
            "Clipboard is empty (click Refresh)",
            right_box,
            TextStyle::Meta,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        for (i, btn_rect) in
            settings_clip_fmt_add_rects(width, state.live_clipboard_formats.len())
        {
            let name = &state.live_clipboard_formats[i];
            let top = 228.0 + i as f32 * 30.0;
            draw_text(
                target,
                res,
                name,
                RectF::new(mid + 18.0, top, btn_rect.left - 6.0, top + 28.0),
                TextStyle::Meta,
                TextAlign::Leading,
                palette.text_primary,
            );
            let builtin = is_builtin_format_name(name);
            let already = state
                .custom_formats
                .iter()
                .any(|f| f.eq_ignore_ascii_case(name));
            if builtin || already {
                draw_text(
                    target,
                    res,
                    if builtin { "Built-in" } else { "Added" },
                    btn_rect,
                    TextStyle::Meta,
                    TextAlign::Center,
                    palette.text_muted,
                );
            } else {
                fill_round(
                    target,
                    btn_rect,
                    radii::BUTTON,
                    if state.hovered == Some(SettingsHit::AddClipboardFormat(i)) {
                        palette.accent_tint
                    } else {
                        palette.bg_elevated
                    },
                );
                stroke_round(target, btn_rect, radii::BUTTON, 1.0, palette.border_strong);
                draw_text(
                    target,
                    res,
                    "+ Add",
                    btn_rect,
                    TextStyle::Meta,
                    TextAlign::Center,
                    palette.accent_text,
                );
            }
        }
    }

    let extra_note = if state.custom_formats.len() > TYPES_VISIBLE_ROWS {
        format!(
            "Showing first {TYPES_VISIBLE_ROWS} of {} custom formats.",
            state.custom_formats.len()
        )
    } else {
        "Custom formats are captured verbatim without transcoding.".to_string()
    };
    draw_text(
        target,
        res,
        &extra_note,
        RectF::new(spacing::LG, 482.0, width - spacing::LG, 504.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
}

fn render_settings_stats_about(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &SettingsState,
    width: f32,
) {
    let card1 = RectF::new(spacing::LG, 98.0, width - spacing::LG, 224.0);
    fill_round(target, card1, radii::WELL, palette.bg_elevated);
    stroke_round(target, card1, radii::WELL, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        "Database Summary",
        RectF::new(spacing::LG + 12.0, 104.0, width - 140.0, 128.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    let ref_btn = settings_stats_refresh_rect(width);
    fill_round(
        target,
        ref_btn,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::RefreshStats) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, ref_btn, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Refresh",
        ref_btn,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    let total_disk = state
        .stats_sqlite_bytes
        .saturating_add(state.stats_external_bytes);
    let metrics = [
        ("Stored Clips", state.stats_clip_count.to_string()),
        ("Pinned Clips", state.stats_pinned_count.to_string()),
        ("Groups", state.stats_group_count.to_string()),
        ("SQLite Metadata", format_bytes(state.stats_sqlite_bytes)),
        (
            "External Blobs",
            format!(
                "{} ({} files)",
                format_bytes(state.stats_external_bytes),
                state.stats_external_files
            ),
        ),
        ("Total Disk", format_bytes(total_disk)),
    ];
    let col_w = (width - spacing::LG * 2.0 - 24.0) / 3.0;
    for (idx, (label, val)) in metrics.into_iter().enumerate() {
        let col = idx % 3;
        let row = idx / 3;
        let x0 = spacing::LG + 12.0 + col as f32 * col_w;
        let y0 = 136.0 + row as f32 * 40.0;
        draw_text(
            target,
            res,
            label,
            RectF::new(x0, y0, x0 + col_w - 8.0, y0 + 16.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.text_muted,
        );
        draw_text(
            target,
            res,
            &val,
            RectF::new(x0, y0 + 16.0, x0 + col_w - 8.0, y0 + 36.0),
            TextStyle::BodyStrong,
            TextAlign::Leading,
            palette.text_primary,
        );
    }

    let card2 = RectF::new(spacing::LG, 236.0, width - spacing::LG, 350.0);
    fill_round(target, card2, radii::WELL, palette.bg_elevated);
    stroke_round(target, card2, radii::WELL, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        "Usage Odometer",
        RectF::new(spacing::LG + 12.0, 242.0, width - 150.0, 266.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    let reset_btn = settings_stats_reset_trip_rect(width);
    fill_round(
        target,
        reset_btn,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::ResetTripOdometer) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, reset_btn, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        "Reset Trip",
        reset_btn,
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );
    let mid = width * 0.5;
    draw_text(
        target,
        res,
        "All-Time Odometer",
        RectF::new(spacing::LG + 12.0, 276.0, mid - 8.0, 294.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_text(
        target,
        res,
        &format!(
            "Copies: {}   ·   Pastes: {}",
            state.stats_copies, state.stats_pastes
        ),
        RectF::new(spacing::LG + 12.0, 296.0, mid - 8.0, 324.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Trip Odometer",
        RectF::new(mid + 12.0, 276.0, width - spacing::LG - 12.0, 294.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_text(
        target,
        res,
        &format!(
            "Copies: {}   ·   Pastes: {}",
            state.stats_trip_copies, state.stats_trip_pastes
        ),
        RectF::new(mid + 12.0, 296.0, width - spacing::LG - 12.0, 324.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.accent_text,
    );

    let card3 = RectF::new(spacing::LG, 362.0, width - spacing::LG, 498.0);
    fill_round(target, card3, radii::WELL, palette.bg_elevated);
    stroke_round(target, card3, radii::WELL, 1.0, palette.border_subtle);
    let ver = if state.app_version.is_empty() {
        env!("CARGO_PKG_VERSION")
    } else {
        state.app_version.as_str()
    };
    draw_text(
        target,
        res,
        &format!("Diptych v{ver}  ·  MIT License"),
        RectF::new(spacing::LG + 12.0, 372.0, width - spacing::LG - 12.0, 394.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        "Clean-room Windows clipboard manager · Native Rust + Win32 + Direct2D · Zero telemetry",
        RectF::new(spacing::LG + 12.0, 396.0, width - spacing::LG - 12.0, 416.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    draw_text(
        target,
        res,
        "Repository: https://github.com/Deanx270/diptych",
        RectF::new(spacing::LG + 12.0, 420.0, width - spacing::LG - 12.0, 438.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.accent_text,
    );
    draw_text(
        target,
        res,
        "Database:",
        RectF::new(spacing::LG + 12.0, 444.0, spacing::LG + 74.0, 464.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    draw_text(
        target,
        res,
        &state.active_db_path,
        RectF::new(spacing::LG + 78.0, 444.0, width - spacing::LG - 12.0, 464.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    draw_text(
        target,
        res,
        "Config:",
        RectF::new(spacing::LG + 12.0, 466.0, spacing::LG + 74.0, 488.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    draw_text(
        target,
        res,
        &state.config_path,
        RectF::new(spacing::LG + 78.0, 466.0, width - spacing::LG - 12.0, 488.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
}

pub fn render_properties(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PropertiesState,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_properties_inner(target, res, palette, state, width, height);
    });
}

fn render_properties_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PropertiesState,
    width: f32,
    height: f32,
) {
    let clear = colorf(palette.bg_surface);
    // SAFETY: Caller invokes `render_properties` on a live render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    fill_rect(
        target,
        RectF::new(0.0, 0.0, width, PROPERTIES_HEADER_HEIGHT),
        palette.bg_elevated,
    );
    draw_line(
        target,
        0.0,
        PROPERTIES_HEADER_HEIGHT,
        width,
        PROPERTIES_HEADER_HEIGHT,
        palette.border_subtle,
    );
    let title = state
        .clip_id
        .map_or_else(|| "Clip Properties".to_string(), |id| format!("Clip #{}", id.0));
    draw_text(
        target,
        res,
        &title,
        RectF::new(spacing::LG, 0.0, 220.0, PROPERTIES_HEADER_HEIGHT),
        TextStyle::Title,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        &format!("{} · {}", state.kind_label, state.age_label),
        RectF::new(width - 200.0, 0.0, width - spacing::LG, PROPERTIES_HEADER_HEIGHT),
        TextStyle::Meta,
        TextAlign::Trailing,
        palette.text_muted,
    );

    let meta_rect = RectF::new(spacing::LG, 60.0, width - spacing::LG, 98.0);
    fill_round(target, meta_rect, radii::WELL, palette.bg_elevated);
    stroke_round(target, meta_rect, radii::WELL, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        &format!(
            "Source: {}   ·   Stored: {}   ·   Raw: {}",
            state.source_app,
            format_bytes(state.stored_bytes),
            format_bytes(state.raw_bytes)
        ),
        RectF::new(meta_rect.left + 10.0, meta_rect.top, meta_rect.right - 10.0, meta_rect.bottom),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );

    let pin_rect = properties_pin_rect();
    draw_chip_hovered(
        target,
        res,
        pin_rect,
        if state.pinned { "Pinned" } else { "Pin to top" },
        state.pinned,
        state.hovered == Some(PropertiesHit::TogglePin),
        palette,
    );
    let grp_rect = properties_group_rect(width);
    draw_chip_hovered(
        target,
        res,
        grp_rect,
        &state.group_label(),
        state.group_id.is_some(),
        state.hovered == Some(PropertiesHit::CycleGroup),
        palette,
    );

    draw_text(
        target,
        res,
        "Stored formats (lossless)",
        RectF::new(spacing::LG, 144.0, width - spacing::LG, 162.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    let fmt_rect = RectF::new(spacing::LG, 164.0, width - spacing::LG, 192.0);
    fill_round(target, fmt_rect, radii::BUTTON, palette.bg_sunken);
    stroke_round(target, fmt_rect, radii::BUTTON, 1.0, palette.border_subtle);
    draw_text(
        target,
        res,
        &state.formats_text,
        RectF::new(fmt_rect.left + 8.0, fmt_rect.top, fmt_rect.right - 8.0, fmt_rect.bottom),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );

    let text_rect = properties_text_rect(width, height);
    fill_round(
        target,
        text_rect,
        radii::WELL,
        if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_surface
        },
    );
    stroke_round(
        target,
        text_rect,
        radii::WELL,
        if state.editing_text { 1.5 } else { 1.0 },
        if state.editing_text {
            palette.accent_ring
        } else {
            palette.border_strong
        },
    );
    if let Some(body) = &state.editable_text {
        let inner = RectF::new(
            text_rect.left + 10.0,
            text_rect.top + 8.0,
            text_rect.right - 10.0,
            text_rect.bottom - 8.0,
        );
        draw_text(
            target,
            res,
            body,
            inner,
            TextStyle::Mono,
            TextAlign::Leading,
            palette.text_primary,
        );
        if state.editing_text && state.caret_visible {
            let last_line = body.rsplit('\n').next().unwrap_or(body);
            let line_idx = body.chars().filter(|&c| c == '\n').count() as f32;
            let cx = (inner.left + measure_text_width(res, last_line, TextStyle::Mono))
                .clamp(inner.left, inner.right - 2.0);
            let cy = (inner.top + line_idx * 16.0).clamp(inner.top, inner.bottom - 16.0);
            fill_rect(target, RectF::new(cx, cy, cx + 1.5, cy + 15.0), palette.accent_ring);
        }
    } else {
        draw_text(
            target,
            res,
            "Binary/image clip — text editing unavailable.",
            text_rect,
            TextStyle::Body,
            TextAlign::Center,
            palette.text_muted,
        );
    }

    let footer_top = height - PROPERTIES_FOOTER_HEIGHT;
    fill_rect(
        target,
        RectF::new(0.0, footer_top, width, height),
        palette.bg_elevated,
    );
    draw_line(target, 0.0, footer_top, width, footer_top, palette.border_subtle);
    if let Some(msg) = &state.status {
        draw_text(
            target,
            res,
            msg,
            RectF::new(spacing::LG, footer_top, width - 290.0, height),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.danger,
        );
    }

    let cancel = properties_cancel_rect(width, height);
    fill_round(
        target,
        cancel,
        radii::BUTTON,
        if state.hovered == Some(PropertiesHit::Cancel) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, cancel, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(target, res, "Cancel", cancel, TextStyle::Meta, TextAlign::Center, palette.text_primary);

    let save = properties_save_rect(width, height);
    fill_round(
        target,
        save,
        radii::BUTTON,
        if state.hovered == Some(PropertiesHit::Save) {
            palette.bg_hover
        } else {
            palette.bg_surface
        },
    );
    stroke_round(target, save, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(target, res, "Save", save, TextStyle::Meta, TextAlign::Center, palette.text_primary);

    let sp = properties_save_paste_rect(width, height);
    fill_round(
        target,
        sp,
        radii::BUTTON,
        if state.hovered == Some(PropertiesHit::SaveAndPaste) {
            palette.accent_hover
        } else {
            palette.accent_solid
        },
    );
    draw_text(
        target,
        res,
        "Save & Paste",
        sp,
        TextStyle::BodyStrong,
        TextAlign::Center,
        palette.on_accent,
    );

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

pub fn render_tooltip(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &TooltipState,
    bitmap: Option<&ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_tooltip_inner(target, res, palette, state, bitmap, width, height);
    });
}

fn render_tooltip_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &TooltipState,
    bitmap: Option<&ID2D1Bitmap>,
    width: f32,
    height: f32,
) {
    let clear = colorf(palette.bg_elevated);
    // SAFETY: Caller invokes `render_tooltip` on a live render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    let footer_top = (height - TOOLTIP_FOOTER_HEIGHT).max(TOOLTIP_PAD);
    let body = RectF::new(
        TOOLTIP_PAD,
        TOOLTIP_PAD,
        (width - TOOLTIP_PAD).max(TOOLTIP_PAD + 1.0),
        (footer_top - TOOLTIP_PAD * 0.6).max(TOOLTIP_PAD + 1.0),
    );

    if let Some(bmp) = bitmap {
        // SAFETY: Valid bitmap created against this render target; GetSize is read-only.
        let sz = unsafe { bmp.GetSize() };
        fill_round(target, body, radii::THUMB, palette.bg_sunken);
        let dest = fit_bitmap_rect(
            sz.width.max(1.0) as u32,
            sz.height.max(1.0) as u32,
            body,
            2.0,
        );
        unsafe {
            target.DrawBitmap(
                bmp,
                Some(&d2d_rect(dest)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        stroke_round(target, body, radii::THUMB, 1.0, palette.border_subtle);
    } else if let Some(text) = &state.text {
        draw_text(
            target,
            res,
            text,
            body,
            TextStyle::BodyWrap,
            TextAlign::Leading,
            palette.text_primary,
        );
    }

    fill_rect(
        target,
        RectF::new(0.0, footer_top, width, height),
        palette.bg_sunken,
    );
    draw_line(target, 0.0, footer_top, width, footer_top, palette.border_subtle);
    draw_text(
        target,
        res,
        &state.footer,
        RectF::new(TOOLTIP_PAD, footer_top, width - TOOLTIP_PAD, height),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_muted,
    );
    stroke_round(
        target,
        RectF::new(0.5, 0.5, (width - 0.5).max(1.0), (height - 0.5).max(1.0)),
        radii::WELL,
        1.0,
        palette.border_strong,
    );

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

pub fn render_compare(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &CompareState,
    width: f32,
    height: f32,
) {
    with_frame_brush(target, || {
        render_compare_inner(target, res, palette, state, width, height);
    });
}

fn render_compare_inner(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &CompareState,
    width: f32,
    height: f32,
) {
    let clear = colorf(palette.bg_surface);
    // SAFETY: Caller invokes `render_compare` on a live render target before presenting.
    unsafe {
        target.BeginDraw();
        target.Clear(Some(&clear));
    }

    fill_rect(
        target,
        RectF::new(0.0, 0.0, width, COMPARE_HEADER_HEIGHT),
        palette.bg_elevated,
    );
    draw_line(
        target,
        0.0,
        COMPARE_HEADER_HEIGHT,
        width,
        COMPARE_HEADER_HEIGHT,
        palette.border_subtle,
    );
    draw_text(
        target,
        res,
        &format!("{}  vs  {}", state.left_label, state.right_label),
        RectF::new(spacing::LG, 0.0, width - 140.0, COMPARE_HEADER_HEIGHT),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    draw_text(
        target,
        res,
        &format!("+{}  −{}", state.added, state.removed),
        RectF::new(width - 130.0, 0.0, width - spacing::LG, COMPARE_HEADER_HEIGHT),
        TextStyle::Meta,
        TextAlign::Trailing,
        palette.text_secondary,
    );

    let body = RectF::new(0.0, COMPARE_HEADER_HEIGHT, width, height);
    if state.lines.is_empty() {
        draw_text(
            target,
            res,
            "Select two text clips and press Alt+D to compare.",
            body,
            TextStyle::Body,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
        push_clip(target, body);
        let mut y = body.top - state.scroll_px;
        for line in &state.lines {
            let bottom = y + COMPARE_LINE_HEIGHT;
            if bottom >= body.top && y <= body.bottom {
                let row = RectF::new(0.0, y, width, bottom);
                let (bg, fg, prefix) = match line.kind {
                    DiffKind::Same => (None, palette.text_secondary, " "),
                    DiffKind::Added => (Some(palette.success_tint), palette.success, "+"),
                    DiffKind::Removed => (Some(palette.danger_tint), palette.danger, "−"),
                };
                if let Some(fill) = bg {
                    fill_rect(target, row, fill);
                }
                draw_text(
                    target,
                    res,
                    prefix,
                    RectF::new(spacing::SM, y, spacing::SM + 16.0, bottom),
                    TextStyle::Mono,
                    TextAlign::Center,
                    fg,
                );
                draw_text(
                    target,
                    res,
                    &line.text,
                    RectF::new(spacing::SM + 20.0, y, width - spacing::SM, bottom),
                    TextStyle::Mono,
                    TextAlign::Leading,
                    fg,
                );
            }
            y = bottom;
        }
        pop_clip(target);
    }

    unsafe {
        let _ = target.EndDraw(None, None);
    }
}

fn draw_thumb_or_badge(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    rect: RectF,
    bitmap: Option<&ID2D1Bitmap>,
    badge: &str,
    accent: bool,
    palette: &ThemePalette,
) {
    fill_round(target, rect, radii::THUMB, palette.bg_sunken);
    if let Some(bmp) = bitmap {
        // SAFETY: Valid bitmap created against this render target; GetSize is read-only.
        let size = unsafe { bmp.GetSize() };
        let dest = fit_bitmap_rect(
            size.width.max(1.0) as u32,
            size.height.max(1.0) as u32,
            rect,
            2.0,
        );
        unsafe {
            target.DrawBitmap(
                bmp,
                Some(&d2d_rect(dest)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        stroke_round(target, rect, radii::THUMB, 1.0, palette.border_subtle);
    } else {
        stroke_round(target, rect, radii::THUMB, 1.0, palette.border_subtle);
        draw_text(
            target,
            res,
            badge,
            rect,
            TextStyle::Meta,
            TextAlign::Center,
            if accent {
                palette.accent_tint_text
            } else {
                palette.text_secondary
            },
        );
    }
}

fn draw_chip_hovered(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    rect: RectF,
    label: &str,
    active: bool,
    hovered: bool,
    palette: &ThemePalette,
) {
    let radius = rect.height() * 0.5;
    if active {
        fill_round(target, rect, radius, palette.accent_tint);
        stroke_round(target, rect, radius, 1.0, palette.accent_ring);
    } else {
        fill_round(
            target,
            rect,
            radius,
            if hovered {
                palette.bg_hover
            } else {
                palette.bg_surface
            },
        );
        stroke_round(
            target,
            rect,
            radius,
            1.0,
            if hovered {
                palette.border_strong
            } else {
                palette.border_subtle
            },
        );
    }
    draw_text(
        target,
        res,
        label,
        rect,
        TextStyle::Meta,
        TextAlign::Center,
        if active {
            palette.accent_tint_text
        } else if hovered {
            palette.text_primary
        } else {
            palette.text_secondary
        },
    );
}

fn draw_brand_mark(target: &ID2D1HwndRenderTarget, rect: RectF, palette: &ThemePalette) {
    fill_round(target, rect, radii::THUMB, palette.brand_deep);
    let pad = 4.0;
    let back = RectF::new(
        rect.left + pad + 4.0,
        rect.top + pad,
        rect.right - pad,
        rect.bottom - pad - 4.0,
    );
    let front = RectF::new(
        rect.left + pad,
        rect.top + pad + 4.0,
        rect.right - pad - 4.0,
        rect.bottom - pad,
    );
    stroke_round(target, back, 2.0, 2.0, ThemePalette::DARK.bg_surface);
    stroke_round(target, front, 2.0, 2.0, palette.on_accent);
}

fn fit_bitmap_rect(img_w: u32, img_h: u32, bounds: RectF, pad: f32) -> RectF {
    let avail_w = (bounds.width() - pad * 2.0).max(1.0);
    let avail_h = (bounds.height() - pad * 2.0).max(1.0);
    if img_w == 0 || img_h == 0 {
        return bounds;
    }
    let scale = (avail_w / img_w as f32).min(avail_h / img_h as f32);
    let w = img_w as f32 * scale;
    let h = img_h as f32 * scale;
    let left = bounds.left + (bounds.width() - w) * 0.5;
    let top = bounds.top + (bounds.height() - h) * 0.5;
    RectF::new(left, top, left + w, top + h)
}

fn fit_bitmap_leading(img_w: u32, img_h: u32, bounds: RectF) -> RectF {
    let avail_w = bounds.width().max(1.0);
    let avail_h = bounds.height().max(1.0);
    if img_w == 0 || img_h == 0 {
        return bounds;
    }
    let scale = (avail_w / img_w as f32).min(avail_h / img_h as f32);
    let w = img_w as f32 * scale;
    let h = img_h as f32 * scale;
    let top = bounds.top + (avail_h - h) * 0.5;
    RectF::new(bounds.left, top, bounds.left + w, top + h)
}
