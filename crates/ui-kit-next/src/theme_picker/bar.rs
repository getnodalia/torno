// SPDX-License-Identifier: MIT OR Apache-2.0
//! Theme filter/view segments, responsive toolbar, and import button.

use egui::{Align, CursorIcon, FontId, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use super::{ThemeGlyph, findable, left_out, paint_focus_frame, room};
use crate::{BackingTooltipExt as _, ContentWidth, paint_text, settings_search};

/// One item in [`theme_segments`].
pub struct ThemeSegment<'a> {
    label: &'a str,
    icon: ThemeGlyph,
    count: Option<usize>,
}

impl<'a> ThemeSegment<'a> {
    pub fn new(label: &'a str, icon: ThemeGlyph, count: Option<usize>) -> Self {
        Self { label, icon, count }
    }
}

/// Renders segmented filter/mode/view controls for the theme browser.
pub fn theme_segments(ui: &mut Ui, key: &str, options: &[ThemeSegment<'_>], selected: Option<usize>, icon_only: bool) -> Option<usize> {
    let labels: Vec<&str> = options.iter().map(|opt| opt.label).collect();
    if left_out(ui, &labels) {
        return None;
    }

    let t = Tokens::get();
    let pad = t.space_10;
    let formatted: Vec<String> = options
        .iter()
        .map(|opt| match opt.count {
            Some(count) => format!("{} {count}", opt.label),
            None => opt.label.to_owned(),
        })
        .collect();
    let widths: Vec<f32> = options
        .iter()
        .zip(&formatted)
        .map(|(opt, words)| {
            if icon_only {
                t.space_24 + t.space_10
            } else {
                let lead = if opt.icon == ThemeGlyph::None { 0.0 } else { t.space_14 + t.space_6 };
                2.0 * pad + lead + ContentWidth::name(ui, words)
            }
        })
        .collect();
    let total_width: f32 = widths.iter().sum();

    let (track, _) = ui.allocate_exact_size(vec2(total_width, t.control_height), Sense::hover());
    ui.painter().rect_filled(track, t.control_radius, t.control_fill);

    let mut picked = None;
    let mut x = track.left();
    for (index, ((option, words), width)) in options.iter().zip(&formatted).zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(x, track.top()), vec2(width, t.control_height));
        x += width;

        let response = ui.interact(rect, ui.make_persistent_id((key, index)), Sense::click());
        let on = selected == Some(index);
        let (fill, ink) = if on {
            (t.selected_bg, t.selected_ink)
        } else if response.hovered() {
            (t.hover, t.form_ink)
        } else {
            (t.control_fill, t.form_dim)
        };

        paint_focus_frame(ui.painter(), rect.shrink(t.space_2), t.radius_sm, fill, response.has_focus());

        let glyph_x = if icon_only { rect.center().x } else { rect.left() + pad + t.space_14 / 2.0 };
        if option.icon != ThemeGlyph::None {
            option.icon.paint(ui.painter(), Rect::from_center_size(pos2(glyph_x, rect.center().y), Vec2::splat(t.space_14)), ink);
        }
        if !icon_only {
            let lead = if option.icon == ThemeGlyph::None { 0.0 } else { t.space_14 + t.space_6 };
            let text_rect = rect.with_min_x((rect.left() + pad + lead).min(rect.right()));
            paint_text(ui, text_rect, words, FontId::proportional(t.font_label), ink, false);
        }

        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, option.label));
        findable(ui, option.label, rect);

        let seen = rect.intersect(ui.clip_rect());
        if seen.is_positive() {
            publish_target(&format!("prefs:theme_{key}:{index}"), seen);
        }

        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let response = if icon_only { response.backing_on_hover_text(option.label) } else { response };
        if response.clicked() {
            picked = Some(index);
        }
    }

    picked
}

/// Renders a leading/trailing theme toolbar that stacks vertically below `stack_below`.
pub fn theme_toolbar<L, R>(
    ui: &mut Ui,
    key: &str,
    trailing_width: f32,
    stack_below: f32,
    leading: impl FnOnce(&mut Ui) -> L,
    trailing: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let t = Tokens::get();
    let gap = t.space_10;
    let start = ui.next_widget_position();
    let width = room(ui);
    let stacked = width < stack_below;
    let end = trailing_width.min(width);
    let first = if stacked { width } else { (width - end - gap).max(0.0) };

    let mut left = ui.new_child(
        UiBuilder::new()
            .id_salt((key, "leading"))
            .max_rect(Rect::from_min_size(start, vec2(first, t.control_height)))
            .layout(Layout::left_to_right(Align::Center).with_main_wrap(true)),
    );
    let left_clip =
        Rect::from_x_y_ranges(left.clip_rect().x_range().intersection(egui::Rangef::new(start.x, start.x + first)), left.clip_rect().y_range());
    left.set_clip_rect(left_clip);
    left.spacing_mut().item_spacing.x = t.space_8;
    let led = leading(&mut left);
    let left_height = left.min_size().y.max(t.control_height);

    let down = if stacked { left_height + gap } else { 0.0 };
    let mut right = ui.new_child(
        UiBuilder::new()
            .id_salt((key, "trailing"))
            .max_rect(Rect::from_min_size(start + vec2(width - end, down), vec2(end, t.control_height)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let trailed = trailing(&mut right);

    let height = left_height.max(down + right.min_size().y);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    publish_rect(&format!("prefs:theme_toolbar:{key}"), rect);
    (led, trailed)
}

/// Renders the "Import theme file…" button with downward tray glyph.
pub fn theme_import_button(ui: &mut Ui, label: &str) -> Response {
    if left_out(ui, &[label]) {
        return settings_search::hidden_response(ui);
    }
    let t = Tokens::get();
    let width = 2.0 * t.space_10 + t.space_14 + t.space_6 + ContentWidth::name(ui, label);
    let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height), Sense::click());

    let fill = if response.hovered() { t.hover } else { t.control_fill };
    paint_focus_frame(ui.painter(), rect, t.control_radius, fill, response.has_focus());

    let icon = Rect::from_center_size(pos2(rect.left() + t.space_10 + t.space_14 / 2.0, rect.center().y), Vec2::splat(t.space_14));
    ThemeGlyph::Import.paint(ui.painter(), icon, t.form_ink);
    paint_text(ui, rect.with_min_x((icon.right() + t.space_6).min(rect.right())), label, FontId::proportional(t.font_label), t.form_ink, false);

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    findable(ui, label, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}
