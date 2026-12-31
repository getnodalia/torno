// SPDX-License-Identifier: MIT OR Apache-2.0
//! Panel host header controls, drag grips, transport glyphs, and animated disclosure buttons.

use egui::{Align2, Color32, CursorIcon, FontId, Id, Painter, Rect, Response, Role, Sense, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, vec2};
use torno_theme::Tokens;

use super::panel_grip;
use crate::panel::panel_header_hover;
use crate::{BackingTooltipExt as _, icons, paint_text, type_face};

/// Visual and behavioral description of a panel host header or action control.
pub struct HostChrome<'a> {
    pub label: &'a str,
    pub icon: Option<&'a str>,
    pub icon_only: bool,
    pub attention: bool,
    pub selected: bool,
    pub enabled: bool,
    pub drag: bool,
    pub title: bool,
    pub grip_only: bool,
    pub rtl: bool,
    /// How much of a control that only moves or folds the panel shows: 0 leaves it out until the
    /// pointer or the keyboard comes to the panel's header ([`panel_chrome_shown`]).
    pub shown: f32,
}

fn hover_chrome_id() -> Id {
    Id::unique("panel-chrome-on-hover")
}

/// Whether panel headers keep their grip, menu and fold controls for when the pointer is there.
pub fn set_panel_chrome_on_hover(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(hover_chrome_id(), on));
}

fn panel_chrome_on_hover(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp(hover_chrome_id())).unwrap_or(false)
}

/// How much of the grip, menu and fold controls of the panel `id` shows now: all of them while
/// `wanted` or while they are always kept, fading otherwise.
pub fn panel_chrome_shown(ctx: &egui::Context, id: Id, wanted: bool) -> f32 {
    let shown = wanted || !panel_chrome_on_hover(ctx);
    ctx.animate_bool_with_time(id.with("panel_chrome"), shown, ctx.global_style().animation_time)
}

impl HostChrome<'_> {
    fn ink(&self) -> Color32 {
        let t = Tokens::get();
        if !self.enabled {
            t.form_dim
        } else if self.attention {
            t.form_primary
        } else {
            t.form_ink
        }
    }
}

fn icon_place(bounds: Rect) -> Rect {
    let t = Tokens::get();
    let side = (bounds.size().min_elem().min(t.control_height) - 2.0 * t.form_icon_inset).max(0.0);
    Rect::from_center_size(bounds.center(), Vec2::splat(side))
}

pub(super) fn start_of(painter: &Painter, rect: Rect, label: &str, font: &FontId, rtl: bool) -> Rect {
    if !rtl {
        return rect;
    }
    let width = painter.layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x;
    rect.with_min_x(rect.right() - width.min(rect.width()))
}

fn take_leading(remaining: &mut Rect, size: Vec2, gap: f32, rtl: bool) -> Rect {
    if rtl {
        let rect = Align2::RIGHT_CENTER.anchor_size(remaining.right_center(), size);
        remaining.max.x = (rect.left() - gap).max(remaining.left());
        rect
    } else {
        let rect = Align2::LEFT_CENTER.anchor_size(remaining.left_center(), size);
        remaining.min.x = (rect.right() + gap).min(remaining.right());
        rect
    }
}

/// Renders a panel host control at full label opacity.
pub fn panel_host_control(ui: &mut Ui, id: Id, bounds: Rect, chrome: HostChrome<'_>) -> Response {
    panel_host_control_label_opacity(ui, id, bounds, chrome, 1.0)
}

/// Renders a panel host control with an explicit label opacity multiplier (e.g. during drag).
pub fn panel_host_control_label_opacity(ui: &mut Ui, id: Id, bounds: Rect, chrome: HostChrome<'_>, label_opacity: f32) -> Response {
    let t = Tokens::get();
    let enabled = chrome.enabled && ui.is_enabled();
    let sense = if !enabled {
        Sense::hover()
    } else if chrome.drag {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };

    let response = ui.interact(bounds, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, chrome.label));

    let clip = ui.clip_rect().intersect(bounds);
    let painter = ui.painter().with_clip_rect(clip);
    let shown = if response.has_focus() || response.hovered() { 1.0 } else { chrome.shown };
    let ink = if chrome.icon_only { chrome.ink().gamma_multiply(shown) } else { chrome.ink() };

    let inset = if chrome.icon_only { t.space_2 } else { t.space_4 };
    let ground = bounds.shrink(inset.min(bounds.size().min_elem().max(0.0) / 2.0));
    let hovered = chrome.enabled && response.hovered();

    if chrome.title && (chrome.selected || hovered) {
        panel_header_hover(&painter, ground);
    } else if chrome.selected || hovered {
        let radius = if chrome.icon_only { t.radius_lg.saturating_sub(t.space_4 as u8) } else { t.control_radius };
        let fill = if chrome.selected { t.selected_bg } else { t.hover };
        painter.rect_filled(ground, radius, fill);
    }

    if response.has_focus() {
        painter.rect_stroke(bounds.shrink(t.space_2), t.radius_sm, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
    }

    if chrome.attention && !chrome.grip_only {
        let dot_pos = if chrome.rtl { ground.left_top() } else { ground.right_top() };
        painter.circle_filled(dot_pos, t.space_2, t.form_primary);
    }

    if chrome.icon_only {
        let place = icon_place(bounds);
        match chrome.icon {
            None | Some("") => {}
            Some("timeline_play") if chrome.selected => {
                icons::glyphs::transport_glyph(&painter, place.center(), "pause", ink);
            }
            Some(icon @ ("timeline_first" | "timeline_back" | "timeline_play" | "timeline_forward" | "timeline_last")) => {
                let what = icon.trim_start_matches("timeline_");
                icons::glyphs::transport_glyph(&painter, place.center(), what, ink);
            }
            Some(icon) => {
                icons::paint_ink(&painter, place, icon, ink);
            }
        }
    } else {
        let (side, gap) = if chrome.title { (t.space_12, t.space_8) } else { (t.space_4, t.space_4) };
        let mut remaining = bounds.shrink2(vec2(side.min(bounds.width().max(0.0) / 2.0), 0.0));

        if chrome.title {
            let grip_size = vec2(t.space_10, t.space_16 + t.space_2);
            let grip = if chrome.grip_only {
                Rect::from_center_size(bounds.center(), grip_size.min(bounds.size()))
            } else if panel_chrome_on_hover(ui.ctx()) {
                // In the margin before the title, which stays put when the dots come and go.
                let x = if chrome.rtl { bounds.right() - side / 2.0 } else { bounds.left() + side / 2.0 };
                Rect::from_center_size(egui::pos2(x, bounds.center().y), grip_size.min(bounds.size()))
            } else {
                let size = grip_size.min(remaining.size());
                take_leading(&mut remaining, size, t.space_8, chrome.rtl)
            };
            let mut dots = ui.new_child(UiBuilder::new().max_rect(grip));
            dots.set_clip_rect(grip.intersect(ui.clip_rect()));
            dots.set_opacity(shown);
            panel_grip(&mut dots);
        }

        if let Some(name) = chrome.icon.filter(|s| !s.is_empty()) {
            let icon_side = t.form_icon_size.min(remaining.size().min_elem().max(0.0));
            let place = take_leading(&mut remaining, Vec2::splat(icon_side), gap, chrome.rtl);
            icons::paint_icon(&painter, place, name, if chrome.enabled { 1.0 } else { 0.5 });
        }

        if !chrome.grip_only {
            let label_ink = ink.gamma_multiply(label_opacity);
            let font = if chrome.title {
                type_face::semibold(t.font_heading)
            } else if chrome.selected {
                type_face::semibold(t.font_label)
            } else {
                FontId::proportional(t.font_label)
            };
            let aligned = start_of(&painter, remaining, chrome.label, &font, chrome.rtl);
            let mut text_ui = ui.new_child(UiBuilder::new().max_rect(bounds));
            text_ui.set_clip_rect(clip);
            paint_text(&text_ui, aligned, chrome.label, font, label_ink, false);
        }
    }

    let response =
        if chrome.enabled { response.on_hover_cursor(if chrome.drag { CursorIcon::Grab } else { CursorIcon::PointingHand }) } else { response };
    response.backing_on_hover_text(chrome.label)
}

/// Paints the downward expand-menu chevron at `opacity`.
pub fn panel_expand_menu_icon(painter: &Painter, rect: Rect, opacity: f32) {
    let t = Tokens::get();
    icons::paint_ink(painter, rect, "chevron", t.form_ink.gamma_multiply(opacity));
}

/// Paints the upward collapse-menu chevron at `opacity`.
pub fn panel_collapse_menu_icon(painter: &Painter, rect: Rect, opacity: f32) {
    let t = Tokens::get();
    icons::paint_ink_flipped(painter, rect, "chevron", t.form_ink.gamma_multiply(opacity));
}

/// Renders an animated panel disclosure chevron that crossfades ink opacity without changing layout.
pub fn panel_host_disclosure(ui: &mut Ui, id: Id, bounds: Rect, label: &str, enabled: bool, collapsed: bool, reduced: bool) -> Response {
    panel_host_disclosure_shown(ui, id, bounds, label, enabled, collapsed, reduced, 1.0)
}

/// [`panel_host_disclosure`] with `shown` of its ink ([`HostChrome::shown`]).
#[expect(clippy::too_many_arguments)]
pub fn panel_host_disclosure_shown(
    ui: &mut Ui,
    id: Id,
    bounds: Rect,
    label: &str,
    enabled: bool,
    collapsed: bool,
    reduced: bool,
    shown: f32,
) -> Response {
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
        shown,
    };
    let ink = chrome.ink();
    let response = panel_host_control(ui, id, bounds, chrome);
    let ink = if response.has_focus() || response.hovered() { ink } else { ink.gamma_multiply(shown) };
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
