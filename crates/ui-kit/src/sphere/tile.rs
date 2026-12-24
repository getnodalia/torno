//! The materials of a library, three in a row.
use super::{Sphere, paint_sphere};
use crate::{Container, Surface, type_face};
use egui::text::LayoutJob;
use egui::{Align, Align2, FontId, Rect, Response, Role, Sense, StrokeKind, Tooltip, Ui, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};
use torno_ui_registry::{publish_rect, publish_target};

const COLUMNS: usize = 3;

/// A material in a grid.
pub struct SphereTile<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub sphere: Sphere,
    pub selected: bool,
    /// How many things of the design have it. None shows no count.
    pub users: usize,
    pub tip: &'a str,
    pub badge: Option<&'a str>,
}

impl SphereTile<'_> {
    pub fn show(&self, ui: &mut Ui) -> Response {
        let t = Tokens::get();
        let ball = t.control_height + t.space_10;
        // Two whole lines of the name, as they will be laid out: that rounds them up to pixels.
        let line = ui.painter().layout_no_wrap(" ".to_owned(), type_face::semibold(t.font_small), t.form_ink).size().y;
        let height = t.space_14 + ball + t.space_6 + 2.0 * line + t.space_4;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let response = ui.interact(rect, ui.make_persistent_id(self.id), Sense::click_and_drag());
        response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), self.selected, self.name));
        publish_target(self.id, rect);

        let (ground, ink) = if self.selected {
            (t.selected_bg, t.selected_ink)
        } else if response.hovered() {
            (t.hover, t.form_ink)
        } else {
            (t.control_fill, t.form_ink)
        };
        ui.painter().rect_filled(rect, t.radius_xl, ground);
        if response.has_focus() {
            ui.painter().rect_stroke(rect, t.radius_xl, egui::Stroke::new(1.0, t.form_primary), StrokeKind::Inside);
        }
        let place = Rect::from_center_size(pos2(rect.center().x, rect.top() + t.space_14 + ball / 2.0), Vec2::splat(ball));
        paint_sphere(ui, place, self.sphere);
        self.corners(ui, rect);
        let label = Rect::from_min_max(pos2(rect.left() + t.space_4, place.bottom() + t.space_6), rect.max - Vec2::splat(t.space_4));
        self.label(ui, label, ink);
        self.tip(ui, &response);
        response
    }

    /// The badge at the left and the count at the right.
    fn corners(&self, ui: &Ui, rect: Rect) {
        const MOST: usize = 99;
        let t = Tokens::get();
        let font = type_face::semibold(t.font_badge);
        if let Some(badge) = self.badge {
            ui.painter().text(rect.min + Vec2::splat(t.space_4), Align2::LEFT_TOP, badge, font.clone(), t.form_dim);
        }
        if self.users == 0 {
            return;
        }
        let count = if self.users > MOST { format!("{MOST}+") } else { self.users.to_string() };
        let count = ui.painter().layout_no_wrap(count, font, t.on_accent);
        let size = vec2((count.size().x + t.space_8).max(t.space_16), t.space_16);
        let pill = Align2::RIGHT_TOP.anchor_size(rect.right_top() + vec2(-t.space_4, t.space_4), size);
        ui.painter().rect_filled(pill, t.radius_lg, TabAccent::current(ui.ctx()).ink);
        ui.painter().galley(pill.center() - count.size() / 2.0, count, t.on_accent);
    }

    /// The name, in two lines at most.
    fn label(&self, ui: &Ui, rect: Rect, ink: egui::Color32) {
        let t = Tokens::get();
        let font = if self.selected { type_face::semibold(t.font_small) } else { FontId::proportional(t.font_small) };
        let mut job = LayoutJob::simple(self.name.to_owned(), font, ink, rect.width());
        job.halign = Align::Center;
        job.wrap.max_rows = 2;
        let name = ui.painter().layout_job(job);
        let at = rect.center_top() - vec2(name.rect.center().x, name.rect.top());
        publish_rect(&format!("{}:label", self.id), rect);
        publish_rect(&format!("{}:galley", self.id), name.rect.translate(at.to_vec2()));
        ui.painter().with_clip_rect(ui.clip_rect().intersect(rect)).galley(at, name, ink);
    }

    fn tip(&self, ui: &Ui, response: &Response) {
        let mut tip = Tooltip::for_enabled(response);
        tip.popup = tip.popup.frame(Container::new(ui.ctx(), Surface::Toast).tooltip_frame(ui.ctx()));
        Container::show_tooltip(response.id, tip, |ui| ui.label(self.tip));
    }
}

/// Which of `tiles` was clicked.
pub fn sphere_grid(ui: &mut Ui, tiles: &[SphereTile<'_>]) -> Option<usize> {
    sphere_grid_drag(ui, tiles).0
}

/// Which of `tiles` was clicked, and which one starts to be dragged. The caller carries it.
pub fn sphere_grid_drag(ui: &mut Ui, tiles: &[SphereTile<'_>]) -> (Option<usize>, Option<usize>) {
    ui.spacing_mut().item_spacing = Vec2::splat(Tokens::get().space_8);
    let (mut clicked, mut dragged) = (None, None);
    let mut tiles = tiles.iter().enumerate().peekable();
    while tiles.peek().is_some() {
        ui.columns(COLUMNS, |columns| {
            for (ui, (index, tile)) in columns.iter_mut().zip(tiles.by_ref()) {
                let response = tile.show(ui);
                clicked = clicked.or(response.clicked().then_some(index));
                dragged = dragged.or(response.drag_started().then_some(index));
            }
        });
    }
    (clicked, dragged)
}
