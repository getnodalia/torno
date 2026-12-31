// SPDX-License-Identifier: MIT OR Apache-2.0
//! Selectable, draggable material tiles and 3-column grids.

use egui::text::LayoutJob;
use egui::{Align, Align2, Color32, FontId, Rect, Response, Role, Sense, Stroke, StrokeKind, Tooltip, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

use super::{Sphere, paint_sphere};
use crate::{Container, Surface, type_face};

const COLUMNS: usize = 3;

/// Descriptor for a material tile in a 3-column swatch grid.
pub struct SphereTile<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub sphere: Sphere,
    pub selected: bool,
    pub users: usize,
    pub tip: &'a str,
    pub badge: Option<&'a str>,
}

impl SphereTile<'_> {
    /// Renders this material tile and returns its click/drag interaction response.
    pub fn show(&self, ui: &mut Ui) -> Response {
        let t = Tokens::get();
        let ball = t.control_height + t.space_10;
        let line_height = ui.painter().layout_no_wrap(" ".to_owned(), type_face::semibold(t.font_small), Color32::PLACEHOLDER).size().y;
        let height = t.space_14 + ball + t.space_6 + 2.0 * line_height + t.space_4;
        let width = ui.available_width().max(0.0);

        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let response = ui.interact(rect, ui.make_persistent_id(self.id), Sense::click_and_drag());
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, self.selected, self.name));
        publish_target(self.id, rect);

        let (ground, ink) = if self.selected {
            (t.selected_bg, t.selected_ink)
        } else if response.hovered() {
            (t.hover, t.form_ink)
        } else {
            (t.control_fill, t.form_ink)
        };

        let painter = ui.painter();
        painter.rect_filled(rect, t.radius_xl, ground);
        if response.has_focus() {
            painter.rect_stroke(rect, t.radius_xl, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
        }

        let sphere_rect = Rect::from_center_size(pos2(rect.center().x, rect.top() + t.space_14 + ball / 2.0), Vec2::splat(ball));
        paint_sphere(ui, sphere_rect, self.sphere);

        let badge_font = type_face::semibold(t.font_badge);
        if let Some(badge) = self.badge {
            painter.text(rect.min + Vec2::splat(t.space_4), Align2::LEFT_TOP, badge, badge_font.clone(), t.form_dim);
        }
        if self.users > 0 {
            let count_text = if self.users > 99 { "99+".to_owned() } else { self.users.to_string() };
            let galley = painter.layout_no_wrap(count_text, badge_font, t.on_accent);
            let pill_size = vec2((galley.size().x + t.space_8).max(t.space_16), t.space_16);
            let pill = Align2::RIGHT_TOP.anchor_size(rect.right_top() + vec2(-t.space_4, t.space_4), pill_size);
            let accent = TabAccent::current(ui.ctx());
            painter.rect_filled(pill, t.radius_lg, accent.ink);
            let text_pos = Align2::CENTER_CENTER.anchor_size(pill.center(), galley.size()).min;
            painter.galley(text_pos, galley, t.on_accent);
        }

        let label_rect = Rect::from_min_max(
            pos2((rect.left() + t.space_4).min(rect.right()), (sphere_rect.bottom() + t.space_6).min(rect.bottom())),
            pos2((rect.right() - t.space_4).max(rect.left()), (rect.bottom() - t.space_4).max(rect.top())),
        );
        let label_font = if self.selected { type_face::semibold(t.font_small) } else { FontId::proportional(t.font_small) };
        let mut job = LayoutJob::simple(self.name.to_owned(), label_font, ink, label_rect.width().max(0.0));
        job.halign = Align::Center;
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        let at = label_rect.center_top() - vec2(galley.rect.center().x, galley.rect.top());
        publish_rect(&format!("{}:label", self.id), label_rect);
        publish_rect(&format!("{}:galley", self.id), galley.rect.translate(at.to_vec2()));
        painter.with_clip_rect(ui.clip_rect().intersect(label_rect)).galley(at, galley, ink);

        if !self.tip.is_empty() {
            let mut tip = Tooltip::for_enabled(&response);
            tip.popup = tip.popup.frame(Container::new(ui.ctx(), Surface::Toast).tooltip_frame(ui.ctx()));
            Container::show_tooltip(response.id, tip, |ui| {
                ui.label(self.tip);
            });
        }

        response
    }
}

/// Renders `tiles` in a 3-column grid and returns the first clicked tile index, if any.
pub fn sphere_grid(ui: &mut Ui, tiles: &[SphereTile<'_>]) -> Option<usize> {
    sphere_grid_drag(ui, tiles).0
}

/// Renders `tiles` in a 3-column grid and returns `(first_clicked, first_drag_started)`.
pub fn sphere_grid_drag(ui: &mut Ui, tiles: &[SphereTile<'_>]) -> (Option<usize>, Option<usize>) {
    let t = Tokens::get();
    ui.spacing_mut().item_spacing = Vec2::splat(t.space_8);
    let mut clicked = None;
    let mut dragged = None;

    for (row_idx, row) in tiles.chunks(COLUMNS).enumerate() {
        ui.columns(COLUMNS, |cols| {
            for (col_idx, (col_ui, tile)) in cols.iter_mut().zip(row.iter()).enumerate() {
                let index = row_idx * COLUMNS + col_idx;
                let response = tile.show(col_ui);
                if clicked.is_none() && response.clicked() {
                    clicked = Some(index);
                }
                if dragged.is_none() && response.drag_started() {
                    dragged = Some(index);
                }
            }
        });
    }

    (clicked, dragged)
}
