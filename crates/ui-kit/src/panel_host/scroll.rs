//! What resizes panels and what scrolls them when there is no room for all.
use crate::BackingTooltipExt as _;
use egui::accesskit::{Orientation, Role};
use egui::{CursorIcon, EventFilter, Id, Key, Modifiers, Rect, Response, Sense, StrokeKind, Ui, WidgetInfo, pos2};
use torno_theme::Tokens;

fn orientation(horizontal: bool) -> Orientation {
    if horizontal { Orientation::Horizontal } else { Orientation::Vertical }
}

/// While it has the keyboard, the arrows are for it.
fn keep_arrows(ui: &Ui, response: &Response, horizontal: bool, vertical: bool) {
    if response.has_focus() {
        let arrows = EventFilter { horizontal_arrows: horizontal, vertical_arrows: vertical, ..Default::default() };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, arrows));
    }
}

/// The line between two panels. `extent` is the size it changes, for screen readers: `bounds` may
/// be only the part of the line that is seen.
pub fn panel_host_sash(ui: &mut Ui, id: Id, bounds: Rect, name: &str, horizontal: bool, extent: f32) -> Response {
    let t = Tokens::get();
    let response = ui.interact(bounds, id, Sense::click_and_drag());
    keep_arrows(ui, &response, bounds.height() >= bounds.width(), bounds.width() >= bounds.height());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Unknown, ui.is_enabled(), name));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(Role::Splitter);
        node.set_orientation(orientation(horizontal));
        node.set_numeric_value(extent.into());
    });
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter().rect_filled(bounds.intersect(ui.clip_rect()), t.radius_sm, t.form_primary);
    }
    let cursor = if horizontal { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal };
    response.on_hover_cursor(cursor).backing_on_hover_text(name)
}

/// The track of a scroll bar and the part of it that is the bar, along one direction.
struct Track {
    start: f32,
    /// How far the bar can go, and how long it is.
    travel: f32,
    bar: f32,
    /// How far the content can go.
    most: f32,
}

impl Track {
    fn new(start: f32, length: f32, visible: f32, total: f32) -> Option<Self> {
        let most = (total - visible).max(0.0);
        if length <= 0.0 || most <= 0.0 {
            return None;
        }
        let bar = (length * visible / total).max(Tokens::get().control_height).min(length);
        Some(Self { start, travel: length - bar, bar, most })
    }

    /// Where the bar starts for a content at `offset`.
    fn at(&self, offset: f32) -> f32 {
        self.start + self.travel * offset.clamp(0.0, self.most) / self.most
    }

    /// The offset with the pointer at `pointer`, that holds the bar at `held` from its start.
    fn offset(&self, pointer: f32, held: f32) -> Option<f32> {
        (self.travel > 0.0).then(|| ((pointer - self.start - held) / self.travel).clamp(0.0, 1.0) * self.most)
    }
}

/// A scroll bar and the offset it is moved to. Only the bar takes the pointer: what is around it
/// is for the 3D view.
#[allow(clippy::too_many_arguments)]
pub fn panel_host_scrollbar(
    ui: &mut Ui,
    id: Id,
    bounds: Rect,
    horizontal: bool,
    visible: f32,
    total: f32,
    offset: f32,
    name: &str,
) -> (Response, Option<f32>) {
    let t = Tokens::get();
    let response = ui.interact(bounds, id, Sense::click_and_drag());
    keep_arrows(ui, &response, horizontal, !horizontal);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::SpinButton, ui.is_enabled(), name));
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(Role::ScrollBar);
        node.set_orientation(orientation(horizontal));
        node.set_numeric_value(offset.into());
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value((total - visible).max(0.0).into());
    });
    let (start, length) = if horizontal { (bounds.left(), bounds.width()) } else { (bounds.top(), bounds.height()) };
    let Some(track) = Track::new(start, length, visible, total) else { return (response, None) };

    let from = track.at(offset);
    let bar = if horizontal {
        Rect::from_min_max(pos2(from, bounds.top()), pos2(from + track.bar, bounds.bottom()))
    } else {
        Rect::from_min_max(pos2(bounds.left(), from), pos2(bounds.right(), from + track.bar))
    };
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(bounds));
    let lit = response.dragged() || response.hovered();
    painter.rect_filled(bounds, t.radius_sm, t.panel_header);
    painter.rect_filled(bar, t.radius_sm, if lit { t.form_primary } else { t.form_dim });

    let mut next = None;
    let held = id.with("held_at");
    if let Some(pointer) = response.interact_pointer_pos().map(|at| if horizontal { at.x } else { at.y }) {
        if response.drag_started() {
            ui.data_mut(|data| data.insert_temp(held, (pointer - from).clamp(0.0, track.bar)));
        }
        if response.dragged() || response.clicked() {
            // A click takes the middle of the bar there.
            let held = ui.data(|data| data.get_temp::<f32>(held)).unwrap_or(track.bar / 2.0);
            next = track.offset(pointer, held);
        }
    }
    if response.drag_stopped() {
        ui.data_mut(|data| data.remove::<f32>(held));
    }
    if response.has_focus() {
        painter.rect_stroke(bounds.shrink(t.space_2), t.radius_sm, t.control_border_stroke(t.form_primary), StrokeKind::Inside);
        let (back, on) = if horizontal { (Key::ArrowLeft, Key::ArrowRight) } else { (Key::ArrowUp, Key::ArrowDown) };
        for (key, step) in [(back, -t.control_height), (on, t.control_height)] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                next = Some((next.unwrap_or(offset) + step).clamp(0.0, track.most));
            }
        }
    }
    (response.backing_on_hover_text(name), next)
}
