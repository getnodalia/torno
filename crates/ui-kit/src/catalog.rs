//! The parts of a library card: what it lists, and a note under it.
use crate::BackingTooltipExt as _;
use crate::type_face;
use egui::text::LayoutJob;
use egui::{Align2, FontId, Id, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, UiStackInfo, WidgetInfo, pos2, vec2};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

const CATALOG: &str = "torno_catalog";

/// A library card: its rows stand further apart, and its captions are smaller.
pub fn catalog_scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let tagged = UiBuilder::new().ui_stack_info(UiStackInfo::default().with_tag(CATALOG));
    let spaced = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = Tokens::get().space_8;
        add(ui)
    };
    ui.scope_builder(tagged, spaced).inner
}

pub(super) fn in_catalog(ui: &Ui) -> bool {
    ui.stack().iter().any(|level| level.tags().contains(CATALOG))
}

/// The height of [`catalog_footer`].
pub fn catalog_footer_height(ui: &Ui) -> f32 {
    let t = Tokens::get();
    let line = ui.fonts_mut(|fonts| fonts.row_height(&FontId::proportional(t.font_small)));
    t.control_height.max(line + 2.0 * t.space_8)
}

/// A note of one line under a library, after an information mark.
pub fn catalog_footer(ui: &mut Ui, text: &str) -> Response {
    let t = Tokens::get();
    let height = catalog_footer_height(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let mark = pos2(rect.left() + t.space_6, rect.center().y);
    ui.painter().circle_filled(mark, t.space_6, t.control_fill);
    ui.painter().text(mark, Align2::CENTER_CENTER, "i", type_face::semibold(t.font_badge), t.form_dim);
    let words = Rect::from_min_max(pos2(rect.left() + t.space_12 + t.space_8, rect.top()), rect.max);
    let mut job = LayoutJob::simple(text.to_owned(), FontId::proportional(t.font_small), t.form_dim, words.width().max(1.0));
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(Align2::LEFT_CENTER.align_size_within_rect(galley.size(), words).min, galley, t.form_dim);
    response.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), text));
    publish_rect("catalog:footer", rect);
    response
}

/// [`catalog_footer`] with more to say in its tooltip.
pub fn catalog_footer_with_tip(ui: &mut Ui, text: &str, tip: &str) {
    let _ = catalog_footer(ui, text).backing_on_hover_text(tip);
}

/// A list that fills its card over the details of what is chosen in it. Each scrolls by itself,
/// and the list keeps its least height whatever the details need.
pub struct CatalogLayout {
    id: Id,
    key: String,
    bounds: Rect,
    /// The height of the details, as measured the last time.
    details: f32,
    least: f32,
}

impl CatalogLayout {
    pub fn new(ui: &Ui, id: &str, min_rows: usize) -> Self {
        let t = Tokens::get();
        let gaps = min_rows.saturating_sub(1) as f32 * ui.spacing().item_spacing.y;
        let memory = ui.make_persistent_id(id);
        Self {
            id: memory,
            key: id.to_owned(),
            bounds: ui.available_rect_before_wrap(),
            details: ui.data(|data| data.get_temp(memory)).unwrap_or_default(),
            least: min_rows as f32 * (t.control_height + t.space_10) + gaps,
        }
    }

    fn part(&self, name: &str, height: f32) -> ScrollArea {
        ScrollArea::vertical().id_salt(self.id.with(name)).max_height(height).min_scrolled_height(0.0)
    }

    pub fn body<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        let room = ui.available_height().max(0.0);
        let height = (room - self.details - ui.spacing().item_spacing.y).max(self.least).min(room);
        let shown = self.part("body", height).auto_shrink([false, false]).show(ui, add);
        publish_rect(&format!("{}:body", self.key), shown.inner_rect);
        shown.inner
    }

    pub fn footer(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        let shown = self.part("footer", ui.available_height().max(0.0)).auto_shrink([false, true]).show(ui, add);
        let details = shown.content_size.y;
        ui.data_mut(|data| data.insert_temp(self.id, details));
        if (details - self.details).abs() > 0.5 {
            // The list was laid out for another height: do this frame again.
            ui.ctx().request_discard("the details of a library changed height");
        }
        publish_rect(&format!("{}:content", self.key), self.bounds);
        publish_rect(&format!("{}:footer", self.key), shown.inner_rect);
    }
}
