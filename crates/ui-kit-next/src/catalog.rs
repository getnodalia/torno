// SPDX-License-Identifier: MIT OR Apache-2.0
//! A catalog: a list over the details of the chosen item, each scrolling by itself.

use egui::{Align2, FontId, Id, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, UiKind, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use crate::{BackingTooltipExt as _, dimension, style, text, type_face};

const TAG: &str = "torno-kit/catalog";

/// Runs `add` as the content of a catalog: tighter rows, and widgets draw their compact looks.
pub fn catalog_scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = UiBuilder::new().ui_stack_info(UiStackInfo::new(UiKind::GenericArea).with_tag_value(TAG, true));
    ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.y = Tokens::get().space_8;
        add(ui)
    })
    .inner
}

/// Whether `ui` is inside a [`catalog_scope`].
#[allow(dead_code, reason = "read by the controls package")]
pub(crate) fn in_catalog(ui: &Ui) -> bool {
    ui.stack().iter().any(|frame| frame.tags().contains(TAG))
}

pub fn catalog_footer_height(ui: &Ui) -> f32 {
    let t = Tokens::get();
    let line = ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(t.font_small)));
    t.control_height.max(line + 2.0 * t.space_8)
}

/// A note about the chosen item: an "i" mark and one line.
pub fn catalog_footer(ui: &mut Ui, text: &str) -> Response {
    let t = Tokens::get();
    let size = vec2(dimension(ui.available_width()), catalog_footer_height(ui));
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    publish_rect("catalog:footer", rect);
    if ui.is_rect_visible(rect) {
        let mark = pos2(rect.left() + t.space_6, rect.center().y);
        ui.painter().circle_filled(mark, t.space_6, style::surface(&t));
        ui.painter().text(mark, Align2::CENTER_CENTER, "i", type_face::semibold(t.font_badge), t.form_dim);
        let words = Rect::from_min_max(pos2(mark.x + t.space_6 + t.space_6, rect.top()), rect.max);
        text::paint_text(ui, words, text, FontId::proportional(t.font_small), t.form_dim, false);
    }
    response
}

pub fn catalog_footer_with_tip(ui: &mut Ui, text: &str, tip: &str) {
    catalog_footer(ui, text).on_backed_text(tip);
}

/// The room of a catalog, shared between the list (`body`) and the details (`footer`).
pub struct CatalogLayout {
    id: String,
    area: Rect,
    min_rows: usize,
}

impl CatalogLayout {
    pub fn new(ui: &Ui, id: &str, min_rows: usize) -> Self {
        Self { id: id.to_owned(), area: ui.available_rect_before_wrap(), min_rows }
    }

    /// Where the height of the details measured last frame is kept.
    fn memory(&self) -> Id {
        Id::unique("torno-kit/catalog-details").with(&self.id)
    }

    fn body_height(&self, ui: &Ui, details: f32) -> f32 {
        let t = Tokens::get();
        let gap = ui.spacing().item_spacing.y;
        let room = dimension(self.area.height() - gap);
        let rows = self.min_rows.min(1000) as f32;
        let least = rows * (t.control_height + t.space_10) + (rows - 1.0).max(0.0) * gap;
        dimension(room - details).max(least).min(room)
    }

    pub fn body<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let details = ui.data(|d| d.get_temp::<f32>(self.memory())).unwrap_or(0.0);
        let height = self.body_height(ui, details);
        let out = ScrollArea::vertical()
            .id_salt((&self.id, "body"))
            .auto_shrink([false, false])
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, add);
        publish_rect(&format!("{}:body", self.id), out.inner_rect);
        out.inner
    }

    pub fn footer(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        let assumed = ui.data(|d| d.get_temp::<f32>(self.memory())).unwrap_or(0.0);
        let room = dimension(self.area.bottom() - ui.cursor().top());
        let out =
            ScrollArea::vertical().id_salt((&self.id, "footer")).auto_shrink([false, true]).max_height(room).min_scrolled_height(room).show(ui, add);
        publish_rect(&format!("{}:footer", self.id), out.inner_rect);
        let content = Rect::from_min_max(self.area.min, pos2(self.area.right(), out.inner_rect.bottom()));
        publish_rect(&format!("{}:content", self.id), content);
        let height = out.content_size.y;
        if (height - assumed).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(self.memory(), height));
            // Only a change that moves the list is worth a second pass.
            if (self.body_height(ui, height) - self.body_height(ui, assumed)).abs() > 0.5 {
                ui.ctx().request_discard("catalog details changed height");
            }
        }
    }
}
