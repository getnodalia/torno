// SPDX-License-Identifier: MIT OR Apache-2.0
//! The History bar, read as a slider: the design's steps stand in a line over a rail, the marker is
//! the rail's knob, and the rail is lit up to it, so how much of the history is built shows at a
//! glance.
//!
//! The app describes its steps ([`Step`]) and draws its own chips between them ([`Contents`]); the
//! bar answers with [`Action`]s and keeps nothing but what is being dragged. Slot `k` is the place
//! before the `k`-th step shown and the last slot is the end: the marker is in one, and a drop
//! lands in one, on one side of the marker.

use super::{HISTORY_CHIP, HISTORY_CHIP_TOP, HISTORY_TRAY_PAD, HistoryChip, HistoryStyle};
use crate::ink::Ink;
use egui::{Painter, Pos2, Rect, Sense, Shape, Stroke, UiBuilder, pos2, vec2};
use torno_theme::TabAccent;
use torno_ui_kit::BackingTooltipExt as _;

/// The gap between two chips; a drop's mark stands in its middle.
const GAP: f32 = 4.0;
/// The marker's width, and the room it takes among the chips.
const MARKER: f32 = 12.0;
const MARKER_ROOM: f32 = MARKER + GAP;
/// How far to either side of the marker it can still be grabbed.
const GRAB: f32 = 3.0;

/// Where the bar publishes its parts in the widget registry.
#[derive(Clone, Copy, Debug)]
pub struct Handles<'a> {
    pub marker: &'a str,
    /// Each step's chip, as this followed by the step's label.
    pub step: &'a str,
}

/// The bar as the app describes it this frame.
#[derive(Clone, Copy, Debug)]
pub struct Bar<'a> {
    /// The marker's hover text.
    pub marker_tip: &'a str,
    pub accent: TabAccent,
    /// A dragged chip's colour and its drop bar's.
    pub drag_accent: TabAccent,
    /// The marker's slot.
    pub marker: usize,
    /// How many steps the bar shows.
    pub steps: usize,
    /// Steps can be dragged to a new place ([`Action::Reorder`]). Off for a history whose steps
    /// have no order to change: a step then senses clicks only, with no drag and no drop.
    pub reorder: bool,
    pub handles: Handles<'a>,
}

/// One step's chip.
pub struct Step<'a> {
    pub id: u64,
    /// Its slot: its place among the steps the bar shows.
    pub slot: usize,
    pub label: &'a str,
    /// A kit icon name.
    pub icon: &'a str,
    /// The icon's accent, an icon palette name (`None`: the artwork's own colours).
    pub icon_accent: Option<&'a str>,
    pub state: StepState,
    pub error: bool,
    pub warning: bool,
    /// Draw the icon in this one colour instead of its artwork.
    pub ink: Option<egui::Color32>,
    /// The hover text, written only while it shows: its name and type, its error and warning,
    /// then the rest (#8834).
    pub tip: &'a dyn Fn() -> torno_ui_kit::StatusTip,
    /// Its handle's name ([`Handles::step`] followed by the label) when the app keeps it ready,
    /// so a long bar publishes its steps without building their names every frame; `None` builds it.
    pub handle: Option<&'a std::sync::Arc<str>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepState {
    pub selected: bool,
    /// Lit as though hovered (it made what is under the pointer elsewhere).
    pub highlighted: bool,
    /// After the marker: drawn faded.
    pub rolled_back: bool,
    pub suppressed: bool,
}

/// What the user chose on the bar this frame, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// The marker dropped in a slot. `before` distinguishes either side of its current slot.
    Seek { slot: usize, before: bool },
    /// A click on a step, with the modifiers held.
    Select { step: u64, modifiers: egui::Modifiers },
    /// A double click on a step.
    Edit(u64),
    /// A step's menu, opened at `at`; the app shows its own items in its own menu. A host
    /// without a menu system can draw its items with `super::Menu` at `at`.
    Menu { step: u64, at: Pos2 },
    /// A step dropped in `slot`; `before` as for [`Action::Seek`].
    Reorder { step: u64, slot: usize, before: bool },
}

/// What the app draws in the strip.
pub trait Contents {
    /// Lays out the strip's entries in order: steps, the app's own chips and trays.
    fn entries(&mut self, strip: &mut Strip<'_, '_>);

    /// Draws what follows the steps and the marker at the end, from `end`; returns where it ends.
    fn trailing(&mut self, _ui: &mut egui::Ui, _painter: &Painter, end: f32, _bar: Rect) -> f32 {
        end
    }
}

/// The strip drawn: what was chosen, and the step under the pointer.
#[derive(Debug, Default)]
pub struct StripOut {
    pub actions: Vec<Action>,
    pub hovered: Option<u64>,
}

/// What the pointer holds.
#[derive(Clone, Debug, PartialEq)]
enum Drag {
    Marker,
    Step(u64),
}

#[cfg(test)]
thread_local! {
    /// How many times steps out of view read the focus and the open popups.
    static QUIET_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A tray being laid out: where it starts, its place under the chips, how deep it is.
struct Tray {
    left: f32,
    under: egui::layers::ShapeIdx,
    depth: usize,
}

/// The strip being laid out, left to right.
pub struct Strip<'u, 'b> {
    ui: &'u mut egui::Ui,
    painter: Painter,
    bar: Bar<'b>,
    /// The whole bar.
    rect: Rect,
    /// Where the next thing goes.
    x: f32,
    slots: Slots,
    trays: Vec<Tray>,
    drag: Option<Drag>,
    hovered: Option<u64>,
    edit: Option<u64>,
    actions: Vec<Action>,
    /// The focused widget and whether a popup is open, read once for a run of steps out of view.
    /// Forgotten by anything that adds a widget, which may move the focus or open a popup.
    quiet: Option<(Option<egui::Id>, bool)>,
}

/// Where the slots and the marker ended up.
struct Slots {
    /// Each slot's left edge, one per step (a folded chip repeats its own for each it holds).
    lefts: Vec<f32>,
    marker_slot: usize,
    marker: Option<Rect>,
    /// Where the steps end.
    end: f32,
}

impl Slots {
    fn left(&self, slot: usize) -> f32 {
        self.lefts.get(slot).copied().unwrap_or(self.end)
    }

    /// The slot nearest to `x`, by the gap before each step.
    fn nearest(&self, x: f32) -> usize {
        let away = |slot: usize| (self.left(slot) - GAP / 2.0 - x).abs();
        (0..=self.lefts.len()).min_by(|a, b| away(*a).total_cmp(&away(*b))).unwrap_or(0)
    }

    /// Whether what lands in `slot` with the pointer at `x` is before the marker, so stays built.
    /// In the marker's own slot the side of the marker decides.
    fn before_marker(&self, slot: usize, x: f32) -> bool {
        match slot.cmp(&self.marker_slot) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Equal => self.marker.is_none_or(|marker| x < marker.center().x),
            std::cmp::Ordering::Greater => false,
        }
    }

    /// Where the mark of a drop at `x` goes.
    fn drop_x(&self, x: f32) -> f32 {
        let slot = self.nearest(x);
        match self.marker.filter(|_| slot == self.marker_slot) {
            Some(marker) if self.before_marker(slot, x) => marker.left() - GAP / 2.0,
            Some(marker) => marker.right() + GAP / 2.0,
            None => self.left(slot) - GAP / 2.0,
        }
    }
}

/// Draws the steps in `rect`, scrolled sideways (`scroll` keeps its own scroll offset), the bar's
/// rect being `bar_rect`; the drop of a dragged chip or marker is returned when it is released.
pub fn strip(
    ui: &mut egui::Ui,
    bar: &Bar,
    bar_rect: Rect,
    rect: Rect,
    scroll: impl std::hash::Hash + std::fmt::Debug,
    contents: &mut dyn Contents,
) -> StripOut {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        // A plain mouse wheel scrolls the strip sideways too.
        ui.style_mut().always_scroll_the_only_direction = true;
        let area = egui::ScrollArea::horizontal().id_salt(scroll).auto_shrink([false, false]);
        area.show(ui, |ui| lay_out(ui, *bar, bar_rect, contents)).inner
    })
    .inner
}

fn lay_out(ui: &mut egui::Ui, bar: Bar, rect: Rect, contents: &mut dyn Contents) -> StripOut {
    let start = ui.max_rect().left();
    let painter = ui.painter().clone();
    // The rail lies under the chips, and is as long as they turn out to be.
    let (rail, built) = (painter.add(Shape::Noop), painter.add(Shape::Noop));
    let held = ui.scope_id().with("history_drag");
    let drag = ui.data(|d| d.get_temp::<Drag>(held));
    let slots = Slots { lefts: Vec::with_capacity(bar.steps), marker_slot: bar.marker, marker: None, end: start };
    let mut strip = Strip {
        ui,
        painter: painter.clone(),
        bar,
        rect,
        x: start,
        slots,
        trays: Vec::new(),
        drag,
        hovered: None,
        edit: None,
        actions: Vec::new(),
        quiet: None,
    };
    contents.entries(&mut strip);
    let Strip { ui, x: end, mut slots, mut drag, hovered, edit, mut actions, .. } = strip;
    slots.end = end;
    let last = bar.marker >= bar.steps;
    if last && slots.marker.is_none() {
        slots.marker = Some(marker_at(rect, end));
    }
    if let Some(marker) = slots.marker {
        let y = super::history_knob(marker, false).y;
        let stop = end.max(marker.right());
        painter.set(rail, Shape::line_segment([pos2(start, y), pos2(stop, y)], Stroke::new(2.0, Ink::get().control_border)));
        painter.set(built, Shape::line_segment([pos2(start, y), pos2(marker.center().x, y)], Stroke::new(2.0, bar.accent.color)));
        torno_ui_registry::publish_rect(bar.handles.marker, marker);
        let grab = ui.interact(marker.expand2(vec2(GRAB, 0.0)), ui.scope_id().with("history_marker"), Sense::drag());
        if grab.drag_started() {
            drag = Some(Drag::Marker);
        }
        if grab.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        super::history_marker(&painter, marker, false, bar.accent);
        grab.backing_on_hover_text(bar.marker_tip);
    }
    let drawn = contents.trailing(ui, &painter, end, rect);
    // Scrolled to its end, the strip shows the marker there whole, with the room to grab it.
    let reach = slots.marker.filter(|_| last).map_or(drawn, |marker| drawn.max(marker.right() + GRAB));
    ui.allocate_exact_size(vec2((reach - start).max(0.0), rect.height()), Sense::hover());

    let (pointer, released) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.any_released()));
    if let Some(what) = &drag {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        // The marker over its own slot needs no mark: it is there to be seen.
        let stays = |x: f32| *what == Drag::Marker && slots.nearest(x) == bar.marker;
        if let Some(p) = pointer.filter(|p| !stays(p.x)) {
            let x = slots.drop_x(p.x).max(start + 2.0);
            let color = if *what == Drag::Marker { bar.accent.color } else { bar.drag_accent.color };
            let at = Rect::from_min_max(pos2(x, rect.top() + HISTORY_CHIP_TOP), pos2(x, rect.top() + HISTORY_CHIP_TOP + HISTORY_CHIP));
            super::history_drop_bar(&painter, at, false, color);
        }
    }
    // A release ends the drag wherever it is; only one over the window drops anything.
    if released && let (Some(what), Some(p)) = (drag.take(), pointer) {
        let slot = slots.nearest(p.x);
        let before = slots.before_marker(slot, p.x);
        actions.push(match what {
            Drag::Marker => Action::Seek { slot, before },
            Drag::Step(step) => Action::Reorder { step, slot, before },
        });
    }
    ui.data_mut(|d| match drag {
        Some(what) => {
            d.insert_temp(held, what);
        }
        None => d.remove::<Drag>(held),
    });
    actions.extend(edit.map(Action::Edit));
    StripOut { actions, hovered }
}

/// The marker's rect at `x`: from the top of the chips to the bar's end, where its knob is.
fn marker_at(rect: Rect, x: f32) -> Rect {
    Rect::from_min_max(pos2(x, rect.top() + HISTORY_CHIP_TOP), pos2(x + MARKER, rect.bottom()))
}

impl Strip<'_, '_> {
    /// The strip's ui, for what the app draws itself.
    pub fn ui(&mut self) -> &mut egui::Ui {
        self.quiet = None;
        self.ui
    }

    pub fn painter(&self) -> &Painter {
        &self.painter
    }

    /// The whole bar's rect.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Where the next chip's top left goes.
    fn next(&self) -> Pos2 {
        pos2(self.x, self.rect.top() + HISTORY_CHIP_TOP)
    }

    /// Puts the marker here, once.
    fn place_marker(&mut self) {
        if self.slots.marker.is_none() {
            self.slots.marker = Some(marker_at(self.rect, self.x));
            self.x += MARKER_ROOM;
        }
    }

    /// Whether a step out of view must be kept all the same: it has the focus, or a popup (which
    /// may be its menu) is open.
    fn kept(&mut self, step: u64) -> bool {
        let ui = &*self.ui;
        let (focused, popup) = *self.quiet.get_or_insert_with(|| {
            #[cfg(test)]
            QUIET_READS.with(|reads| reads.set(reads.get() + 1));
            (ui.memory(|m| m.focused()), egui::Popup::is_any_open(ui.ctx()))
        });
        popup || focused.is_some_and(|focused| focused == ui.scope_id().with(("feat", step)))
    }

    /// Draws a step's chip and returns its rect. One scrolled out of view only takes its place,
    /// unless it is dragged, focused or has its menu open.
    pub fn step(&mut self, step: &Step) -> Rect {
        if step.slot == self.bar.marker {
            self.place_marker();
        }
        let rect = Rect::from_min_size(self.next(), vec2(HISTORY_CHIP, HISTORY_CHIP));
        self.slots.lefts.push(self.x);
        self.x += HISTORY_CHIP + GAP;
        match step.handle {
            Some(name) => torno_ui_registry::publish_shared_handle(name, rect.center()),
            None => torno_ui_registry::publish_handle(&format!("{}{}", self.bar.handles.step, step.label), rect.center()),
        }
        let dragged = self.drag == Some(Drag::Step(step.id));
        if !dragged && !self.ui.clip_rect().intersects(rect) && !self.kept(step.id) {
            return rect;
        }
        self.quiet = None;
        let sense = if self.bar.reorder { Sense::click_and_drag() } else { Sense::click() };
        let response = self.ui.interact(rect, self.ui.scope_id().with(("feat", step.id)), sense);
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
            ink: step.ink,
            accent: if dragged { self.bar.drag_accent } else { self.bar.accent },
        }
        .paint(&self.painter, rect, HistoryStyle::Bottom);
        let response = response.backing_on_hover_ui(|ui| (step.tip)().show(ui));
        if self.bar.reorder && response.drag_started() {
            self.drag = Some(Drag::Step(step.id));
        }
        if response.clicked() {
            self.actions.push(Action::Select { step: step.id, modifiers: self.ui.input(|i| i.modifiers) });
        }
        if response.double_clicked() {
            self.edit = Some(step.id);
        }
        if response.secondary_clicked() {
            self.actions.push(Action::Menu { step: step.id, at: response.interact_pointer_pos().unwrap_or(rect.center()) });
        }
        rect
    }

    /// A chip of the app's own for the steps in slots `start..end` (a folded run or folder), drawn
    /// by `draw` with its top left at the given point, returning its width. The marker goes before
    /// it at its first slot, and after it when it is inside a folded one; a drop on a folded chip
    /// lands before it. An `open` one starts a tray `depth` deep, ended by [`Strip::end_tray`].
    /// Returns its rect.
    pub fn chip(&mut self, start: usize, end: usize, open: bool, depth: usize, draw: impl FnOnce(&mut egui::Ui, &Painter, Pos2) -> f32) -> Rect {
        self.quiet = None;
        let marker = self.bar.marker;
        if marker == start && start < end {
            self.place_marker();
        }
        if open {
            self.trays.push(Tray { left: self.x, under: self.painter.add(Shape::Noop), depth });
            self.x += HISTORY_TRAY_PAD;
        } else {
            self.slots.lefts.extend(std::iter::repeat_n(self.x, end.saturating_sub(start)));
        }
        let at = self.next();
        let width = draw(self.ui, &self.painter, at);
        self.x += width + GAP;
        if !open && (start + 1..end).contains(&marker) {
            self.place_marker();
        }
        Rect::from_min_size(at, vec2(width, HISTORY_CHIP))
    }

    /// Ends the innermost open tray here.
    pub fn end_tray(&mut self) {
        let Some(tray) = self.trays.pop() else { return };
        let right = self.x - GAP + HISTORY_TRAY_PAD;
        self.painter.set(tray.under, super::history_tray(tray.left, right, self.next().y, tray.depth, self.bar.accent));
        self.x = right + GAP;
    }

    /// Something of the app's own that takes no slot, drawn by `draw` from x in the bar's rect,
    /// returning where it ends.
    pub fn inline(&mut self, draw: impl FnOnce(&mut egui::Ui, &Painter, f32, Rect) -> f32) {
        self.quiet = None;
        self.x = draw(self.ui, &self.painter, self.x, self.rect);
    }
}

#[cfg(test)]
#[path = "history_bar_tests.rs"]
mod tests;
