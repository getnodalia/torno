//! The headers and buttons of panels.
use super::panel_grip;
use crate::text::paint_text;
use crate::{BackingTooltipExt as _, icons, type_face};
use egui::{Align2, Color32, CursorIcon, FontId, Id, Painter, Rect, Response, Role, Sense, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;

/// A header or a button of a panel.
pub struct HostChrome<'a> {
    pub label: &'a str,
    pub icon: Option<&'a str>,
    /// Only the icon is seen. The label is its tip.
    pub icon_only: bool,
    /// The panel has something to say.
    pub attention: bool,
    pub selected: bool,
    pub enabled: bool,
    pub drag: bool,
    /// It is the header, with its grip.
    pub title: bool,
    /// Only the grip is seen: tabs tell the names.
    pub grip_only: bool,
    /// From right to left.
    pub rtl: bool,
}

pub fn panel_host_control(ui: &mut Ui, id: Id, bounds: Rect, chrome: HostChrome<'_>) -> Response {
    panel_host_control_label_opacity(ui, id, bounds, chrome, 1.0)
}

/// The same with a label that fades while the panel folds.
pub fn panel_host_control_label_opacity(ui: &mut Ui, id: Id, bounds: Rect, chrome: HostChrome<'_>, label_opacity: f32) -> Response {
    let enabled = chrome.enabled && ui.is_enabled();
    let sense = match (enabled, chrome.drag) {
        (false, _) => Sense::hover(),
        (true, false) => Sense::click(),
        (true, true) => Sense::click_and_drag(),
    };
    let response = ui.interact(bounds, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, chrome.label));
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(bounds));
    chrome.ground(&painter, bounds, &response);
    if chrome.icon_only {
        chrome.lone_icon(&painter, bounds);
    } else {
        chrome.line(ui, &painter, bounds, label_opacity);
    }
    if chrome.enabled {
        let cursor = if chrome.drag { CursorIcon::Grab } else { CursorIcon::PointingHand };
        return response.on_hover_cursor(cursor).backing_on_hover_text(chrome.label);
    }
    response.backing_on_hover_text(chrome.label)
}

/// What is left of a line as things are placed in it, from where it starts.
struct Line {
    left: Rect,
    rtl: bool,
}

impl Line {
    /// Takes a place of `size` and the `gap` after it.
    fn take(&mut self, size: Vec2, gap: f32) -> Rect {
        let used = size.x + gap;
        if self.rtl {
            let place = Align2::RIGHT_CENTER.align_size_within_rect(size, self.left);
            self.left.max.x = (self.left.right() - used).max(self.left.left());
            place
        } else {
            let place = Align2::LEFT_CENTER.align_size_within_rect(size, self.left);
            self.left.min.x = (self.left.left() + used).min(self.left.right());
            place
        }
    }
}

impl HostChrome<'_> {
    fn ink(&self) -> Color32 {
        let t = Tokens::get();
        match (self.enabled, self.attention) {
            (false, _) => t.form_dim,
            (true, true) => t.form_primary,
            (true, false) => t.form_ink,
        }
    }

    fn ground(&self, painter: &Painter, bounds: Rect, response: &Response) {
        let t = Tokens::get();
        let inset = if self.icon_only { t.space_2 } else { t.space_4 };
        let ground = bounds.shrink(inset.min(bounds.size().min_elem() / 2.0));
        let hovered = self.enabled && response.hovered();
        if self.title && (self.selected || hovered) {
            crate::panel::panel_header_hover(painter, ground);
        } else if self.selected || hovered {
            // A button in the corner of a panel turns with it.
            let radius = if self.icon_only { t.radius_lg.saturating_sub(t.space_4 as u8) } else { t.control_radius };
            painter.rect_filled(ground, radius, if self.selected { t.selected_bg } else { t.hover });
        }
        if response.has_focus() {
            painter.rect_stroke(bounds.shrink(t.space_2), t.radius_sm, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
        }
        if self.attention && !self.grip_only {
            let corner = if self.rtl { ground.left_top() } else { ground.right_top() };
            painter.circle_filled(corner, t.space_2, t.form_primary);
        }
    }

    fn lone_icon(&self, painter: &Painter, bounds: Rect) {
        let place = icon_place(bounds);
        match self.icon {
            None | Some("") => {}
            // The marks of the history are drawn, and play turns into pause.
            Some("timeline_play") if self.selected => icons::glyphs::transport_glyph(painter, place.center(), "pause", self.ink()),
            Some(icon @ ("timeline_first" | "timeline_back" | "timeline_play" | "timeline_forward" | "timeline_last")) => {
                icons::glyphs::transport_glyph(painter, place.center(), icon.trim_start_matches("timeline_"), self.ink());
            }
            Some(icon) => icons::paint_ink(painter, place, icon, self.ink()),
        }
    }

    /// The grip, the icon and the label, one after the other.
    fn line(&self, ui: &mut Ui, painter: &Painter, bounds: Rect, label_opacity: f32) {
        let t = Tokens::get();
        let (side, gap) = if self.title { (t.space_12, t.space_8) } else { (t.space_4, t.space_4) };
        let mut line = Line { left: bounds.shrink2(vec2(side.min(bounds.width() / 2.0), 0.0)), rtl: self.rtl };
        if self.title {
            let size = vec2(t.space_10, t.space_16 + t.space_2);
            let grip = if self.grip_only {
                Rect::from_center_size(bounds.center(), size.min(bounds.size()))
            } else {
                line.take(size.min(line.left.size()), t.space_8)
            };
            let mut dots = ui.new_child(UiBuilder::new().max_rect(grip));
            dots.set_clip_rect(grip.intersect(ui.clip_rect()));
            panel_grip(&mut dots);
        }
        if let Some(icon) = self.icon.filter(|icon| !icon.is_empty()) {
            let size = Vec2::splat(t.form_icon_size.min(line.left.size().min_elem()));
            icons::paint_icon(painter, line.take(size, gap), icon, if self.enabled { 1.0 } else { 0.5 });
        }
        if self.grip_only {
            return;
        }
        let ink = self.ink().gamma_multiply(label_opacity);
        let font = match (self.title, self.selected) {
            (true, _) => type_face::semibold(t.font_heading),
            (false, true) => type_face::semibold(t.font_label),
            (false, false) => FontId::proportional(t.font_label),
        };
        paint_text(ui, start_of(painter, line.left, self.label, &font, self.rtl), self.label, font, ink, false);
    }
}

/// Where to write `label` in `rect` so that it is next to where the line starts.
pub(super) fn start_of(painter: &Painter, rect: Rect, label: &str, font: &FontId, rtl: bool) -> Rect {
    if !rtl {
        return rect;
    }
    let width = painter.layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x;
    rect.with_min_x(rect.right() - width.min(rect.width()))
}

/// Where the icon of a button goes.
fn icon_place(bounds: Rect) -> Rect {
    let t = Tokens::get();
    let side = bounds.size().min_elem().min(t.control_height) - 2.0 * t.form_icon_inset;
    Rect::from_center_size(bounds.center(), Vec2::splat(side.max(0.0)))
}

/// The arrow that unfolds.
pub fn panel_expand_menu_icon(painter: &Painter, rect: Rect, opacity: f32) {
    icons::paint_ink(painter, rect, "chevron", Tokens::get().form_ink.gamma_multiply(opacity));
}

/// The arrow that folds.
pub fn panel_collapse_menu_icon(painter: &Painter, rect: Rect, opacity: f32) {
    icons::paint_ink_flipped(painter, rect, "chevron", Tokens::get().form_ink.gamma_multiply(opacity));
}

/// The button that folds a panel. It works at once, and one arrow turns into the other after.
pub fn panel_host_disclosure(ui: &mut Ui, id: Id, bounds: Rect, label: &str, enabled: bool, collapsed: bool, reduced: bool) -> Response {
    let chrome = HostChrome {
        label,
        icon: None,
        icon_only: true,
        attention: false,
        selected: false,
        enabled,
        drag: false,
        title: false,
        grip_only: false,
        rtl: false,
    };
    let ink = chrome.ink();
    let response = panel_host_control(ui, id, bounds, chrome);
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_expanded(!collapsed));
    let time = torno_theme::panel_motion_duration(ui.ctx(), reduced);
    let open = ui.ctx().animate_bool_with_time_and_easing(id.with("disclosure_ink"), !collapsed, time, torno_theme::panel_motion_ease);
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(bounds));
    let place = icon_place(bounds);
    if open < 1.0 {
        icons::paint_ink(&painter, place, "chevron", ink.linear_multiply(1.0 - open));
    }
    if open > 0.0 {
        icons::paint_ink_flipped(&painter, place, "chevron", ink.linear_multiply(open));
    }
    response
}
