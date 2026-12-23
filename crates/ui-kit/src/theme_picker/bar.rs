//! The bars over the themes: groups of buttons, and a row with something at its end.
use super::{ThemeGlyph, findable, left_out, room, square};
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, ContentWidth};
use egui::{Align, CursorIcon, FontId, Layout, Rangef, Rect, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::{publish_rect, publish_target};

/// A button of a group: a mark, a name and how many themes it leaves.
pub struct ThemeSegment<'a> {
    label: &'a str,
    icon: ThemeGlyph,
    count: Option<usize>,
}

impl<'a> ThemeSegment<'a> {
    pub fn new(label: &'a str, icon: ThemeGlyph, count: Option<usize>) -> Self {
        Self { label, icon, count }
    }

    fn words(&self) -> String {
        self.count.map_or_else(|| self.label.to_owned(), |count| format!("{} {count}", self.label))
    }

    fn lead(&self) -> f32 {
        let t = Tokens::get();
        if self.icon == ThemeGlyph::None { 0.0 } else { t.space_14 + t.space_6 }
    }
}

/// Buttons on one ground, the one chosen with a fill of its own. Returns the one clicked.
pub fn theme_segments(ui: &mut Ui, key: &str, options: &[ThemeSegment<'_>], selected: Option<usize>, icon_only: bool) -> Option<usize> {
    let names: Vec<&str> = options.iter().map(|option| option.label).collect();
    if left_out(ui, &names) {
        return None;
    }
    let t = Tokens::get();
    let pad = t.space_10;
    let width = |ui: &Ui, option: &ThemeSegment<'_>| match icon_only {
        true => t.space_24 + t.space_10,
        false => 2.0 * pad + option.lead() + ContentWidth::name(ui, &option.words()),
    };
    let widths: Vec<f32> = options.iter().map(|option| width(ui, option)).collect();
    // Only the room of the buttons: what goes at the end of the row needs the rest.
    let (ground, _) = ui.allocate_exact_size(vec2(widths.iter().sum(), t.control_height), Sense::hover());
    ui.painter().rect_filled(ground, t.control_radius, t.control_fill);
    let mut clicked = None;
    let mut left = ground.left();
    for (index, (option, width)) in options.iter().zip(widths).enumerate() {
        let rect = Rect::from_min_size(pos2(left, ground.top()), vec2(width, ground.height()));
        left += width;
        let response = ui.interact(rect, ui.make_persistent_id((key, index)), Sense::click());
        let on = selected == Some(index);
        let ring = if response.has_focus() { Stroke::new(1.0, t.form_primary) } else { Stroke::NONE };
        let (fill, ink) = match (on, response.hovered()) {
            (true, _) => (t.selected_bg, t.selected_ink),
            (false, true) => (t.hover, t.form_ink),
            (false, false) => (t.control_fill, t.form_dim),
        };
        ui.painter().rect(rect.shrink(t.space_2), t.radius_sm, fill, ring, StrokeKind::Inside);
        let middle = if icon_only { rect.center().x } else { rect.left() + pad + t.space_14 / 2.0 };
        option.icon.paint(ui.painter(), square(pos2(middle, rect.center().y), t.space_14), ink);
        if !icon_only {
            let words = rect.with_min_x(rect.left() + pad + option.lead());
            paint_text(ui, words, &option.words(), FontId::proportional(t.font_label), ink, false);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, option.label));
        findable(ui, option.label, rect);
        let seen = rect.intersect(ui.clip_rect());
        if seen.is_positive() {
            publish_target(&format!("prefs:theme_{key}:{index}"), seen);
        }
        if response.clicked() {
            clicked = Some(index);
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        if icon_only {
            response.backing_on_hover_text(option.label);
        }
    }
    clicked
}

/// A row with `trailing` at its end. `leading` wraps in what is left; in less than `stack_below`,
/// `trailing` goes under it.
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
    let row = Layout::left_to_right(Align::Center);
    let part = |ui: &mut Ui, side: &str, at: egui::Pos2, width: f32, layout: Layout| {
        let area = Rect::from_min_size(at, vec2(width, t.control_height));
        ui.new_child(UiBuilder::new().id_salt((key, side)).max_rect(area).layout(layout))
    };

    let mut left = part(ui, "leading", start, first, row.with_main_wrap(true));
    left.shrink_clip_rect(Rect::from_x_y_ranges(Rangef::new(start.x, start.x + first), Rangef::EVERYTHING));
    left.spacing_mut().item_spacing.x = t.space_8;
    let led = leading(&mut left);
    let left_height = left.min_size().y.max(t.control_height);

    let down = if stacked { left_height + gap } else { 0.0 };
    let mut right = part(ui, "trailing", start + vec2(width - end, down), end, row);
    let trailed = trailing(&mut right);
    let height = left_height.max(down + right.min_size().y);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    publish_rect(&format!("prefs:theme_toolbar:{key}"), rect);
    (led, trailed)
}
