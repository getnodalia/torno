// SPDX-License-Identifier: MIT OR Apache-2.0
//! Interactive horizontal history strip supporting scrollable chips, nested trays,
//! rollback marker dragging, step reordering, and viewport culling.

use std::fmt::Debug;
use std::hash::Hash;
use std::sync::Arc;

use egui::epaint::Shape;
use egui::layers::ShapeIdx;
use egui::{Color32, CursorIcon, Id, Modifiers, Painter, Pos2, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use torno_theme::TabAccent;
use torno_ui_kit::{BackingTooltipExt as _, StatusTip};

use super::{
    HISTORY_CHIP, HISTORY_CHIP_TOP, HISTORY_TRAY_PAD, HistoryChip, HistoryStyle, history_drop_bar, history_knob, history_marker, history_tray,
};
use crate::ink::Ink;

const GAP: f32 = 4.0;
const MARKER_WIDTH: f32 = 12.0;
const MARKER_ROOM: f32 = MARKER_WIDTH + GAP;
const GRAB_PAD: f32 = 3.0;

/// Registry handle prefixes for the marker and step chips.
#[derive(Clone, Copy, Debug)]
pub struct Handles<'a> {
    pub marker: &'a str,
    pub step: &'a str,
}

/// Configuration for one frame of the horizontal history [`strip`].
#[derive(Clone, Copy, Debug)]
pub struct Bar<'a> {
    pub marker_tip: &'a str,
    pub accent: TabAccent,
    pub drag_accent: TabAccent,
    pub marker: usize,
    pub steps: usize,
    pub reorder: bool,
    pub handles: Handles<'a>,
}

/// Per-step visual flags in the history strip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepState {
    pub selected: bool,
    pub highlighted: bool,
    pub rolled_back: bool,
    pub suppressed: bool,
}

/// Descriptor for a single feature step rendered via [`Strip::step`].
pub struct Step<'a> {
    pub id: u64,
    pub slot: usize,
    pub label: &'a str,
    pub icon: &'a str,
    pub icon_accent: Option<&'a str>,
    pub state: StepState,
    pub error: bool,
    pub warning: bool,
    pub ink: Option<Color32>,
    pub tip: &'a dyn Fn() -> StatusTip,
    pub handle: Option<&'a Arc<str>>,
}

/// User interaction emitted by the horizontal history strip.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Seek { slot: usize, before: bool },
    Select { step: u64, modifiers: Modifiers },
    Edit(u64),
    Menu { step: u64, at: Pos2 },
    Reorder { step: u64, slot: usize, before: bool },
}

/// Host callback feeding entries and optional trailing controls into [`strip`].
pub trait Contents {
    fn entries(&mut self, strip: &mut Strip<'_, '_>);
    fn trailing(&mut self, _ui: &mut Ui, _painter: &Painter, end: f32, _bar: Rect) -> f32 {
        end
    }
}

/// Frame output produced by [`strip`].
#[derive(Debug, Default)]
pub struct StripOut {
    pub actions: Vec<Action>,
    pub hovered: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Marker,
    Step(u64),
}

struct Tray {
    left: f32,
    under: ShapeIdx,
    depth: usize,
}

struct SlotTrack {
    lefts: Vec<f32>,
    end: f32,
    marker_slot: usize,
    marker_rect: Option<Rect>,
}

impl SlotTrack {
    fn new(start: f32, marker_slot: usize) -> Self {
        Self { lefts: Vec::new(), end: start, marker_slot, marker_rect: None }
    }

    fn left(&self, slot: usize) -> f32 {
        self.lefts.get(slot).copied().unwrap_or(self.end)
    }

    fn nearest(&self, x: f32) -> usize {
        (0..=self.lefts.len())
            .min_by(|&a, &b| {
                let da = (self.left(a) - GAP / 2.0 - x).abs();
                let db = (self.left(b) - GAP / 2.0 - x).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0)
    }

    fn before_marker(&self, slot: usize, x: f32) -> bool {
        if slot < self.marker_slot {
            true
        } else if slot > self.marker_slot {
            false
        } else {
            self.marker_rect.is_none_or(|rect| x < rect.center().x)
        }
    }

    fn drop_x(&self, x: f32) -> f32 {
        let slot = self.nearest(x);
        if slot == self.marker_slot
            && let Some(marker) = self.marker_rect
        {
            if self.before_marker(slot, x) { marker.left() - GAP / 2.0 } else { marker.right() + GAP / 2.0 }
        } else {
            self.left(slot) - GAP / 2.0
        }
    }
}

/// Active builder context passed to [`Contents::entries`].
pub struct Strip<'u, 'b> {
    ui: &'u mut Ui,
    painter: Painter,
    bar: &'b Bar<'b>,
    bar_rect: Rect,
    x: f32,
    slots: SlotTrack,
    trays: Vec<Tray>,
    drag: Option<Drag>,
    actions: Vec<Action>,
    hovered: Option<u64>,
    edit: Option<u64>,
    quiet: Option<(Option<Id>, bool)>,
}

#[cfg(test)]
thread_local! {
    static QUIET_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn marker_rect_at(bar_rect: Rect, x: f32) -> Rect {
    Rect::from_min_max(pos2(x, bar_rect.top() + HISTORY_CHIP_TOP), pos2(x + MARKER_WIDTH, bar_rect.bottom()))
}

impl<'u, 'b> Strip<'u, 'b> {
    fn place_marker(&mut self) {
        if self.slots.marker_rect.is_none() {
            self.slots.marker_rect = Some(marker_rect_at(self.bar_rect, self.x));
            self.x += MARKER_ROOM;
        }
    }

    fn offscreen_state(&mut self) -> (Option<Id>, bool) {
        if let Some(cached) = self.quiet {
            return cached;
        }
        #[cfg(test)]
        QUIET_READS.with(|reads| reads.set(reads.get() + 1));
        let ctx = self.ui.ctx();
        let focused = ctx.memory(|m| m.focused());
        let popup_open = egui::Popup::is_any_open(ctx);
        let state = (focused, popup_open);
        self.quiet = Some(state);
        state
    }

    /// Returns the inner scrollable `Ui` and invalidates the off-screen culling cache.
    pub fn ui(&mut self) -> &mut Ui {
        self.quiet = None;
        self.ui
    }

    /// Returns the painter bound to the strip's clip rectangle.
    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    /// Returns the outer history bar rectangle.
    pub fn rect(&self) -> Rect {
        self.bar_rect
    }

    /// Emits a single feature step chip and handles selection, double-click edit, context menu,
    /// drag-reorder, and viewport culling.
    pub fn step(&mut self, step: &Step<'_>) -> Rect {
        if step.slot == self.bar.marker {
            self.place_marker();
        }
        let rect = Rect::from_min_size(pos2(self.x, self.bar_rect.top() + HISTORY_CHIP_TOP), vec2(HISTORY_CHIP, HISTORY_CHIP));
        self.slots.lefts.push(self.x);
        self.x += HISTORY_CHIP + GAP;

        if let Some(shared) = step.handle {
            torno_ui_registry::publish_shared_handle(shared, rect.center());
        } else {
            torno_ui_registry::publish_handle(&format!("{}{}", self.bar.handles.step, step.label), rect.center());
        }

        let widget_id = self.ui.scope_id().with(("feat", step.id));
        let dragged = self.drag == Some(Drag::Step(step.id));
        if !dragged && !self.ui.clip_rect().intersects(rect) {
            let (focused, popup_open) = self.offscreen_state();
            if focused != Some(widget_id) && !popup_open {
                return rect;
            }
        }
        self.quiet = None;

        let sense = if self.bar.reorder { Sense::click_and_drag() } else { Sense::click() };
        let response = self.ui.interact(rect, widget_id, sense);
        if response.hovered() {
            self.hovered = Some(step.id);
        }

        HistoryChip {
            icon: step.icon,
            name: step.label,
            icon_accent: step.icon_accent,
            selected: step.state.selected,
            hovered: response.hovered() || step.state.highlighted || dragged,
            dim: step.state.rolled_back,
            suppressed: step.state.suppressed,
            error: step.error,
            warning: step.warning,
            reference: false,
            accent: if dragged { self.bar.drag_accent } else { self.bar.accent },
            ink: step.ink,
        }
        .paint(&self.painter, rect, HistoryStyle::Bottom);

        if self.bar.reorder && response.drag_started() {
            self.drag = Some(Drag::Step(step.id));
        }
        if response.clicked() {
            let modifiers = self.ui.input(|i| i.modifiers);
            self.actions.push(Action::Select { step: step.id, modifiers });
        }
        if response.double_clicked() {
            self.edit = Some(step.id);
        }
        if response.secondary_clicked() {
            let at = response.interact_pointer_pos().unwrap_or(rect.center());
            self.actions.push(Action::Menu { step: step.id, at });
        }

        let tip_fn = step.tip;
        response.backing_on_hover_ui(|ui| tip_fn().show(ui));

        rect
    }

    /// Emits a group header chip covering slots `start..end`, opening a tray backdrop when `open`.
    pub fn chip(&mut self, start: usize, end: usize, open: bool, depth: usize, draw: impl FnOnce(&mut Ui, &Painter, Pos2) -> f32) -> Rect {
        self.quiet = None;
        if self.bar.marker == start && start < end {
            self.place_marker();
        }
        if open {
            let under = self.painter.add(Shape::Noop);
            self.trays.push(Tray { left: self.x, under, depth });
            self.x += HISTORY_TRAY_PAD;
        } else {
            let count = end.saturating_sub(start);
            self.slots.lefts.resize(self.slots.lefts.len() + count, self.x);
        }

        let at = pos2(self.x, self.bar_rect.top() + HISTORY_CHIP_TOP);
        let width = draw(self.ui, &self.painter, at);
        self.x += width + GAP;

        if !open && (start + 1..end).contains(&self.bar.marker) {
            self.place_marker();
        }

        Rect::from_min_size(at, vec2(width, HISTORY_CHIP))
    }

    /// Closes the innermost open group tray and paints its backdrop behind its chips.
    pub fn end_tray(&mut self) {
        let Some(tray) = self.trays.pop() else {
            return;
        };
        let right = self.x - GAP + HISTORY_TRAY_PAD;
        self.painter.set(tray.under, history_tray(tray.left, right, self.bar_rect.top() + HISTORY_CHIP_TOP, tray.depth, self.bar.accent));
        self.x = right + GAP;
    }

    /// Runs caller-provided inline painting/layout advancing the strip's horizontal cursor.
    pub fn inline(&mut self, draw: impl FnOnce(&mut Ui, &Painter, f32, Rect) -> f32) {
        self.quiet = None;
        self.x = draw(self.ui, &self.painter, self.x, self.bar_rect);
    }
}

/// Renders the scrollable horizontal history strip inside `rect` (within `bar_rect`) and returns
/// all user actions and hover state for the frame.
pub fn strip(ui: &mut Ui, bar: &Bar<'_>, bar_rect: Rect, rect: Rect, scroll: impl Hash + Debug, contents: &mut dyn Contents) -> StripOut {
    let mut scope = ui.new_child(UiBuilder::new().max_rect(rect));
    scope.style_mut().always_scroll_the_only_direction = true;

    let seen_key = scope.scope_id().with("history_end_seen");
    let mut area = ScrollArea::horizontal().id_salt(scroll).auto_shrink([false, false]);
    // Readings that appear beside the strip take room from its right: a strip that showed its end
    // still does, so the marker and the last steps stay in reach.
    if let Some((width, offset)) = scope.data(|d| d.get_temp::<(f32, f32)>(seen_key))
        && rect.width() < width - 0.5
    {
        area = area.horizontal_scroll_offset(offset + width - rect.width());
    }

    let out = area.show(&mut scope, |ui| {
        let drag_key = ui.scope_id().with("history_drag");
        let initial_drag: Option<Drag> = ui.data(|d| d.get_temp(drag_key));

        let painter = ui.painter().clone();
        let base_line_slot = painter.add(Shape::Noop);
        let active_line_slot = painter.add(Shape::Noop);

        let start = ui.max_rect().left();
        let mut ctx = Strip {
            ui,
            painter,
            bar,
            bar_rect,
            x: start,
            slots: SlotTrack::new(start, bar.marker),
            trays: Vec::new(),
            drag: initial_drag,
            actions: Vec::new(),
            hovered: None,
            edit: None,
            quiet: None,
        };

        contents.entries(&mut ctx);
        while !ctx.trays.is_empty() {
            ctx.end_tray();
        }

        let end = ctx.x;
        ctx.slots.end = end;
        if bar.marker >= bar.steps && ctx.slots.marker_rect.is_none() {
            ctx.slots.marker_rect = Some(marker_rect_at(bar_rect, end));
        }

        let Strip { ui, painter, slots, mut drag, mut actions, hovered, edit, .. } = ctx;

        let drawn_end = contents.trailing(ui, &painter, end, bar_rect);
        let reach = if bar.marker >= bar.steps
            && let Some(marker) = slots.marker_rect
        {
            drawn_end.max(marker.right() + GRAB_PAD)
        } else {
            drawn_end
        };
        ui.allocate_exact_size(vec2((reach - start).max(0.0), bar_rect.height()), Sense::hover());

        if let Some(marker) = slots.marker_rect {
            let line_y = history_knob(marker, false).y;
            let border_color = Ink::get().control_border;
            painter.set(
                base_line_slot,
                Shape::line_segment([pos2(start, line_y), pos2(end.max(marker.right()), line_y)], Stroke::new(2.0, border_color)),
            );
            painter.set(
                active_line_slot,
                Shape::line_segment([pos2(start, line_y), pos2(marker.center().x, line_y)], Stroke::new(2.0, bar.accent.color)),
            );

            torno_ui_registry::publish_rect(bar.handles.marker, marker);
            let grab = ui.interact(marker.expand2(vec2(GRAB_PAD, 0.0)), ui.scope_id().with("history_marker"), Sense::drag());
            if grab.drag_started() {
                drag = Some(Drag::Marker);
            }
            if grab.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            history_marker(&painter, marker, false, bar.accent);
            grab.backing_on_hover_text(bar.marker_tip);
        }

        if let Some(active_drag) = drag {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            let (hover_pos, released) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.any_released()));
            if let Some(pointer) = hover_pos {
                let slot = slots.nearest(pointer.x);
                let before = slots.before_marker(slot, pointer.x);
                if released {
                    match active_drag {
                        Drag::Marker => actions.push(Action::Seek { slot, before }),
                        Drag::Step(step) => actions.push(Action::Reorder { step, slot, before }),
                    }
                } else if !(active_drag == Drag::Marker && slot == bar.marker) {
                    let drop_x = slots.drop_x(pointer.x).max(start + 2.0);
                    let drop_rect = Rect::from_min_max(
                        pos2(drop_x, bar_rect.top() + HISTORY_CHIP_TOP),
                        pos2(drop_x, bar_rect.top() + HISTORY_CHIP_TOP + HISTORY_CHIP),
                    );
                    let color = if active_drag == Drag::Marker { bar.accent.color } else { bar.drag_accent.color };
                    history_drop_bar(&painter, drop_rect, false, color);
                }
            }
            if released {
                drag = None;
            }
        }

        if let Some(step) = edit {
            actions.push(Action::Edit(step));
        }

        match drag {
            Some(active) => {
                ui.data_mut(|d| d.insert_temp(drag_key, active));
            }
            None => ui.data_mut(|d| d.remove::<Drag>(drag_key)),
        }

        StripOut { actions, hovered }
    });
    let (shown, offset) = (out.inner_rect.width(), out.state.clamped_offset().x);
    if out.content_size.x > shown && offset + shown >= out.content_size.x - 1.0 {
        ui.data_mut(|d| d.insert_temp(seen_key, (rect.width(), offset)));
    } else {
        ui.data_mut(|d| d.remove::<(f32, f32)>(seen_key));
    }
    out.inner
}

#[cfg(test)]
#[path = "history_bar_tests.rs"]
mod tests;
