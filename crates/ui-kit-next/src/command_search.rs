// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ribbon/palette command search field and animated results sheet.

use egui::epaint::Shape;
use egui::{
    Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Frame, Id, Margin, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

use crate::{BackingTooltipExt as _, Container, Menu, Text, fields, icons};

/// Persistent egui ID string for the command search text edit.
pub const SEARCH_TEXT_ID: &str = "torno_command_search_text";

const FIELD_TARGETS: &[&str] = &["ribbon:search", "shortcut:search", "palette:search"];
const SHEET_TARGETS: &[&str] = &["ribbon:search_popup", "palette:outer"];

fn hint() -> &'static str {
    torno_ui_text::tr_label("Search commands")
}

struct Spacing {
    edge: f32,
    gap: f32,
    cap: f32,
}

impl Spacing {
    fn at(progress: f32) -> Self {
        let t = Tokens::get();
        let p = progress.clamp(0.0, 1.0);
        Self { edge: egui::lerp(t.space_4..=t.space_12, p), gap: egui::lerp(t.space_4..=t.space_12, p), cap: egui::lerp(t.space_4..=t.space_10, p) }
    }
}

/// Paints a trailing shortcut keycap anchored at `right` and returns its left edge X coordinate.
pub(crate) fn paint_key(painter: &Painter, right: Pos2, key: &str, padding: f32) -> f32 {
    let t = Tokens::get();
    let galley = painter.layout_no_wrap(key.to_owned(), FontId::monospace(t.font_small), t.form_dim);
    let size = galley.size() + vec2(padding, t.space_4);
    let cap = Align2::RIGHT_CENTER.anchor_size(right, size);
    painter.rect_filled(cap, t.radius_sm, t.dialog_footer);
    let text_pos = Align2::CENTER_CENTER.anchor_size(cap.center(), galley.size()).min;
    painter.galley(text_pos, galley, t.form_dim);
    cap.left()
}

/// Animated command search input field that morphs between ribbon chip and expanded palette box.
pub struct SearchField<'a> {
    pub height: f32,
    pub progress: f32,
    pub open: bool,
    pub focus: bool,
    pub invalid: bool,
    pub floating: bool,
    pub key: Option<&'a str>,
    pub limit: usize,
}

impl SearchField<'_> {
    /// Renders the search field, mutating `value`, and returns the editor or collapsed icon response.
    pub fn show(&self, ui: &mut Ui, value: &mut String) -> Response {
        let t = Tokens::get();
        let progress = self.progress.clamp(0.0, 1.0);
        let closed = if self.floating { t.radius_sm } else { t.radius_md };
        let radius = CornerRadius::same(egui::lerp(f32::from(closed)..=f32::from(t.radius_xl), progress).round() as u8);

        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(0.0), self.height.max(0.0)), Sense::hover());
        for target in FIELD_TARGETS {
            publish_target(target, rect);
        }

        let id = Id::unique(SEARCH_TEXT_ID);
        let active = self.open && (self.focus || ui.memory(|m| m.has_focus(id)));
        let edge = if self.invalid {
            Stroke::new(t.space_2, t.form_error)
        } else if active {
            Stroke::new(t.space_2, t.form_primary)
        } else {
            Stroke::NONE
        };

        ui.painter().rect(rect, radius, t.input_fill(), edge, StrokeKind::Inside);
        if let Some(bevel) = t.borders.bevel {
            bevel.paint(ui.painter(), rect.shrink(edge.width), radius, true, ui.is_enabled());
        }

        let space = Spacing::at(progress);
        let paint_icon = |painter: &Painter, x: f32| {
            let place = Rect::from_center_size(pos2(x, rect.center().y), vec2(t.space_16, t.space_16));
            icons::paint_icon(painter, place, "ndl:search", 1.0);
        };

        if !self.open && progress == 0.0 && rect.width() + 0.5 < CommandSearch::closed_width(ui.ctx(), self.key) {
            paint_icon(ui.painter(), rect.center().x);
            return ui.interact(rect, id.with("icon"), Sense::click()).backing_on_hover_text(hint());
        }

        let icon_x = rect.left() + (space.edge + t.space_8).min(rect.width() / 2.0);
        paint_icon(ui.painter(), icon_x);

        let key = if self.open { Some("Esc") } else { self.key };
        let mut end = rect.right() - space.edge;
        if let Some(k) = key {
            let cap_left = paint_key(ui.painter(), pos2(rect.right() - space.edge, rect.center().y), k, space.cap);
            end = cap_left - space.gap;
        }

        let start = (rect.left() + space.edge + t.space_16 + space.gap).min(rect.right());
        let place = rect.with_min_x(start).with_max_x(end.max(start));
        let mut child = ui.new_child(UiBuilder::new().max_rect(place));
        child.set_clip_rect(ui.clip_rect().intersect(place));
        child.spacing_mut().interact_size.y = self.height;

        let font = if value.contains('{') { FontId::monospace(t.font_label) } else { FontId::proportional(t.font_button) };
        let editor = fields::text_input(TextEdit::singleline(value))
            .id(id)
            .char_limit(self.limit)
            .interactive(self.open)
            .hint_text(hint())
            .font(font)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .min_size(vec2(0.0, self.height));
        let response = child.add_sized(place.size(), editor);

        if self.focus {
            response.request_focus();
        }
        if ui.rect_contains_pointer(rect) {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }

        response
    }
}

/// Layout helpers for the command search palette sheet, headings, and parameter detail card.
pub struct CommandSearch;

impl CommandSearch {
    /// Expanded palette width in points.
    pub fn width() -> f32 {
        let t = Tokens::get();
        2.0 * t.form_card_width - t.space_8
    }

    /// Minimum width required to render the closed ribbon search chip with hint and optional keycap.
    pub fn closed_width(ctx: &Context, key: Option<&str>) -> f32 {
        let t = Tokens::get();
        let space = Spacing::at(0.0);
        let hint_w = ctx.fonts_mut(|f| f.layout_no_wrap(hint().to_owned(), FontId::proportional(t.font_button), Color32::PLACEHOLDER).size().x);
        let key_w = key.map_or(0.0, |k| {
            let w = ctx.fonts_mut(|f| f.layout_no_wrap(k.to_owned(), FontId::monospace(t.font_small), Color32::PLACEHOLDER).size().x);
            space.gap + space.cap + w
        });
        (2.0 * space.edge + t.space_16 + space.gap + hint_w + key_w + t.space_2).ceil()
    }

    /// Renders a translated category heading with its match count.
    pub fn heading(ui: &mut Ui, label: &str, count: usize) {
        let translated = torno_ui_text::tr(label);
        Menu::heading(ui, &format!("{translated}  {count}"));
    }

    /// Renders a monospace parameter hint card inside the search sheet.
    pub fn detail(ui: &mut Ui, text: &str) {
        let t = Tokens::get();
        let frame = Frame::NONE.fill(t.control_fill).corner_radius(t.control_radius).inner_margin(t.space_8);
        Container::show_backing(ui, frame, |ui| {
            crate::text(ui, text, Text::MonoNote("command_parameters"));
        });
    }

    /// Renders the animated dropdown results sheet and footer keyboard hint, returning the clipped sheet rect.
    pub fn sheet(ui: &mut Ui, width: f32, progress: f32, command: bool, add: impl FnOnce(&mut Ui)) -> Rect {
        let t = Tokens::get();
        let progress = progress.clamp(0.0, 1.0);
        let height_key = ui.scope_id().with("search_sheet_height");
        let known = ui.data(|d| d.get_temp::<f32>(height_key)).unwrap_or(0.0);

        let origin = ui.cursor().min;
        let ground = ui.painter().add(Shape::Noop);

        let mut child =
            ui.new_child(UiBuilder::new().id_salt("search_sheet").max_rect(Rect::from_min_size(origin, vec2(width, ui.available_height()))));
        child.spacing_mut().item_spacing.y = 0.0;
        let visible_height = (known * progress).max(0.0);
        child.set_clip_rect(ui.clip_rect().intersect(Rect::from_min_size(origin, vec2(width, visible_height))));

        let results_margin = Margin { left: t.space_6 as i8, right: t.space_6 as i8, top: t.space_6 as i8, bottom: 0 };
        Frame::NONE.inner_margin(results_margin).show(&mut child, |ui| {
            ui.set_width((width - 2.0 * t.space_6).max(0.0));
            add(ui);
        });

        let foot = child.min_rect().bottom();
        let footer_margin = Margin::symmetric(t.space_14 as i8, t.space_6 as i8);
        Frame::NONE.inner_margin(footer_margin).show(&mut child, |ui| {
            ui.set_width((width - 2.0 * t.space_14).max(0.0));
            let keys = torno_ui_text::tr(if command { "search.command_keys" } else { "search.keys" });
            crate::text(ui, keys, Text::Note("search_keys"));
        });

        let all = child.min_rect();
        publish_rect("ribbon:search_footer", Rect::from_min_max(pos2(origin.x, foot), pos2(origin.x + width, all.bottom())));

        let height = (all.bottom() - origin.y).max(0.0);
        if (known - height).abs() > 0.5 {
            ui.ctx().request_discard("the results of the search changed");
        }
        ui.data_mut(|d| d.insert_temp(height_key, height));

        let sheet = Rect::from_min_size(origin, vec2(width, height * progress));
        let frame = Menu::frame().inner_margin(0);
        Container::set_backing(ui.painter(), ground, frame, sheet.shrink(frame.stroke.width));
        Container::paint_inset(ui.painter(), sheet, frame);

        let _ = ui.allocate_rect(sheet, Sense::hover());
        for target in SHEET_TARGETS {
            publish_target(target, sheet);
        }

        sheet
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{context, raw_frame};

    fn field_rect(output: &egui::FullOutput, fill: Color32) -> egui::epaint::RectShape {
        output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Rect(r) if r.fill == fill => Some(r.clone()),
                _ => None,
            })
            .expect("search field rect shape")
    }

    #[test]
    fn the_corners_of_the_field_open_with_it() {
        let t = Tokens::get();
        let ctx = context();
        for floating in [true, false] {
            let closed = if floating { t.radius_sm } else { t.radius_md };
            for progress in [0.0_f32, 0.5, 1.0] {
                let mut text = String::new();
                let output = raw_frame(&ctx, egui::RawInput::default(), |ui| {
                    ui.set_width(300.0);
                    SearchField {
                        height: 32.0, progress, open: progress > 0.0, focus: false, invalid: false, floating, key: Some("⌘K"), limit: 120
                    }
                    .show(ui, &mut text);
                });
                let rect = field_rect(&output, t.input_fill());
                let expected = CornerRadius::same(egui::lerp(f32::from(closed)..=f32::from(t.radius_xl), progress).round() as u8);
                assert_eq!(rect.corner_radius, expected, "floating={floating}, progress={progress}");
            }
        }
    }

    #[test]
    fn the_field_has_an_edge_only_with_the_keyboard_or_an_error() {
        let t = Tokens::get();
        let ctx = context();

        let mut text = String::new();
        let idle = raw_frame(&ctx, egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            SearchField { height: 32.0, progress: 1.0, open: true, focus: false, invalid: false, floating: false, key: None, limit: 120 }
                .show(ui, &mut text);
        });
        assert!(field_rect(&idle, t.input_fill()).stroke.is_empty());

        let focused = raw_frame(&ctx, egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            SearchField { height: 32.0, progress: 1.0, open: true, focus: true, invalid: false, floating: false, key: None, limit: 120 }
                .show(ui, &mut text);
        });
        assert_eq!(field_rect(&focused, t.input_fill()).stroke.color, t.form_primary);

        let invalid = raw_frame(&ctx, egui::RawInput::default(), |ui| {
            ui.set_width(300.0);
            SearchField { height: 32.0, progress: 1.0, open: true, focus: true, invalid: true, floating: false, key: None, limit: 120 }
                .show(ui, &mut text);
        });
        assert_eq!(field_rect(&invalid, t.input_fill()).stroke.color, t.form_error);
    }

    #[test]
    fn a_theme_with_square_corners_keeps_the_field_square() {
        let mut square = Tokens::get();
        square.radius_sm = 0;
        square.radius_md = 0;
        square.radius_lg = 0;
        square.radius_xl = 0;
        let _guard = torno_theme::scoped_panel_tokens(square);
        let ctx = context();
        let mut text = String::new();
        for progress in [0.0_f32, 0.5, 1.0] {
            let output = raw_frame(&ctx, egui::RawInput::default(), |ui| {
                ui.set_width(300.0);
                SearchField { height: 32.0, progress, open: progress > 0.0, focus: false, invalid: false, floating: true, key: None, limit: 120 }
                    .show(ui, &mut text);
            });
            assert_eq!(field_rect(&output, square.input_fill()).corner_radius, CornerRadius::ZERO);
        }
    }

    #[test]
    fn a_match_is_found_in_any_case_and_in_letters_that_change_size() {
        assert_eq!(crate::menu::find_query_match("Extrude", "TRU"), Some(2..5));
        let label = "İstanbul";
        let matched = crate::menu::find_query_match(label, "TAN").expect("match after dotted I");
        assert_eq!(label.get(matched), Some("tan"));
    }
}
