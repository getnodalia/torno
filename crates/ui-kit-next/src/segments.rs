// SPDX-License-Identifier: MIT OR Apache-2.0
//! One value of a few, side by side on one track.

use egui::{Color32, Id, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect, publish_target};

use crate::icons::{paint_icon, paint_ink};
use crate::preferences::page_card;
use crate::widget::{self, held};
use crate::{BackingTooltipExt as _, catalog, fields, fits_steadily, row_height, settings_search, style, type_face};

/// A painter for a segment that shows a picture instead of words.
pub type SegmentGlyph<'a> = &'a dyn Fn(&Painter, Rect, usize, Color32);

/// How a segmented value looks and what each segment may do.
#[derive(Default)]
pub struct Segments<'a> {
    /// Give this segment the keyboard.
    pub focus: Option<usize>,
    pub enabled: &'a [bool],
    pub disabled_reasons: &'a [Option<&'a str>],
    /// A second handle for each segment.
    pub targets: &'a [&'a str],
    pub icons: &'a [&'a str],
    /// Which segments are on, when more than one may be.
    pub states: &'a [bool],
    pub glyphs: Option<SegmentGlyph<'a>>,
    pub workspace_accent: bool,
    pub dense: bool,
    pub small: bool,
    pub compact: bool,
    pub intrinsic: bool,
    pub proportional: bool,
}

/// The id of a segment. Hosts that move the keyboard along the segments compute the same one.
fn segment_id(ui: &Ui, index: usize) -> Id {
    ui.make_persistent_id(("segment", index))
}

fn height(ui: &Ui, small: bool, dense: bool) -> f32 {
    let t = Tokens::get();
    if catalog::in_catalog(ui) {
        t.space_16
    } else if small {
        t.control_height - t.space_4
    } else if dense {
        t.control_height - t.space_2
    } else {
        row_height()
    }
}

/// The filled pill of a chosen segment and the ink on it.
fn chosen_look(t: &Tokens, workspace_accent: bool) -> (Color32, Color32) {
    if workspace_accent { (t.accent, widget::readable(t, t.accent, t.on_accent)) } else { (t.selected_bg, crate::form::selection_ink(t)) }
}

/// Paints one segment's pill and returns the ink for what goes on it.
fn pill(ui: &Ui, rect: Rect, response: &Response, chosen: bool, workspace_accent: bool) -> Color32 {
    let t = Tokens::get();
    let radius = style::control_radius(&t);
    let painter = ui.painter();
    let inner = rect.shrink(t.space_2.min(rect.height() / 4.0));
    let (fill, ink) = chosen_look(&t, workspace_accent);
    let ink = if chosen {
        painter.rect_filled(inner, radius, fill);
        ink
    } else {
        if response.enabled() && (response.hovered() || held(ui, response)) {
            painter.rect_filled(inner, radius, widget::mix(style::surface(&t), t.form_ink, 0.08));
        }
        t.form_ink
    };
    widget::focus_ring(painter, rect, radius, response, &t);
    if response.enabled() { ink } else { t.form_dim }
}

/// Paints one part of a settings card's track and returns the ink for what goes on it.
fn part(ui: &Ui, rect: Rect, response: &Response, chosen: bool, first: bool, last: bool) -> Color32 {
    let t = Tokens::get();
    let painter = ui.painter();
    let round = style::control_radius(&t);
    let radius = egui::CornerRadius {
        nw: if first { round.nw } else { 0 },
        sw: if first { round.sw } else { 0 },
        ne: if last { round.ne } else { 0 },
        se: if last { round.se } else { 0 },
    };
    let line = Stroke::new(style::LINE, t.border);
    let (fill, ink) = chosen_look(&t, false);
    if chosen {
        painter.rect(rect, radius, fill, line, StrokeKind::Inside);
    } else if response.enabled() && (response.hovered() || held(ui, response)) {
        painter.rect(rect, radius, widget::mix(t.dialog_body, t.form_ink, 0.05), line, StrokeKind::Inside);
    }
    if !first {
        painter.vline(painter.round_to_pixel_center(rect.left()), rect.y_range(), line);
    }
    widget::focus_ring(painter, rect, radius, response, &t);
    if !response.enabled() {
        t.form_dim
    } else if chosen {
        ink
    } else {
        t.form_ink
    }
}

/// One value of `options`. Returns whether a segment was clicked, with `selected` set to it.
pub fn segmented(ui: &mut Ui, selected: &mut usize, options: &[&str], config: Segments<'_>) -> bool {
    let t = Tokens::get();
    let row = widget::row_label(ui).to_owned();
    let shown: Vec<&str> = options.iter().map(|option| torno_ui_text::tr_label(option)).collect();
    settings_search::note_choices(ui, &shown);
    if let Some(current) = shown.get(*selected) {
        settings_search::note_current(ui, current);
    }
    if widget::left_out(ui, &shown) || options.is_empty() {
        return false;
    }

    let height = height(ui, config.small, config.dense);
    let room = widget::available(ui);
    let gap = if config.compact { t.space_4 } else { t.space_8 };
    let font = if config.small { type_face::medium(t.font_small) } else { type_face::medium(t.font_button) };
    let measure = if config.small { type_face::semibold(t.font_small) } else { type_face::semibold(t.font_button) };
    let icon_of = |i: usize| config.icons.get(i).copied().filter(|name| !name.is_empty());
    let wanted: Vec<f32> = shown
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let content = if config.glyphs.is_some() {
                height
            } else {
                let words = widget::unwrapped(ui, word, measure.clone(), t.form_ink).size().x.ceil();
                words + icon_of(i).map_or(0.0, |_| style::ICON + style::ICON_GAP)
            };
            content + 2.0 * gap
        })
        .collect();
    let count = wanted.len() as f32;
    let total: f32 = wanted.iter().sum();
    let widest = wanted.iter().copied().fold(0.0, f32::max);

    let may_list = config.enabled.is_empty()
        && config.disabled_reasons.is_empty()
        && config.states.is_empty()
        && config.glyphs.is_none()
        && !config.proportional
        && !config.compact;
    if may_list {
        // Equal parts when the longest word fits one, parts by their words when it does not: a list
        // only when the words themselves need more than the row.
        if !fits_steadily(ui, ("segments", row.as_str()), total, room) {
            let id = format!("segments:{row}");
            return fields::dropdown_targeted(ui, &id, selected, options, config.targets).changed();
        }
    }

    let in_card = page_card::inside(ui) && config.states.is_empty() && !config.workspace_accent;
    let widths: Vec<f32> = if config.intrinsic || (in_card && !config.proportional) {
        let share = if total > room && total > 0.0 { room / total } else { 1.0 };
        wanted.iter().map(|w| w * share).collect()
    } else if config.proportional || (may_list && widest * count > room) {
        let share = if total > 0.0 { room / total } else { 0.0 };
        wanted.iter().map(|w| w * share).collect()
    } else {
        vec![room / count; wanted.len()]
    };
    let width: f32 = widths.iter().sum();
    let ids: Vec<Id> = (0..options.len()).map(|i| segment_id(ui, i)).collect();
    if let Some(id) = config.focus.and_then(|i| ids.get(i)) {
        ui.memory_mut(|memory| memory.request_focus(*id));
    }

    let (track, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let visible = ui.is_visible();
    if visible && in_card {
        // The settings' segments: one outlined track, the chosen part filled from edge to edge.
        ui.painter().rect_stroke(track, style::control_radius(&t), Stroke::new(style::LINE, t.border), StrokeKind::Inside);
    } else if visible {
        ui.painter().rect_filled(track, style::control_radius(&t), style::surface(&t));
    }
    let mut clicked = false;
    let mut left = track.left();
    for (i, ((word, raw), (share, id))) in shown.iter().zip(options).zip(widths.iter().zip(&ids)).enumerate() {
        let rect = Rect::from_min_size(pos2(left, track.top()), vec2(*share, height));
        left += share;
        let reason = config.disabled_reasons.get(i).copied().flatten();
        let enabled = ui.is_enabled() && reason.is_none() && config.enabled.get(i).copied().unwrap_or(true);
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let mut response = ui.interact(rect, *id, sense);
        response.flags.set(egui::response::Flags::ENABLED, enabled);
        let response = widget::hand(response);
        let chosen = if config.states.is_empty() { *selected == i } else { config.states.get(i) == Some(&true) };
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, *word));
        if response.clicked() {
            *selected = i;
            clicked = true;
        }
        let mut cut = false;
        if visible {
            let ink = if in_card {
                part(ui, rect, &response, chosen, i == 0, i + 1 == options.len())
            } else {
                pill(ui, rect, &response, chosen, config.workspace_accent)
            };
            let content = rect.shrink2(vec2(gap.min(share / 4.0), 0.0));
            if let Some(glyph) = config.glyphs {
                glyph(ui.painter(), content, i, ink);
            } else {
                let icon = icon_of(i);
                let icon_room = icon.map_or(0.0, |_| style::ICON + style::ICON_GAP);
                let face = if in_card && chosen { measure.clone() } else { font.clone() };
                let galley = widget::line(ui, word, face, ink, (content.width() - icon_room).max(0.0));
                cut = galley.elided;
                let mut words = content;
                if let Some(name) = icon {
                    let start = content.center().x - (galley.size().x + icon_room) / 2.0;
                    let square = Rect::from_min_size(pos2(start, content.center().y - style::ICON / 2.0), vec2(style::ICON, style::ICON));
                    paint_ink(ui.painter(), square, name, ink);
                    words = Rect::from_min_max(pos2(start + icon_room, content.top()), pos2(start + icon_room + galley.size().x, content.bottom()));
                }
                widget::paint_centred(ui.painter(), words, galley, ink);
            }
        }
        if let Some(reason) = reason {
            response.on_backed_text(torno_ui_text::tr_label(reason).to_owned());
        } else if cut || config.glyphs.is_some() {
            response.on_backed_text((*word).to_owned());
        }
        if ui.is_visible() {
            publish_target(&format!("dialog:{row}:{raw}"), rect);
            if let Some(target) = config.targets.get(i).copied().filter(|target| !target.is_empty()) {
                publish_target(target, rect);
            }
        }
    }
    if ui.is_visible() && !row.is_empty() {
        publish_target(&format!("dialog:{row}"), track);
        publish_rect(&format!("dialog:segments:{row}"), track);
    }
    widget::remember(ui, &row, track);
    clicked
}

/// A segment that is an icon.
pub struct IconSegment {
    pub key: &'static str,
    pub icon: &'static str,
    pub tip: String,
}

/// [`segmented`] with icons that keep their own colours, across the whole width.
pub fn segmented_icons(ui: &mut Ui, selected: &mut usize, options: &[IconSegment], states: &[bool]) -> bool {
    let t = Tokens::get();
    let row = widget::row_label(ui).to_owned();
    let tips: Vec<&str> = options.iter().map(|option| option.tip.as_str()).collect();
    settings_search::note_choices(ui, &tips);
    if let Some(current) = tips.get(*selected) {
        settings_search::note_current(ui, current);
    }
    if widget::left_out(ui, &tips) || options.is_empty() {
        return false;
    }
    let small = catalog::in_catalog(ui);
    let height = if small { t.space_16 } else { row_height() };
    let width = widget::available(ui);
    let share = width / options.len() as f32;
    let ids: Vec<Id> = (0..options.len()).map(|i| segment_id(ui, i)).collect();
    let (track, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let visible = ui.is_visible();
    if visible && !small {
        ui.painter().rect_filled(track, style::control_radius(&t), style::surface(&t));
    }
    let mut clicked = false;
    for (i, (option, id)) in options.iter().zip(&ids).enumerate() {
        let rect = Rect::from_min_size(pos2(track.left() + share * i as f32, track.top()), vec2(share, height));
        let response = widget::hand(ui.interact(rect, *id, Sense::click()));
        let chosen = if states.is_empty() { *selected == i } else { states.get(i) == Some(&true) };
        let enabled = response.enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, option.key));
        if response.clicked() {
            *selected = i;
            clicked = true;
        }
        if visible {
            if small {
                let radius = style::control_radius(&t);
                if chosen {
                    ui.painter().rect_filled(rect, radius, t.accent_soft);
                } else if response.hovered() {
                    ui.painter().rect_filled(rect, radius, style::surface(&t));
                }
                widget::focus_ring(ui.painter(), rect, radius, &response, &t);
            } else {
                pill(ui, rect, &response, chosen, false);
            }
            let side = style::ICON.min(rect.width()).min(rect.height());
            let square = Rect::from_center_size(rect.center(), vec2(side, side));
            paint_icon(ui.painter(), square, option.icon, if enabled { 1.0 } else { 0.4 });
        }
        response.on_backed_text(option.tip.clone());
        if ui.is_visible() {
            publish_handle(&format!("dialog:{row}:{}", option.key), rect.center());
            publish_target(option.key, rect);
        }
    }
    if ui.is_visible() && !row.is_empty() {
        publish_target(&format!("dialog:{row}"), track);
        publish_rect(&format!("dialog:segments:{row}"), track);
    }
    widget::remember(ui, &row, track);
    clicked
}
