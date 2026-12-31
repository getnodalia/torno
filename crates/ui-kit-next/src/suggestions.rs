// SPDX-License-Identifier: MIT OR Apache-2.0
//! The list of completions under a field.

use egui::{Color32, Context, FontId, Id, Rect, Role, ScrollArea, Sense, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use crate::widget;
use crate::{container, row_height, style, type_face};

/// One completion.
pub struct PopupOption<'a> {
    pub text: &'a str,
    pub detail: &'a str,
    pub kind: &'a str,
    pub color: Color32,
}

/// How many rows show before the list scrolls.
const ROWS: f32 = 8.0;

/// Draws the completions under `anchor`, which the keyboard stays with. Returns the one clicked.
///
/// The rects of the rows on screen are left in temporary data under `id.with("rows")`
/// (`Rect::NOTHING` for a row out of view). Nothing is drawn for an anchor that is not a rect.
pub fn popup_list(ctx: &Context, id: Id, anchor: Rect, selected: Option<usize>, options: &[PopupOption<'_>], hint: &str) -> Option<usize> {
    let rows_key = id.with("rows");
    let usable = anchor.is_finite() && anchor.min.x <= anchor.max.x && anchor.min.y <= anchor.max.y;
    if !usable || options.is_empty() {
        ctx.data_mut(|d| d.insert_temp(rows_key, Vec::<Rect>::new()));
        return None;
    }
    let t = Tokens::get();
    let text_font = FontId::proportional(t.font_label);
    let kind_font = type_face::medium(t.font_caption);
    let mark = t.space_8;
    let longest = ctx.fonts_mut(|fonts| {
        options
            .iter()
            .map(|option| {
                let text = fonts.layout_no_wrap(option.text.to_owned(), text_font.clone(), t.form_ink).size().x;
                let kind = fonts.layout_no_wrap(torno_ui_text::tr_label(option.kind).to_owned(), kind_font.clone(), t.form_dim).size().x;
                text + kind + mark + 4.0 * t.space_8
            })
            .fold(0.0, f32::max)
    });
    let least = anchor.width().max(t.form_card_width);
    let screen = (ctx.content_rect().width() - 2.0 * t.space_8).max(0.0);
    let width = longest.clamp(least, (2.5 * t.form_card_width).max(least)).min(screen).ceil();

    let last_key = id.with("last-selected");
    let moved = ctx.data(|d| d.get_temp::<Option<usize>>(last_key)) != Some(selected);
    ctx.data_mut(|d| d.insert_temp(last_key, selected));

    let at = pos2(anchor.left(), anchor.bottom() + t.space_2);
    let mut rows = vec![Rect::NOTHING; options.len()];
    let (clicked, popup) = container::floating(ctx, id, at, |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut clicked = None;
        ScrollArea::vertical().id_salt(id.with("scroll")).max_height(ROWS * row_height()).auto_shrink([false, true]).show(ui, |ui| {
            for ((i, option), stored) in options.iter().enumerate().zip(&mut rows) {
                let (rect, _) = ui.allocate_exact_size(vec2(width, row_height()), Sense::hover());
                let response = widget::hand(ui.interact(rect, id.with(("row", i)), Sense::CLICK));
                let chosen = selected == Some(i);
                response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, chosen, option.text));
                if response.clicked() {
                    clicked = Some(i);
                }
                if chosen && moved {
                    // At once: a key that moves the choice should show it, not glide to it.
                    response.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                *stored = rect;
                let radius = style::control_radius(&t);
                let ink = if chosen {
                    ui.painter().rect_filled(rect, radius, t.selected_bg);
                    crate::form::selection_ink(&t)
                } else {
                    if response.hovered() {
                        ui.painter().rect_filled(rect, radius, style::surface(&t));
                    }
                    t.form_ink
                };
                ui.painter().circle_filled(pos2(rect.left() + t.space_8, rect.center().y), mark / 2.0, option.color);
                let start = rect.left() + t.space_8 + mark + t.space_6;
                let kind = widget::line(ui, torno_ui_text::tr_label(option.kind), kind_font.clone(), t.form_dim, rect.width() / 2.0);
                let kind_left = (rect.right() - t.space_8 - kind.size().x).max(start);
                let words = Rect::from_min_max(pos2(start, rect.top()), pos2((kind_left - t.space_6).max(start), rect.bottom()));
                let galley = widget::line(ui, option.text, text_font.clone(), ink, words.width());
                widget::paint_left(ui.painter(), words, galley, ink);
                widget::paint_left(ui.painter(), Rect::from_min_max(pos2(kind_left, rect.top()), rect.max), kind, t.form_dim);
                publish_handle(&format!("dialog:suggestion:{i}"), rect.center());
            }
        });
        let detail = selected.and_then(|i| options.get(i)).map(|option| option.detail);
        for (words, name) in [(detail.unwrap_or(""), "completion_detail"), (hint, "completion_hint")] {
            if !words.is_empty() {
                let shown = ui.add(egui::Label::new(egui::RichText::new(words).size(t.font_small).color(t.form_dim)).wrap());
                publish_rect(&format!("dialog:note:{name}"), shown.rect);
            }
        }
        clicked
    });
    publish_rect("dialog:suggestions", popup);
    ctx.data_mut(|d| d.insert_temp(rows_key, rows));
    clicked
}
