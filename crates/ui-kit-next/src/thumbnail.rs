// SPDX-License-Identifier: MIT OR Apache-2.0
//! Thumbnail choice chips and dashed "add" tiles for render shots and visual galleries.

use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{Align2, FontId, Image, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextureId, Ui, Vec2, WidgetInfo, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

use crate::{BackingTooltipExt as _, dash, icons, preferences, text, type_face};

const PROGRESS_STEPS: usize = 32;

/// Visual state of a [`thumbnail_choice`] chip.
#[derive(Default)]
pub struct ThumbnailChoice {
    pub texture: Option<TextureId>,
    pub selected: bool,
    pub modified: bool,
    pub progress: Option<f32>,
}

/// Renders a selectable thumbnail chip with optional texture, modified dot, and progress ring.
pub fn thumbnail_choice(ui: &mut Ui, key: &str, label: &str, state: ThumbnailChoice) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let picture_size = vec2(t.control_height + t.space_24, t.control_height + t.space_2);
    let font = type_face::semibold(t.font_small);
    let name_width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), t.form_ink).size().x.min(2.0 * t.form_label_width);
    let chip_size = vec2(t.space_4 + picture_size.x + t.space_8 + name_width + t.space_10, picture_size.y + 2.0 * t.space_4);
    let (rect, response) = ui.allocate_exact_size(chip_size, Sense::click());

    let (fill, ink) = if state.selected {
        (accent.soft, accent.ink)
    } else if response.hovered() {
        (t.hover, t.form_ink)
    } else {
        (t.control_fill, t.form_ink)
    };

    ui.painter().rect_filled(rect, t.control_radius, fill);

    let picture = Rect::from_min_size(rect.min + Vec2::splat(t.space_4), picture_size);
    ui.painter().rect_filled(picture, t.radius_sm, t.dialog_footer);
    if let Some(texture) = state.texture {
        Image::new((texture, picture.size())).corner_radius(t.radius_sm).paint_at(ui, picture);
    } else {
        icons::paint_ink(ui.painter(), Rect::from_center_size(picture.center(), Vec2::splat(t.space_14)), "camera", t.form_dim);
    }

    let text_rect = rect.with_min_x(picture.right() + t.space_8).with_max_x(rect.right() - t.space_4);
    text::paint_text(ui, text_rect, label, font, ink, false);

    if state.modified {
        let dot = Rect::from_center_size(rect.right_top() + vec2(-t.space_6, t.space_6), Vec2::splat(t.space_6));
        ui.painter().circle_filled(dot.center(), t.space_3, t.warning);
        publish_rect(&format!("dialog:list:{key}:modified"), dot);
    }

    if let Some(done) = state.progress {
        let center = picture.center();
        ui.painter().circle_filled(center, t.space_8 + t.space_3, t.dialog_body);
        ui.painter().circle_stroke(center, t.space_8, Stroke::new(t.space_2, t.control_fill));
        let clamped = if done.is_finite() { done.clamp(0.03, 1.0) } else { 0.03 };
        let turn = TAU * clamped;
        let arc: Vec<_> = (0..=PROGRESS_STEPS)
            .map(|step| {
                let angle = turn * step as f32 / PROGRESS_STEPS as f32 - FRAC_PI_2;
                center + t.space_8 * Vec2::angled(angle)
            })
            .collect();
        ui.painter().add(Shape::line(arc, Stroke::new(t.space_2, t.form_primary)));
        publish_rect(&format!("dialog:list:{key}:progress"), picture);
    }

    if response.has_focus() {
        ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
    }

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, state.selected, label));
    publish_target(&format!("dialog:list:{key}"), rect);
    response.backing_on_hover_text(label)
}

/// Renders a dashed square `+` action tile.
pub fn add_choice(ui: &mut Ui, label: &str) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.control_height + t.space_8), Sense::click());
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, t.control_radius, t.hover);
    }

    let mut outline = preferences::rounded_perimeter(rect.shrink(t.space_2), f32::from(t.control_radius));
    if let Some(&first) = outline.first() {
        outline.push(first);
    }
    ui.painter().extend(dash::dashed_line(&outline, ui.clip_rect(), Stroke::new(1.0, t.control_border), t.space_3, t.space_3));

    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(t.font_subtitle), if lit { t.form_ink } else { t.form_dim });

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response.backing_on_hover_text(label)
}
