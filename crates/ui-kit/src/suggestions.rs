//! The list of what an expression could go on with, under its field.
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, Container, Surface, Text};
use egui::style::ScrollAnimation;
use egui::{Color32, Context, FontId, Id, Order, Rect, Role, ScrollArea, Sense, Ui, WidgetInfo, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};
use torno_ui_text::tr_label;

/// How many show before the list scrolls.
const ROWS: usize = 8;

/// Something to go on with.
pub struct PopupOption<'a> {
    pub text: &'a str,
    /// What it is worth or what it does, told when it is chosen.
    pub detail: &'a str,
    /// What it is: a parameter, a function.
    pub kind: &'a str,
    pub color: Color32,
}

/// A row, measured and drawn with the same fonts.
struct Look {
    text: FontId,
    kind: FontId,
}

impl Look {
    fn new() -> Self {
        let t = Tokens::get();
        Self { text: FontId::monospace(t.font_body), kind: FontId::proportional(t.font_small) }
    }

    fn width(&self, ctx: &Context, option: &PopupOption<'_>) -> f32 {
        let wide = |text: &str, font: &FontId| ctx.fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font.clone(), option.color)).size().x;
        wide(option.text, &self.text) + wide(tr_label(option.kind), &self.kind) + 3.0 * Tokens::get().space_8
    }

    fn paint(&self, ui: &Ui, rect: Rect, option: &PopupOption<'_>, picked: bool) {
        let t = Tokens::get();
        let inside = rect.shrink2(vec2(t.space_8, 0.0));
        let kind = ui.painter().layout_no_wrap(tr_label(option.kind).to_owned(), self.kind.clone(), t.form_dim);
        let start = inside.right() - kind.size().x;
        let ink = if picked { crate::form::ink_on(&t, t.selected_bg, t.form_primary, 4.5) } else { option.color };
        let words = inside.with_max_x((start - t.space_8).max(inside.left()));
        paint_text(ui, words, option.text, self.text.clone(), ink, false);
        ui.painter().galley(egui::pos2(start, inside.center().y - kind.size().y / 2.0), kind, t.form_dim);
    }
}

/// Shows `options` under `anchor` and returns the one clicked. The field keeps the keyboard, so
/// its owner moves `selected` and completes. Where each row is on screen is kept in
/// `id.with("rows")`, for an owner that has to act on a press before it is a click.
pub fn popup_list(ctx: &Context, id: Id, anchor: Rect, selected: Option<usize>, options: &[PopupOption<'_>], hint: &str) -> Option<usize> {
    let t = Tokens::get();
    let look = Look::new();
    let widest = options.iter().map(|option| look.width(ctx, option)).fold(0.0, f32::max);
    // As wide as the longest, up to a point: a name can be as long as someone wants.
    let width = widest.max(anchor.width()).max(t.form_card_width - 2.0 * t.space_16).min(2.5 * t.form_card_width);
    let area = Container::new(ctx, Surface::Popup).area(id).order(Order::Tooltip).fixed_pos(anchor.left_bottom() + vec2(0.0, t.space_2));
    let shown = area.show(ctx, |ui| {
        let frame = Container::menu_frame().inner_margin(t.space_4);
        let content = |ui: &mut Ui| {
            ui.set_width(width);
            let clicked = list(ui, id, &look, selected, options);
            crate::divider(ui, "completion_detail");
            if let Some(option) = selected.and_then(|index| options.get(index)) {
                crate::text(ui, option.detail, Text::Note("completion_detail"));
            }
            crate::text(ui, hint, Text::Note("completion_hint"));
            clicked
        };
        Container::show_backing(ui, frame, |ui| crate::scope(ui, content)).inner
    });
    publish_rect("dialog:suggestions", shown.response.rect);
    shown.inner
}

fn list(ui: &mut Ui, id: Id, look: &Look, selected: Option<usize>, options: &[PopupOption<'_>]) -> Option<usize> {
    let t = Tokens::get();
    let scrolls = options.len() > ROWS;
    // The one chosen comes into view when it changes, and then the wheel is free.
    let key = id.with("followed");
    let follow = scrolls && selected.is_some() && ui.data(|data| data.get_temp::<Option<usize>>(key)) != Some(selected);
    ui.data_mut(|data| data.insert_temp(key, selected));
    let mut places = Vec::with_capacity(options.len());
    let mut clicked = None;
    let area = ScrollArea::vertical().id_salt(id.with("scroll")).max_height(ROWS as f32 * t.control_height);
    area.auto_shrink([false, true]).vscroll(scrolls).show(ui, |ui| {
        for (index, option) in options.iter().enumerate() {
            // `CLICK` does not take the keyboard from the field.
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), t.control_height), Sense::CLICK);
            let picked = selected == Some(index);
            if follow && picked {
                ui.scroll_to_rect_animation(rect, None, ScrollAnimation::none());
            }
            places.push(if ui.is_rect_visible(rect) { rect.intersect(ui.clip_rect()) } else { Rect::NOTHING });
            if picked || response.hovered() {
                ui.painter().rect_filled(rect, t.control_radius, if picked { t.selected_bg } else { t.hover });
            }
            look.paint(ui, rect, option, picked);
            response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), picked, option.text));
            publish_handle(&format!("dialog:suggestion:{index}"), rect.center());
            // The name goes first: a long one is cut in the row.
            let help = [option.text, option.detail].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n");
            if response.backing_on_hover_text(help).clicked() {
                clicked = Some(index);
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(id.with("rows"), places));
    clicked
}
