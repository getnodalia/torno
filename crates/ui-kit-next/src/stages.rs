// SPDX-License-Identifier: MIT OR Apache-2.0
//! Top workspace/ribbon card geometry and multi-stage bar chrome.

use egui::scroll_area::ScrollBarVisibility;
use egui::{Context, FontId, Id, Pos2, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};

use crate::{BackingTooltipExt as _, Container, LayoutMode, Surface, actions, disclosure, form, icons, text, type_face};

const WORKSPACE_WIDTH: f32 = 104.0;

/// Split header geometry placing the workspace switcher beside the ribbon/stage bar.
#[derive(Clone, Copy, Debug)]
pub struct Cards {
    pub workspace: Rect,
    pub ribbon: Rect,
    pub bottom: f32,
}

fn side_by_side(corner: Pos2, right: f32, gap: f32, first: f32, height: f32) -> Cards {
    let right = right.max(corner.x);
    let bottom = corner.y + height;
    let split = (corner.x + first).min(right);
    let workspace = Rect::from_min_max(corner, pos2(split, bottom));
    let ribbon = Rect::from_min_max(pos2((split + gap).min(right), corner.y), pos2(right, bottom));
    Cards { workspace, ribbon, bottom }
}

impl Cards {
    /// Computes workspace and ribbon rects for the given layout mode and dimensions.
    pub fn new(available: Rect, mode: LayoutMode, ribbon_height: f32, workspace_width: f32) -> Self {
        let chrome = Container::for_layout(mode, Surface::Chrome);
        let gap = chrome.gap();
        let line = if chrome.floating() { 0.0 } else { 1.0 };
        let cards = side_by_side(available.min + Vec2::splat(gap), available.right() - gap, gap, workspace_width, ribbon_height);
        Self { workspace: cards.workspace.with_max_y(cards.workspace.bottom() - line), ribbon: cards.ribbon, bottom: cards.bottom + gap }
    }
}

/// One action of a tool or stage bar, described as plain data.
pub struct StageAction<'a> {
    pub icon: Option<&'a str>,
    pub label: &'a str,
    pub enabled: bool,
    pub primary: bool,
    pub reason: Option<&'a str>,
}

/// Result of drawing [`StageBar::header`], including clicked stage/action and clipped rects.
#[derive(Default)]
pub struct StageResponse {
    pub stage: Option<usize>,
    pub action: Option<usize>,
    pub chips: Vec<Rect>,
    pub actions: Vec<Rect>,
}

fn closed_search_width(ctx: &Context, key: Option<&str>) -> f32 {
    let t = Tokens::get();
    let edge = t.space_4;
    let gap = t.space_4;
    let cap = t.space_4;
    let hint = torno_ui_text::tr_label("Search commands");
    let wide = |text_str: &str, font: FontId| ctx.fonts_mut(|f| f.layout_no_wrap(text_str.to_owned(), font, t.form_dim).size().x);
    let hint_w = wide(hint, FontId::proportional(t.font_button));
    let key_w = key.map_or(0.0, |k| gap + cap + wide(k, FontId::monospace(t.font_small)));
    (2.0 * edge + t.space_16 + gap + hint_w + key_w + t.space_2).ceil()
}

/// Helpers for building two-row workspace stage bars (stage header + scrolling tool strip).
pub struct StageBar;

impl StageBar {
    pub const HEIGHT: f32 = 88.0;
    pub const HEADER_HEIGHT: f32 = 36.0;

    /// Computes workspace and stage-bar card rects inside `available`.
    pub fn cards(available: Rect) -> Cards {
        let gap = Tokens::get().space_8;
        let top = (available.top() + gap).min(available.bottom());
        let height = Self::HEIGHT.min(available.bottom() - top).max(0.0);
        let corner = pos2(available.left() + gap, top);
        let cards = side_by_side(corner, available.right() - gap, gap, WORKSPACE_WIDTH, height);
        Cards { bottom: (cards.bottom + gap).min(available.bottom()), ..cards }
    }

    /// Paints the workspace badge (icon, bold workspace name, caption + dropdown chevron) inside `rect`.
    pub fn workspace(ui: &Ui, rect: Rect, icon: &str, label: &str, caption: &str) {
        let t = Tokens::get();
        let middle = rect.center();
        let icon_rect = Rect::from_center_size(middle - vec2(0.0, t.space_16), Vec2::splat(t.control_height + t.space_2));
        icons::paint_icon(ui.painter(), icon_rect, icon, 1.0);

        let name_font = type_face::semibold(t.font_button);
        let name_w = text::width(ui, label, name_font.clone());
        let name_rect = Rect::from_center_size(middle + vec2(0.0, t.space_8), vec2(name_w.min(rect.width()), t.space_16));
        text::paint_text(ui, name_rect, label, name_font, TabAccent::current(ui.ctx()).ink, false);

        let cap_font = FontId::proportional(t.font_small);
        let cap_w = text::width(ui, caption, cap_font.clone());
        let words = Rect::from_center_size(middle + vec2(-t.space_4, t.space_24), vec2(cap_w.min(rect.width()), t.space_16));
        text::paint_text(ui, words, caption, cap_font, t.text_dim, false);

        let arrow = Rect::from_center_size(pos2(words.right() + t.space_6, words.center().y), Vec2::splat(t.space_8));
        disclosure::dropdown_indicator(ui.painter(), arrow, t.text_dim);
    }

    /// Draws a vertical hairline separator between tool groups.
    pub fn separator(ui: &mut Ui) {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(vec2(1.0, t.space_16 + t.space_4), Sense::hover());
        ui.painter().vline(rect.center().x, rect.y_range(), t.control_border_stroke(t.dialog_rule));
    }

    /// Draws a compact square icon action button inside the tool strip.
    pub fn icon_action(ui: &mut Ui, icon: &str, label: &str) -> Response {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(t.control_height - t.space_2), Sense::hover());
        actions::icon_button_at(ui, rect, icon, label)
    }

    /// Adds standard horizontal spacing between related tools.
    pub fn tool_gap(ui: &mut Ui) {
        ui.add_space(Tokens::get().space_4);
    }

    /// Renders a muted small semibold section caption inside the tool strip.
    pub fn caption(ui: &mut Ui, label: &str) {
        let t = Tokens::get();
        let font = type_face::semibold(t.font_small);
        let words = text::width(ui, label, font.clone());
        let (rect, _) = ui.allocate_exact_size(vec2(words + t.space_8, t.control_height), Sense::hover());
        text::paint_text(ui, rect.shrink2(vec2(t.space_4, 0.0)), label, font, t.text_dim, false);
    }

    /// Renders a bounded inline help pill that truncates cleanly within `max_width`.
    pub fn note_bounded(ui: &mut Ui, label: &str, max_width: f32) -> Response {
        let t = Tokens::get();
        let font = FontId::proportional(t.font_label);
        let lead = t.space_8 + t.space_14 + t.space_6;
        let most = max_width.max(t.control_height);
        let width = (lead + text::width(ui, label, font.clone()) + t.space_8).min(most);
        let (rect, response) = ui.allocate_exact_size(vec2(width, t.control_height - t.space_2), Sense::hover());
        ui.painter().rect_filled(rect, t.control_radius, t.dialog_footer);
        let icon_rect = Rect::from_center_size(pos2(rect.left() + t.space_8 + t.space_14 / 2.0, rect.center().y), Vec2::splat(t.space_14));
        icons::paint_ink(ui.painter(), icon_rect, "help", t.text_dim);
        text::paint_text(ui, rect.with_min_x((rect.left() + lead).min(rect.right())), label, font, t.text_dim, false);
        response
    }

    /// Hosts either the top stage header (`tools = false`) or bottom tool strip (`tools = true`).
    pub fn row<R>(ui: &mut Ui, card: Rect, tools: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let t = Tokens::get();
        let split = (card.top() + Self::HEADER_HEIGHT).min(card.bottom());
        let area = if tools { card.with_min_y(split) } else { card.with_max_y(split) };
        if !area.is_finite() || area.size().min_elem() < t.control_height {
            return None;
        }
        if tools {
            t.secondary_hline(ui.painter(), area.x_range(), area.top() + 0.5, t.dialog_rule);
        }
        let (margin, gap) = if tools { (t.space_8, t.space_8) } else { (t.space_6, t.space_4) };
        let inner = area.shrink2(vec2(margin, 0.0));
        let out = ui
            .scope_builder(UiBuilder::new().id_salt(("torno_stages", tools)).max_rect(inner), |ui| {
                ui.shrink_clip_rect(area);
                ScrollArea::horizontal()
                    .id_salt("row")
                    .auto_shrink([false; 2])
                    .animated(false)
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(inner.width());
                        ui.set_height(inner.height());
                        form::scope(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                            ui.horizontal_centered(add).inner
                        })
                    })
                    .inner
            })
            .inner;
        Some(out)
    }

    /// Renders numbered stage chips, right-aligned stage actions, and reserves command search space.
    pub fn header(ui: &mut Ui, selected: usize, labels: &[&str], actions_list: &[StageAction<'_>]) -> StageResponse {
        let t = Tokens::get();
        let accent = TabAccent::current(ui.ctx());
        let mut out = StageResponse::default();

        for (index, label) in labels.iter().enumerate() {
            if index > 0 {
                let (line, _) = ui.allocate_exact_size(vec2(t.space_16, t.control_height), Sense::hover());
                t.secondary_hline(ui.painter(), line.x_range(), line.center().y, t.dialog_rule);
            }
            let open = index == selected;
            let disc = t.space_16 + t.space_2;
            let lead = t.space_6 + disc + t.space_8;
            let bold = type_face::semibold(t.font_button);
            let width = lead + text::width(ui, label, bold.clone()).ceil() + t.space_14;
            let (rect, chip) = ui.allocate_exact_size(vec2(width, t.control_height + t.space_2), Sense::click());

            let (fill, disc_fill, number_ink, ink) = if open {
                (accent.soft, accent.color, t.on_accent, accent.ink)
            } else {
                let fill = if chip.hovered() { t.hover } else { egui::Color32::TRANSPARENT };
                (fill, t.control_fill.lerp_to_gamma(t.text_dim, 0.18), t.text, t.text)
            };

            ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
            let middle = pos2(rect.left() + t.space_6 + disc / 2.0, rect.center().y);
            ui.painter().circle_filled(middle, disc / 2.0, disc_fill);
            ui.painter().text(middle, egui::Align2::CENTER_CENTER, (index + 1).to_string(), type_face::semibold(t.font_small), number_ink);

            let label_font = if open { bold } else { FontId::proportional(t.font_button) };
            let text_rect = rect.with_min_x((rect.left() + lead).min(rect.right())).with_max_x((rect.right() - t.space_12).max(rect.left()));
            text::paint_text(ui, text_rect, label, label_font, ink, false);

            let enabled = ui.is_enabled();
            chip.widget_info(|| WidgetInfo::selected(Role::Button, enabled, open, *label));
            out.chips.push(chip.rect.intersect(ui.clip_rect()));
            if chip.clicked() {
                out.stage = Some(index);
            }
        }

        let search = closed_search_width(ui.ctx(), Some("S")).max(188.0);
        let buttons_w: f32 = actions_list.iter().map(|a| actions::icon_label_width(ui, a.label, a.icon, a.primary)).sum();
        let gaps = t.space_4 * (actions_list.len() + 2) as f32;
        ui.add_space((ui.available_width() - search - buttons_w - gaps).max(t.space_8));

        for (index, action) in actions_list.iter().enumerate() {
            let btn = actions::icon_label_action(ui, action.label, action.icon, action.enabled, action.primary);
            out.actions.push(btn.rect.intersect(ui.clip_rect()));
            if btn.clicked() {
                out.action = Some(index);
            }
            if let Some(reason) = action.reason {
                btn.backing_on_disabled_hover_text(reason);
            }
        }

        ui.add_space((ui.available_width() - search).max(0.0));
        let (slot, _) = ui.allocate_exact_size(vec2(search, t.control_height), Sense::hover());
        let place = slot.intersect(ui.clip_rect());
        let search_key = Id::unique("sc_ribbon_search");
        ui.ctx().data_mut(|d| {
            d.remove::<Rect>(search_key);
            if place.is_positive() {
                d.insert_temp(search_key, place);
            }
        });

        out
    }
}
