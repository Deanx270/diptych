use std::collections::HashMap;

use diptych_core::{ClipId, ClipKind, format_bytes};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, ID2D1Bitmap, ID2D1HwndRenderTarget,
};

use crate::d2d::{
    D2dResources, TextAlign, TextStyle, colorf, create_bitmap_from_png, d2d_rect, draw_line,
    draw_text, fill_rect, fill_round, measure_text_width, pop_clip, push_clip, stroke_round,
};
use crate::state::{
    FilterChip, POPUP_FOOTER_HEIGHT, POPUP_GROUP_BAR_HEIGHT, POPUP_HEADER_HEIGHT,
    POPUP_SLOT_GUTTER, POPUP_TEXT_ROW_DOUBLE, PopupHit, PopupState, PreviewContent, RectF,
    SETTINGS_FOOTER_HEIGHT, SETTINGS_HEADER_HEIGHT, STORAGE_EXPANDED_EXTRA, STORAGE_FILTER_HEIGHT,
    STORAGE_FOOTER_HEIGHT, STORAGE_ROW_HEIGHT, STORAGE_SUMMARY_HEIGHT, SettingsHit, SettingsState,
    StorageChip, StorageHit, StorageState, popup_chip_rects, popup_list_rect_for,
    popup_paste_button_rect, popup_preview_rect, popup_preview_toggle_rect,
    popup_search_clear_rect, popup_search_rect, popup_storage_link_rect, quick_slot_label,
    settings_cancel_rect, settings_excluded_rect, settings_hotkey_rect, settings_max_bytes_rect,
    settings_max_clips_rect, settings_placement_rects, settings_save_rect, settings_theme_rects,
    settings_toggle_rect, storage_chip_rects, storage_delete_button_rect,
    storage_select_visible_rect, storage_undo_button_rect,
};
use crate::theme::{ThemeMode, ThemePalette, radii, spacing};

pub fn render_popup(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PopupState,
    thumbs: &HashMap<ClipId, ID2D1Bitmap>,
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
    let right_pad = match (has_query, state.always_on_top) {
        (true, true) => 68.0,
        (true, false) => 30.0,
        (false, true) => 46.0,
        (false, false) => 10.0,
    };
    let text_right = (search_rect.right - right_pad).max(search_rect.left + 20.0);
    let (search_text, search_color) = if has_query {
        (state.query.as_str(), palette.text_primary)
    } else {
        ("Search...", palette.text_muted)
    };
    draw_text(
        target,
        res,
        search_text,
        RectF::new(
            search_rect.left + 10.0,
            search_rect.top,
            text_right,
            search_rect.bottom,
        ),
        TextStyle::Input,
        TextAlign::Leading,
        search_color,
    );
    if state.search_focused && state.caret_visible {
        let query_w = measure_text_width(res, &state.query, TextStyle::Input);
        let caret_x = (search_rect.left + 10.0 + query_w).clamp(search_rect.left + 10.0, text_right - 1.5);
        fill_rect(
            target,
            RectF::new(caret_x, search_rect.top + 7.0, caret_x + 1.5, search_rect.bottom - 7.0),
            palette.accent_ring,
        );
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
            let placeholder = if prompt.assign_clip.is_some() {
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
        render_preview_pane(target, res, palette, state, preview_rect, width, height);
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
            let paint_rect = RectF::new(
                row_rect.left,
                row_rect.top,
                row_right_edge,
                row_rect.bottom.min(list_rect.bottom),
            );
            last_bottom = paint_rect.bottom;

            if selected {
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
                stroke_round(target, sel_rect, radii::ROW, 1.5, palette.accent_ring);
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
            prev_selected = selected;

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
                        (
                            TextStyle::BodyWrap,
                            RectF::new(
                                content_left,
                                row_rect.top + 7.0,
                                content_right,
                                row_rect.bottom - 7.0,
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
    let hint = if let Some(msg) = state.status_hint.as_deref() {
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

fn render_preview_pane(
    target: &ID2D1HwndRenderTarget,
    res: &D2dResources,
    palette: &ThemePalette,
    state: &PopupState,
    rect: RectF,
    width: f32,
    height: f32,
) {
    let pad = spacing::MD;
    let content_rect = RectF::new(
        rect.left + pad,
        rect.top + pad,
        rect.right - pad,
        rect.bottom - pad - 42.0,
    );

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
                (content_rect.bottom - 52.0).max(content_rect.top + 80.0),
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
            png_bytes,
        } => {
            let img_box = RectF::new(
                content_rect.left,
                content_rect.top,
                content_rect.right,
                (content_rect.bottom - 66.0).max(content_rect.top + 96.0),
            );
            fill_round(target, img_box, radii::WELL, palette.bg_sunken);
            stroke_round(target, img_box, radii::WELL, 1.0, palette.border_subtle);

            if let Some(bitmap) = create_bitmap_from_png(target, png_bytes) {
                let dest = fit_bitmap_rect(*img_w, *img_h, img_box, spacing::SM);
                // SAFETY: Valid bitmap created against this render target.
                unsafe {
                    target.DrawBitmap(
                        &bitmap,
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
                    img_box.bottom + 6.0,
                    content_rect.right,
                    img_box.bottom + 24.0,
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
    draw_text(
        target,
        res,
        "Largest first · One row per clip",
        RectF::new(
            width - 230.0,
            filter_top,
            width - spacing::MD,
            filter_top + STORAGE_FILTER_HEIGHT,
        ),
        TextStyle::Meta,
        TextAlign::Trailing,
        palette.text_muted,
    );

    let list_top = STORAGE_SUMMARY_HEIGHT + STORAGE_FILTER_HEIGHT;
    let list_bottom = height - STORAGE_FOOTER_HEIGHT;
    fill_rect(target, RectF::new(0.0, list_top, width, list_bottom), palette.bg_surface);

    if state.rows.is_empty() {
        draw_text(
            target,
            res,
            "No clips match this filter.",
            RectF::new(0.0, list_top, width, list_bottom),
            TextStyle::Body,
            TextAlign::Center,
            palette.text_muted,
        );
    } else {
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
    fill_round(target, sel_btn, radii::BUTTON, palette.bg_surface);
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
            palette.accent_solid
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

    draw_text(
        target,
        res,
        "Global hotkey",
        RectF::new(spacing::LG, 64.0, 166.0, 94.0),
        TextStyle::BodyStrong,
        TextAlign::Leading,
        palette.text_primary,
    );
    let hk_rect = settings_hotkey_rect(width);
    let hk_hovered = state.hovered == Some(SettingsHit::HotkeyButton);
    fill_round(
        target,
        hk_rect,
        radii::BUTTON,
        if state.recording_hotkey {
            palette.accent_tint
        } else if hk_hovered {
            palette.bg_hover
        } else if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(
        target,
        hk_rect,
        radii::BUTTON,
        if state.recording_hotkey { 1.5 } else { 1.0 },
        if state.recording_hotkey {
            palette.accent_ring
        } else if hk_hovered {
            palette.text_secondary
        } else {
            palette.border_strong
        },
    );
    draw_text(
        target,
        res,
        state.hotkey_label.as_str(),
        RectF::new(hk_rect.left + 10.0, hk_rect.top, hk_rect.right - 10.0, hk_rect.bottom),
        TextStyle::Body,
        TextAlign::Center,
        if state.recording_hotkey {
            palette.accent_tint_text
        } else {
            palette.text_primary
        },
    );
    if let Some(err) = &state.hotkey_error {
        draw_text(
            target,
            res,
            err,
            RectF::new(172.0, 96.0, width - spacing::LG, 114.0),
            TextStyle::Meta,
            TextAlign::Leading,
            palette.danger,
        );
    }

    draw_text(
        target,
        res,
        "Theme",
        RectF::new(spacing::LG, 120.0, 166.0, 146.0),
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
        RectF::new(spacing::LG, 158.0, 166.0, 184.0),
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

    let toggles = [
        (state.autostart, "Start Diptych with Windows", SettingsHit::ToggleAutostart),
        (
            state.hide_on_hotkey_if_visible,
            "Hide popup on hotkey if already open",
            SettingsHit::ToggleHideOnHotkey,
        ),
        (
            state.paste_after_select,
            "Paste immediately after selection",
            SettingsHit::TogglePasteAfterSelect,
        ),
        (
            state.update_order_on_paste,
            "Move pasted clip to top of list",
            SettingsHit::ToggleUpdateOrderOnPaste,
        ),
    ];
    for (i, (checked, label, hit)) in toggles.into_iter().enumerate() {
        let row = settings_toggle_rect(i, width);
        if state.hovered == Some(hit) {
            fill_round(target, row, radii::ROW, palette.bg_hover);
        }
        let box_rect = RectF::new(row.left, row.top + 3.0, row.left + 18.0, row.top + 21.0);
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
            RectF::new(box_rect.right + 10.0, row.top, row.right, row.bottom),
            TextStyle::Body,
            TextAlign::Leading,
            palette.text_primary,
        );
    }

    let clips_rect = settings_max_clips_rect(width);
    fill_round(
        target,
        clips_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::CycleMaxClips) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, clips_rect, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        &state.max_clips_label(),
        RectF::new(clips_rect.left + 8.0, clips_rect.top, clips_rect.right - 8.0, clips_rect.bottom),
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    let bytes_rect = settings_max_bytes_rect(width);
    fill_round(
        target,
        bytes_rect,
        radii::BUTTON,
        if state.hovered == Some(SettingsHit::CycleMaxBytes) {
            palette.bg_hover
        } else {
            palette.bg_elevated
        },
    );
    stroke_round(target, bytes_rect, radii::BUTTON, 1.0, palette.border_strong);
    draw_text(
        target,
        res,
        &state.max_bytes_label(),
        RectF::new(bytes_rect.left + 8.0, bytes_rect.top, bytes_rect.right - 8.0, bytes_rect.bottom),
        TextStyle::Meta,
        TextAlign::Center,
        palette.text_primary,
    );

    draw_text(
        target,
        res,
        "Excluded apps (semicolon-separated, e.g. KeePass.exe; 1Password.exe)",
        RectF::new(spacing::LG, 372.0, width - spacing::LG, 392.0),
        TextStyle::Meta,
        TextAlign::Leading,
        palette.text_secondary,
    );
    let excl_rect = settings_excluded_rect(width);
    fill_round(
        target,
        excl_rect,
        radii::BUTTON,
        if palette.is_dark {
            palette.bg_sunken
        } else {
            palette.bg_surface
        },
    );
    stroke_round(
        target,
        excl_rect,
        radii::BUTTON,
        if state.editing_excluded { 1.5 } else { 1.0 },
        if state.editing_excluded {
            palette.accent_ring
        } else {
            palette.border_strong
        },
    );
    let (excl_text, excl_color) = if state.excluded_apps.is_empty() {
        (
            if state.editing_excluded {
                "Type exe name..."
            } else {
                "None (click to edit)"
            },
            palette.text_muted,
        )
    } else {
        (state.excluded_apps.as_str(), palette.text_primary)
    };
    draw_text(
        target,
        res,
        excl_text,
        RectF::new(excl_rect.left + 10.0, excl_rect.top, excl_rect.right - 10.0, excl_rect.bottom),
        TextStyle::Body,
        TextAlign::Leading,
        excl_color,
    );
    if state.editing_excluded && state.caret_visible {
        let excl_w = measure_text_width(res, &state.excluded_apps, TextStyle::Body);
        let caret_x =
            (excl_rect.left + 10.0 + excl_w).clamp(excl_rect.left + 10.0, excl_rect.right - 11.5);
        fill_rect(
            target,
            RectF::new(caret_x, excl_rect.top + 7.0, caret_x + 1.5, excl_rect.bottom - 7.0),
            palette.accent_ring,
        );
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
