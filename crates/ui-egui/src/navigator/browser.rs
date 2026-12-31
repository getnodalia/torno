// SPDX-License-Identifier: MIT OR Apache-2.0
//! Virtualizable hierarchical browser panel: selection, keyboard navigation, slow-click & inline
//! rename, drag-and-drop reordering/reparenting, eye-drag batch visibility, search filtering,
//! and context menus.

use std::any::Any;
use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::sync::Arc;

use egui::scroll_area::ScrollSource;
use egui::text::{CCursor, CCursorRange};
use egui::{Align, CursorIcon, DragAndDrop, FontId, Id, Key, Pos2, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use torno_ui_kit::BackingTooltipExt as _;
use torno_ui_kit::menu::{Item, Menu, MenuItem};
use torno_ui_kit::{disclosure, inline_name, paint_text, panel_header_hover, quiet_icon_button_at, search_field, type_face};
use torno_ui_text::tr;

use super::tree::{Row, RowResp, eye_drag_id, tree_row, tree_row_rect};
use crate::ink::Ink;

const SLOW_RENAME_WINDOW: f64 = 3.0;
const BEFORE_ZONE_FRACTION: f32 = 0.3;

/// Opaque stable identifier for a node in a [`Browser`].
pub type NodeId = u64;

/// Whether a browser row can participate in selection, grouped by selection class.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Selectable {
    #[default]
    No,
    Yes(u32),
}

/// How a browser row handles rename gestures (slow click, `F2`, or [`BrowserState::request_rename`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rename {
    #[default]
    Never,
    Inline,
    Host,
}

/// Which drop zones a node exposes during drag-and-drop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drops {
    pub before: bool,
    pub into: bool,
}

/// Context menu mode for a browser node.
#[derive(Clone, Copy, Default)]
pub enum NodeMenu<'a> {
    #[default]
    None,
    Host,
    Items(&'a dyn Fn() -> Vec<Item>),
}

/// Complete description of a single node submitted to [`Rows::row`].
#[derive(Default)]
pub struct Node<'a> {
    pub id: NodeId,
    pub key: &'a str,
    pub row: Row<'a>,
    pub name: Option<&'a str>,
    pub select: Selectable,
    pub rename: Rename,
    pub drag: Option<u32>,
    pub drops: Drops,
    pub menu: NodeMenu<'a>,
    pub click_folds: bool,
    pub accept: Option<&'a dyn Fn(&Dragged, Zone) -> bool>,
}

/// Visual layout style for a [`Browser`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub compact: bool,
    pub eye_left: bool,
}

/// Optional header band rendered above a [`Browser`]'s rows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Header<'a> {
    pub title: &'a str,
    pub count: &'a str,
    pub collapsible: bool,
    pub search: Option<&'a str>,
}

/// How a selection event modifies the host's selection set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    Only,
    Toggle,
    Range(Vec<NodeId>),
    RangeAdd(Vec<NodeId>),
}

/// Target region of a drag-and-drop operation relative to a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Before,
    Into,
}

/// Lifecycle boundary for an eye-drag visibility gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Begin,
    End,
}

/// User interaction events emitted by [`Browser`].
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Select { id: NodeId, how: How },
    Click(NodeId),
    Open(NodeId),
    Fold { id: NodeId, open: bool },
    Eye { id: NodeId, visible: bool },
    EyeGesture(Gesture),
    Activate(NodeId),
    Rename { id: NodeId, text: String },
    Move { ids: Vec<NodeId>, target: NodeId, zone: Zone, source: Source, data: Option<Payload> },
    Action { id: NodeId, action: String, params: Option<serde_json::Value> },
    NameAction(NodeId),
    Menu { id: NodeId, at: Pos2 },
    Revealed(NodeId),
    RenameRequested(NodeId),
}

/// Origin scope and presentation identity for a [`Browser`] drag or gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Source {
    pub scope: u64,
    pub presentation: u64,
}

/// Type-erased, identity-comparable drag payload attached via [`Rows::drag_with`].
#[derive(Clone)]
pub struct Payload(Arc<dyn Any + Send + Sync>);

impl Payload {
    /// Wraps an arbitrary host value in a drag payload.
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }

    /// Downcasts the stored payload if its runtime type matches `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl PartialEq for Payload {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Payload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Payload(..)")
    }
}

/// Active drag payload published via egui's `DragAndDrop`.
#[derive(Clone, Debug, PartialEq)]
pub struct Dragged {
    pub source: Source,
    pub class: u32,
    pub ids: Vec<NodeId>,
    pub data: Option<Payload>,
}

/// Panel-wide drop acceptance predicate.
pub type Accept<'a> = &'a dyn Fn(&Dragged, NodeId, Zone) -> bool;

/// Geometry snapshot recorded for each visible row drawn during a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub id: NodeId,
    pub key: String,
    pub label: String,
    pub rect: Rect,
    pub fold: Option<Rect>,
    pub open: Option<bool>,
}

/// Frame summary returned by [`Browser::show`].
#[derive(Debug, Default)]
pub struct Output {
    pub events: Vec<Event>,
    pub hovered: Option<NodeId>,
    pub drawn: Vec<Drawn>,
    pub pointer_owned: bool,
    pub content_height: f32,
}

/// Per-row geometry, state, and optional routed events returned by [`Rows::row`].
#[derive(Clone, Debug, Default)]
pub struct RowOut {
    pub rect: Option<Rect>,
    pub label_rect: Option<Rect>,
    pub widget: Option<Id>,
    pub hovered: bool,
    pub clicked: bool,
    pub double: bool,
    pub secondary: Option<Pos2>,
    pub drag_started: bool,
    pub drop_zone: Option<Zone>,
    pub fold_at: Option<Pos2>,
    pub eye_at: Option<Pos2>,
    pub eye_rect: Option<Rect>,
    pub radio_at: Option<Pos2>,
    pub response: Option<Response>,
    pub on_control: bool,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug)]
struct KeyRow {
    id: NodeId,
    select: Selectable,
    fold: Option<bool>,
    rename: Rename,
    name: String,
}

#[derive(Clone, Debug)]
struct InlineEditor {
    id: NodeId,
    text: String,
    focused: bool,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct PendingRename {
    row: NodeId,
    due: f64,
    made: f64,
}

/// Persistent UI state for one [`Browser`] presentation.
#[derive(Debug, Default)]
pub struct BrowserState {
    anchor: Option<NodeId>,
    cursor: Option<NodeId>,
    order: Vec<(NodeId, u32)>,
    previous: Vec<(NodeId, u32)>,
    keys: Vec<KeyRow>,
    held: Vec<Event>,
    editor: Option<InlineEditor>,
    pending: Option<PendingRename>,
    last_click: Option<(NodeId, f64, bool)>,
    rename_request: Option<NodeId>,
    reveal: Option<NodeId>,
    scroll_to: Option<NodeId>,
    query: String,
    search_open: bool,
    shown: Option<HashSet<NodeId>>,
    collapsed: bool,
    focused: bool,
    eye_gesture: bool,
    drag_widget: Option<Id>,
    claims: (u64, HashSet<NodeId>),
}

impl BrowserState {
    /// Opens the inline rename editor for `id` initialized to `text`.
    pub fn start_rename(&mut self, id: NodeId, text: &str) {
        self.pending = None;
        self.editor = Some(InlineEditor { id, text: text.to_owned(), focused: false, error: None });
    }

    /// Reopens the inline rename editor with an error tooltip message.
    pub fn refuse_rename(&mut self, id: NodeId, text: &str, message: &str) {
        self.pending = None;
        self.editor = Some(InlineEditor { id, text: text.to_owned(), focused: false, error: Some(message.to_owned()) });
    }

    /// Queues a rename trigger for `id` on the next frame (inline or host, per the node's `Rename`).
    pub fn request_rename(&mut self, id: NodeId) {
        self.rename_request = Some(id);
    }

    /// Cancels any active or pending rename state.
    pub fn cancel_rename(&mut self) {
        self.editor = None;
        self.pending = None;
        self.rename_request = None;
    }

    /// Returns the node currently open in the inline rename editor, if any.
    pub fn renaming(&self) -> Option<NodeId> {
        self.editor.as_ref().map(|e| e.id)
    }

    /// Requests scrolling `id` to the vertical center and emitting [`Event::Revealed`].
    pub fn reveal(&mut self, id: NodeId) {
        self.reveal = Some(id);
    }

    /// Returns the current Shift-selection anchor node, if set.
    pub fn anchor(&self) -> Option<NodeId> {
        self.anchor
    }

    /// Sets the active search query string (opening search when non-empty).
    pub fn set_query(&mut self, query: &str) {
        self.query = query.to_owned();
        self.search_open = !self.query.is_empty();
        if !self.search_open {
            self.shown = None;
        }
    }

    /// Returns the current search query string.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Whether the collapsible browser header is currently folded shut.
    pub fn collapsed(&self) -> bool {
        self.collapsed
    }

    /// Sets whether the collapsible browser header is folded shut.
    pub fn set_collapsed(&mut self, collapsed: bool) {
        self.collapsed = collapsed;
    }

    /// Whether this browser presentation currently holds keyboard navigation focus.
    pub fn focused(&self) -> bool {
        self.focused
    }
}

/// Persistent open/closed override sets for collapsible tree nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoldMemory {
    pub collapsed: BTreeSet<String>,
    pub expanded: BTreeSet<String>,
}

impl FoldMemory {
    /// Returns whether `key` is currently open, falling back to `default`.
    pub fn is_open(&self, key: &str, default: bool) -> bool {
        if default { !self.collapsed.contains(key) } else { self.expanded.contains(key) }
    }

    /// Sets `key`'s open state and returns `true` iff it changed relative to `default`.
    pub fn set_open(&mut self, key: &str, default: bool, open: bool) -> bool {
        let was = self.is_open(key, default);
        if open {
            self.collapsed.remove(key);
            self.expanded.insert(key.to_owned());
        } else {
            self.expanded.remove(key);
            self.collapsed.insert(key.to_owned());
        }
        was != open
    }

    /// Flips `key`'s open state and returns the new state.
    pub fn toggle(&mut self, key: &str, default: bool) -> bool {
        let next = !self.is_open(key, default);
        self.set_open(key, default, next);
        next
    }

    /// Applies `open` to every key in `keys`.
    pub fn apply<'k>(&mut self, open: bool, keys: impl IntoIterator<Item = &'k str>) {
        for key in keys {
            self.set_open(key, false, open);
        }
    }
}

/// Reorders `top` by moving every item in `dragged` immediately before `before` (or to the end).
pub fn order_before<T: PartialEq + Clone>(top: &[T], dragged: &[T], before: Option<&T>) -> Vec<T> {
    let mut result: Vec<T> = top.iter().filter(|item| !dragged.contains(item)).cloned().collect();
    let insert_at = before.and_then(|target| result.iter().position(|item| item == target)).unwrap_or(result.len());
    result.splice(insert_at..insert_at, dragged.iter().cloned());
    result
}

/// Clears the active [`Dragged`] payload iff its scope matches `scope`.
pub fn cancel_drag(ctx: &egui::Context, scope: u64) {
    if DragAndDrop::payload::<Dragged>(ctx).is_some_and(|d| d.source.scope == scope) {
        DragAndDrop::clear_payload(ctx);
    }
}

/// Terminates any in-flight gestures belonging to `(state, source)` and returns closing events.
pub fn end_gestures(ctx: &egui::Context, state: &mut BrowserState, source: Source) -> Vec<Event> {
    let mut events = Vec::new();
    if state.eye_gesture {
        ctx.data_mut(|d| {
            d.remove_temp::<bool>(eye_drag_id());
        });
        state.eye_gesture = false;
        events.push(Event::EyeGesture(Gesture::End));
    }
    if DragAndDrop::payload::<Dragged>(ctx).is_some_and(|d| d.source == source) {
        DragAndDrop::clear_payload(ctx);
    }
    if let Some(widget) = state.drag_widget.take()
        && ctx.dragged_id() == Some(widget)
    {
        ctx.stop_dragging();
    }
    state.pending = None;
    state.rename_request = None;
    events
}

fn span_between(order: &[(NodeId, u32)], anchor: NodeId, target: NodeId, class: u32) -> Option<Vec<NodeId>> {
    let rows: Vec<NodeId> = order.iter().filter_map(|&(id, c)| (c == class).then_some(id)).collect();
    let i = rows.iter().position(|&id| id == anchor)?;
    let j = rows.iter().position(|&id| id == target)?;
    let (lo, hi) = if i <= j { (i, j) } else { (j, i) };
    rows.get(lo..=hi).map(<[NodeId]>::to_vec)
}

fn search_shown(entries: &[(NodeId, usize, bool)]) -> HashSet<NodeId> {
    let mut shown = HashSet::new();
    let mut below_depth: Option<usize> = None;
    for &(id, depth, matched) in entries.iter().rev() {
        let keep = matched || below_depth.is_some_and(|child_depth| depth < child_depth);
        if keep {
            shown.insert(id);
            below_depth = Some(depth);
        }
    }
    shown
}

fn event_target_id(event: &Event) -> Option<NodeId> {
    match event {
        Event::Select { id, .. } | Event::Fold { id, .. } | Event::Open(id) | Event::RenameRequested(id) => Some(*id),
        _ => None,
    }
}

fn trigger_rename(state: &mut BrowserState, events: &mut Vec<Event>, id: NodeId, mode: Rename, name: &str) {
    match mode {
        Rename::Never => {}
        Rename::Inline => state.start_rename(id, name),
        Rename::Host => events.push(Event::RenameRequested(id)),
    }
}

fn run_keyboard(ui: &mut Ui, state: &mut BrowserState) -> Vec<Event> {
    if !state.focused || state.editor.is_some() || state.keys.is_empty() {
        return Vec::new();
    }

    let mods = ui.input(|i| i.modifiers);
    let mut events = Vec::new();

    let selectable: Vec<(NodeId, u32)> = state
        .keys
        .iter()
        .filter_map(|row| match row.select {
            Selectable::Yes(class) => Some((row.id, class)),
            Selectable::No => None,
        })
        .collect();

    let mut step_move = |down: bool| {
        if selectable.is_empty() {
            return;
        }
        let last = selectable.len() - 1;
        let current = state.cursor.and_then(|c| selectable.iter().position(|&(id, _)| id == c));
        let next_idx = match (current, down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(i), true) => (i + 1).min(last),
            (Some(i), false) => i.saturating_sub(1),
        };
        let Some(&(id, class)) = selectable.get(next_idx) else {
            return;
        };
        let how = if mods.shift
            && let Some(anchor) = state.anchor
            && let Some(range) = span_between(&selectable, anchor, id, class)
        {
            How::Range(range)
        } else {
            state.anchor = Some(id);
            How::Only
        };
        state.cursor = Some(id);
        state.scroll_to = Some(id);
        events.push(Event::Select { id, how });
    };

    if ui.input_mut(|i| i.consume_key(mods, Key::ArrowDown)) {
        step_move(true);
    } else if ui.input_mut(|i| i.consume_key(mods, Key::ArrowUp)) {
        step_move(false);
    }

    if let Some(cursor_id) = state.cursor
        && let Some(row) = state.keys.iter().find(|r| r.id == cursor_id).cloned()
    {
        if row.fold == Some(true) && ui.input_mut(|i| i.consume_key(mods, Key::ArrowLeft)) {
            events.push(Event::Fold { id: cursor_id, open: false });
        } else if row.fold == Some(false) && ui.input_mut(|i| i.consume_key(mods, Key::ArrowRight)) {
            events.push(Event::Fold { id: cursor_id, open: true });
        } else if ui.input_mut(|i| i.consume_key(mods, Key::Enter)) {
            events.push(Event::Open(cursor_id));
        } else if ui.input_mut(|i| i.consume_key(mods, Key::F2)) {
            trigger_rename(state, &mut events, cursor_id, row.rename, &row.name);
        }
    }

    events
}

fn header_band(ui: &mut Ui, header: Header<'_>, state: &mut BrowserState) {
    let t = Ink::get();
    let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.form_header_height), Sense::hover());
    let mut right = band.right() - t.space_6;

    if let Some(hint) = header.search {
        let button = Rect::from_center_size(pos2(right - t.space_12, band.center().y), vec2(t.space_24, t.space_24));
        let resp = quiet_icon_button_at(ui, button, "ndl:search", hint);
        torno_ui_registry::publish_target("browser:search", button);
        torno_ui_registry::publish_handle("browser:search", button.center());
        if resp.clicked() {
            state.search_open = !state.search_open;
            if !state.search_open {
                state.query.clear();
                state.shown = None;
            }
        }
        right = button.left() - t.space_4;
    }

    if header.collapsible {
        let fold_rect = Rect::from_min_max(band.min, pos2(right.max(band.left()), band.bottom()));
        let mut resp = ui.interact(fold_rect, ui.scope_id().with("sc_browser_header"), Sense::click());
        if resp.hovered() || resp.has_focus() {
            panel_header_hover(ui.painter(), fold_rect);
        }
        let chevron_center = pos2(right - t.form_section_icon_size * 0.5, band.center().y);
        disclosure(ui.painter(), chevron_center, !state.collapsed, t.text_dim);
        right -= t.form_section_icon_size + t.space_6;
        torno_ui_registry::publish_handle("browser:header", fold_rect.center());
        let tip_key = if state.collapsed { "ui.expand" } else { "ui.collapse" };
        resp = resp.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(tr(tip_key));
        if resp.clicked() {
            state.collapsed = !state.collapsed;
        }
    }

    if !header.count.is_empty() {
        let galley = ui.painter().layout_no_wrap(header.count.to_owned(), FontId::proportional(t.font_body), t.text_dim);
        let width = galley.size().x;
        let height = galley.size().y;
        ui.painter().galley(pos2(right - width, band.center().y - height * 0.5), galley, t.text_dim);
        right -= width + t.space_6;
    }

    let title_left = band.left() + t.space_6;
    let title_rect = Rect::from_min_max(pos2(title_left, band.top()), pos2(right.max(title_left), band.bottom()));
    paint_text(ui, title_rect, header.title, type_face::semibold(t.font_heading), t.text, false);
}

#[derive(Default)]
struct FrameCapture {
    events: Vec<Event>,
    hovered: Option<NodeId>,
    drawn: Vec<Drawn>,
    pointer_owned: bool,
    clicked_row: bool,
    drag_start: Option<(NodeId, u32, bool)>,
    drag_override: Option<(Vec<NodeId>, Option<Payload>)>,
    selected: Vec<(NodeId, Option<u32>)>,
    keys: Vec<KeyRow>,
    matches: Vec<(NodeId, usize, bool)>,
}

/// Builder and frame driver for a virtualizable tree browser panel.
pub struct Browser<'s> {
    state: &'s mut BrowserState,
    style: Style,
    source: Source,
    active: bool,
    scroll: bool,
    per_row: bool,
    accept: Option<Accept<'s>>,
    header: Option<Header<'s>>,
    keyboard: bool,
    shrink: bool,
}

impl<'s> Browser<'s> {
    /// Creates a browser presentation bound to `state`, `style`, and document `scope`.
    pub fn new(state: &'s mut BrowserState, style: Style, scope: u64) -> Self {
        Self {
            state,
            style,
            source: Source { scope, presentation: 0 },
            active: true,
            scroll: true,
            per_row: false,
            accept: None,
            header: None,
            keyboard: false,
            shrink: true,
        }
    }

    /// Identifies this presentation within its `scope` (e.g. Browser vs. vertical History).
    pub fn presentation(mut self, presentation: u64) -> Self {
        self.source.presentation = presentation;
        self
    }

    /// Marks whether this presentation is currently active; inactive presentations end gestures and draw nothing.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Enables or disables the built-in vertical [`ScrollArea`].
    pub fn scroll(mut self, scroll: bool) -> Self {
        self.scroll = scroll;
        self
    }

    /// Routes per-row events into [`RowOut::events`] instead of [`Output::events`].
    pub fn events_per_row(mut self, on: bool) -> Self {
        self.per_row = on;
        self
    }

    /// Installs a panel-wide drop acceptance rule.
    pub fn accept(mut self, rules: Accept<'s>) -> Self {
        self.accept = Some(rules);
        self
    }

    /// Attaches an optional collapsible/searchable header band.
    pub fn header(mut self, header: Header<'s>) -> Self {
        self.header = Some(header);
        self
    }

    /// Enables keyboard navigation (`ArrowUp`/`Down`/`Left`/`Right`, `Enter`, `F2`).
    pub fn keyboard(mut self, on: bool) -> Self {
        self.keyboard = on;
        self
    }

    /// Configures vertical auto-shrink on the internal [`ScrollArea`].
    pub fn shrink(mut self, on: bool) -> Self {
        self.shrink = on;
        self
    }

    /// Renders the browser frame and invokes `rows` to submit visible/virtualized nodes.
    pub fn show(self, ui: &mut Ui, rows: impl FnOnce(&mut Rows<'_>)) -> Output {
        if !self.active {
            let events = end_gestures(ui.ctx(), self.state, self.source);
            return Output { events, ..Default::default() };
        }

        let base = ui.scope_id().with("sc_browser");

        if !self.header.is_some_and(|h| h.search.is_some()) {
            self.state.search_open = false;
        }
        if let Some(header) = self.header {
            header_band(ui, header, self.state);
            if self.state.search_open
                && let Some(hint) = header.search
            {
                let _ = search_field(ui, base.with("search"), &mut self.state.query, hint);
            }
            if self.state.collapsed && header.collapsible {
                return Output::default();
            }
        }

        let query_trimmed = self.state.query.trim();
        let active_query = if self.state.search_open && !query_trimmed.is_empty() { Some(query_trimmed.to_lowercase()) } else { None };
        if active_query.is_none() {
            self.state.shown = None;
        }

        if !self.state.order.is_empty() {
            self.state.previous = std::mem::take(&mut self.state.order);
        }

        self.state.held.clear();
        let mut events = Vec::new();
        if self.keyboard {
            let key_events = run_keyboard(ui, self.state);
            if self.per_row {
                self.state.held = key_events;
            } else {
                events.extend(key_events);
            }
        }

        let eye_before = ui.ctx().data(|d| d.get_temp::<bool>(eye_drag_id())).is_some();
        let eye_foreign = eye_before && !self.state.eye_gesture;

        let mut capture = FrameCapture::default();
        let state = self.state;
        let style = self.style;
        let source = self.source;
        let per_row = self.per_row;
        let accept = self.accept;
        let keyboard = self.keyboard;

        let run_body = |body_ui: &mut Ui| {
            body_ui.spacing_mut().item_spacing.y = 0.0;
            let mut collector = Rows {
                ui: body_ui,
                base,
                state,
                style,
                source,
                per_row,
                accept,
                keyboard,
                eye_foreign,
                query: active_query.as_deref(),
                capture: &mut capture,
            };
            rows(&mut collector);
        };

        let (content_height, panel) = if self.scroll {
            let area = ScrollArea::vertical()
                .id_salt(base.with("rows"))
                .min_scrolled_height(0.0)
                .auto_shrink([false, self.shrink])
                .scroll_source(ScrollSource { scroll_bar: true, mouse_wheel: true, ..ScrollSource::NONE })
                .show(ui, run_body);
            (area.content_size.y, area.inner_rect)
        } else {
            let scoped = ui.scope(run_body);
            (scoped.response.rect.height(), scoped.response.rect)
        };

        events.extend(capture.events);

        let primary_down = ui.input(|i| i.pointer.primary_down());
        let eye_after = ui.ctx().data(|d| d.get_temp::<bool>(eye_drag_id())).is_some();
        if eye_after && !eye_before {
            state.eye_gesture = true;
            events.insert(0, Event::EyeGesture(Gesture::Begin));
        }
        if state.eye_gesture && !primary_down {
            ui.ctx().data_mut(|d| {
                d.remove_temp::<bool>(eye_drag_id());
            });
            state.eye_gesture = false;
            events.push(Event::EyeGesture(Gesture::End));
        }
        if !primary_down {
            state.drag_widget = None;
        }

        if let Some((start_id, class, was_selected)) = capture.drag_start {
            let (ids, data) = if let Some(overridden) = capture.drag_override {
                overridden
            } else if was_selected {
                let ids = capture.selected.iter().filter_map(|&(id, drag_class)| (drag_class == Some(class)).then_some(id)).collect();
                (ids, None)
            } else {
                (vec![start_id], None)
            };
            DragAndDrop::set_payload(ui.ctx(), Dragged { source, class, ids, data });
        }

        if active_query.is_some() {
            let next_shown = search_shown(&capture.matches);
            if state.shown.as_ref() != Some(&next_shown) {
                state.shown = Some(next_shown);
                ui.ctx().request_repaint();
            }
        }

        if keyboard {
            state.keys = capture.keys;
        }

        if capture.clicked_row {
            state.focused = true;
        } else {
            let (any_pressed, press_origin) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.press_origin()));
            if any_pressed && !press_origin.is_some_and(|p| panel.contains(p)) {
                state.focused = false;
            }
        }

        Output { events, hovered: capture.hovered, drawn: capture.drawn, pointer_owned: capture.pointer_owned, content_height }
    }
}

/// Active row-emission cursor passed to the [`Browser::show`] callback.
pub struct Rows<'r> {
    ui: &'r mut Ui,
    base: Id,
    state: &'r mut BrowserState,
    style: Style,
    source: Source,
    per_row: bool,
    accept: Option<Accept<'r>>,
    keyboard: bool,
    eye_foreign: bool,
    query: Option<&'r str>,
    capture: &'r mut FrameCapture,
}

impl Rows<'_> {
    /// Returns the trimmed, lowercased search query if search filtering is currently active.
    pub fn searching(&self) -> Option<&str> {
        self.query
    }

    /// Reports whether a default-height row at the current cursor intersects the visible clip rect.
    pub fn next_visible(&self) -> bool {
        let probe = Row { compact: self.style.compact, ..Default::default() };
        self.ui.is_rect_visible(tree_row_rect(self.ui, &probe))
    }

    /// Reserves space for an off-screen row while keeping it in selection order and reveal tracking.
    pub fn skip(&mut self, id: NodeId, select: Selectable) {
        if self.query.is_some() {
            return;
        }
        if let Selectable::Yes(class) = select {
            self.state.order.push((id, class));
        }
        let probe = Row { compact: self.style.compact, ..Default::default() };
        let size = tree_row_rect(self.ui, &probe).size();
        let (_, rect) = self.ui.allocate_space(size);
        self.handle_scroll_requests(id, rect);
    }

    /// Overrides the drag node list and custom payload when a row drag starts on this frame.
    pub fn drag_with(&mut self, ids: Vec<NodeId>, data: Option<Payload>) {
        if self.capture.drag_start.is_some() {
            self.capture.drag_override = Some((ids, data));
        }
    }

    /// Registers an already-laid-out virtualized row in selection order without allocating space.
    pub fn pass(&mut self, id: NodeId, select: Selectable) {
        if self.query.is_some() {
            return;
        }
        if let Selectable::Yes(class) = select {
            self.state.order.push((id, class));
        }
    }

    /// Exposes the underlying [`Ui`] for custom elements interleaved between browser rows.
    pub fn ui(&mut self) -> &mut Ui {
        self.ui
    }

    fn handle_scroll_requests(&mut self, id: NodeId, rect: Rect) {
        if self.state.reveal == Some(id) {
            self.ui.scroll_to_rect(rect, Some(Align::Center));
            if self.ui.is_rect_visible(rect) && self.ui.clip_rect().contains(rect.center()) {
                self.state.reveal = None;
                self.capture.events.push(Event::Revealed(id));
            }
        }
        if self.state.scroll_to == Some(id) {
            self.ui.scroll_to_rect(rect, None);
            self.state.scroll_to = None;
        }
    }

    fn handle_slow_rename(&mut self, id: NodeId, mode: Rename, name: &str, out: &mut RowResp) {
        let (now, pressed, mods) = self.ui.input(|i| (i.time, i.pointer.any_pressed(), i.modifiers));
        if !now.is_finite() {
            return;
        }
        let delay = self.ui.ctx().options(|o| o.input_options.max_double_click_delay);

        if let Some(pending) = self.state.pending {
            let expired = !pending.due.is_finite()
                || !pending.made.is_finite()
                || now > pending.due + SLOW_RENAME_WINDOW
                || (pressed && now > pending.made)
                || (pending.row == id && out.double);
            if expired {
                self.state.pending = None;
            } else if pending.row == id {
                if now >= pending.due {
                    self.state.pending = None;
                    trigger_rename(self.state, &mut self.capture.events, id, mode, name);
                    return;
                }
                let wait = (pending.due - now).clamp(0.0, SLOW_RENAME_WINDOW);
                self.ui.ctx().request_repaint_after_secs(wait as f32);
            }
        }

        if out.resp.as_ref().is_some_and(Response::clicked) {
            let plain = !(mods.command || mods.ctrl || mods.shift);
            let name_click = mode != Rename::Never && out.clicked && !out.double && plain && self.state.editor.is_none();
            let previous = self.state.last_click.replace((id, now, name_click));
            if name_click
                && let Some((prev_id, prev_time, true)) = previous
                && prev_id == id
                && prev_time.is_finite()
                && now - prev_time > delay
                && now - prev_time <= SLOW_RENAME_WINDOW
            {
                self.state.pending = Some(PendingRename { row: id, due: now + delay, made: now });
                let wait = delay.clamp(0.0, SLOW_RENAME_WINDOW);
                self.ui.ctx().request_repaint_after_secs(wait as f32);
                out.clicked = false;
            }
        }
    }

    fn claim_row(&mut self, id: NodeId) -> bool {
        let frame_nr = self.ui.ctx().cumulative_frame_nr();
        if self.state.claims.0 != frame_nr {
            self.state.claims = (frame_nr, HashSet::new());
        }
        self.state.claims.1.insert(id)
    }

    fn handle_click(&mut self, id: NodeId, select: Selectable, click_folds: bool, open: Option<bool>) {
        self.capture.clicked_row = true;
        match select {
            Selectable::No => {
                self.capture.events.push(Event::Click(id));
            }
            Selectable::Yes(class) => {
                let mods = self.ui.input(|i| i.modifiers);
                let toggle = mods.command || mods.ctrl;
                let range = if mods.shift
                    && let Some(anchor) = self.state.anchor
                {
                    span_between(&self.state.previous, anchor, id, class).or_else(|| span_between(&self.state.order, anchor, id, class))
                } else {
                    None
                };
                let how = match (range, toggle) {
                    (Some(ids), true) => How::RangeAdd(ids),
                    (Some(ids), false) => How::Range(ids),
                    (None, true) => {
                        self.state.anchor = Some(id);
                        How::Toggle
                    }
                    (None, false) => {
                        self.state.anchor = Some(id);
                        How::Only
                    }
                };
                self.state.cursor = Some(id);
                self.capture.events.push(Event::Select { id, how });
            }
        }
        if click_folds && let Some(was_open) = open {
            self.capture.events.push(Event::Fold { id, open: !was_open });
        }
    }

    fn evaluate_drop_target(
        &mut self,
        id: NodeId,
        rect: Rect,
        response: &Response,
        drops: Drops,
        row_accept: Option<&dyn Fn(&Dragged, Zone) -> bool>,
    ) -> Option<Zone> {
        let dragged = DragAndDrop::payload::<Dragged>(self.ui.ctx())?;
        if dragged.ids.contains(&id) || !response.contains_pointer() {
            return None;
        }
        let pointer = self.ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()));
        let top_zone = pointer.is_some_and(|p| p.y < rect.top() + rect.height() * BEFORE_ZONE_FRACTION);
        let candidates: &[Zone] = match (drops.before, drops.into, top_zone) {
            (true, true, true) => &[Zone::Before, Zone::Into],
            (true, true, false) | (false, true, _) => &[Zone::Into],
            (true, false, _) => &[Zone::Before],
            (false, false, _) => &[],
        };

        let mut accepted = None;
        for &zone in candidates {
            let allowed = if let Some(rule) = row_accept {
                rule(&dragged, zone)
            } else if let Some(panel_rule) = self.accept {
                panel_rule(&dragged, id, zone)
            } else {
                dragged.source.scope == self.source.scope
            };
            if allowed {
                accepted = Some(zone);
                break;
            }
        }

        let zone = accepted?;
        let t = Ink::get();
        match zone {
            Zone::Before => {
                self.ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(2.0, t.accent));
            }
            Zone::Into => {
                self.ui.painter().rect_stroke(rect.shrink(0.5), t.radius_sm.saturating_sub(1), Stroke::new(1.5, t.accent), StrokeKind::Inside);
            }
        }

        if self.ui.input(|i| i.pointer.any_released()) {
            DragAndDrop::clear_payload(self.ui.ctx());
            self.capture.events.push(Event::Move { ids: dragged.ids.clone(), target: id, zone, source: dragged.source, data: dragged.data.clone() });
        }

        Some(zone)
    }

    fn show_inline_editor(&mut self, id: NodeId, handle: &str, label_rect: Rect, row_id: Id) {
        let Some(mut editor) = self.state.editor.take() else {
            return;
        };
        let t = Ink::get();
        self.ui.painter().rect_filled(label_rect, t.radius_sm, t.field);

        let field_id = row_id.with("browser_rename");
        let mut response = inline_name(self.ui, label_rect, field_id, &mut editor.text);
        torno_ui_registry::publish_handle(&format!("rename:{handle}"), label_rect.center());

        let was_focused = editor.focused;
        if !was_focused {
            let char_count = editor.text.chars().count();
            if let Some(mut text_state) = egui::TextEdit::load_state(self.ui.ctx(), field_id) {
                text_state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(char_count))));
                egui::TextEdit::store_state(self.ui.ctx(), field_id, text_state);
            }
            response.request_focus();
            editor.focused = true;
        }

        if let Some(error_msg) = &editor.error {
            response = response.backing_on_hover_text(error_msg.clone());
        }

        let (escape, enter) = self.ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if escape {
            return;
        }
        if enter || (was_focused && response.lost_focus()) {
            self.capture.events.push(Event::Rename { id, text: editor.text });
            return;
        }

        self.state.editor = Some(editor);
    }

    /// Submits and renders one browser node, returning its geometry and optional routed events.
    pub fn row(&mut self, node: Node<'_>) -> RowOut {
        let event_mark = self.capture.events.len();
        let id = node.id;
        let name = node.name.unwrap_or(node.row.label);
        let handle = node.row.handle.unwrap_or(node.row.label);

        if let Selectable::Yes(class) = node.select {
            self.state.order.push((id, class));
        }
        if node.row.selected {
            self.capture.selected.push((id, node.drag));
        }
        if self.keyboard {
            self.capture.keys.push(KeyRow { id, select: node.select, fold: node.row.fold, rename: node.rename, name: name.to_owned() });
        }

        let open = if let Some(q) = self.query {
            let matched = node.row.label.to_lowercase().contains(q) || node.row.secondary.to_lowercase().contains(q);
            self.capture.matches.push((id, node.row.depth, matched));
            if let Some(shown) = &self.state.shown
                && !shown.contains(&id)
            {
                return RowOut::default();
            }
            node.row.fold.map(|_| true)
        } else {
            node.row.fold
        };

        let widget = self.base.with(id);
        let row_spec = Row { compact: self.style.compact, eye_left: self.style.eye_left, fold: open, ..node.row };
        let mut out = tree_row(self.ui, widget, &row_spec);

        let visible = out.resp.is_some();
        if let Some(rect) = out.rect {
            if visible {
                let t = Ink::get();
                let fold_rect =
                    out.fold_at.map(|at| Rect::from_center_size(pos2(at.x, rect.center().y), vec2(t.space_16 + t.space_3, rect.height())));
                self.capture.drawn.push(Drawn { id, key: node.key.to_owned(), label: row_spec.label.to_owned(), rect, fold: fold_rect, open });
            }
            self.capture.pointer_owned |= out.hovered || out.resp.as_ref().is_some_and(Response::contains_pointer);
            self.handle_scroll_requests(id, rect);
        }

        if out.hovered && out.resp.as_ref().is_some_and(Response::contains_pointer) {
            self.capture.hovered = Some(id);
        }

        self.handle_slow_rename(id, node.rename, name, &mut out);
        if self.state.rename_request == Some(id) {
            self.state.rename_request = None;
            trigger_rename(self.state, &mut self.capture.events, id, node.rename, name);
        }

        let editing = self.state.editor.as_ref().is_some_and(|e| e.id == id);
        let effective_eye = out.eye && !self.eye_foreign;
        let any_action = out.clicked
            || out.double
            || out.secondary.is_some()
            || out.fold
            || effective_eye
            || out.radio
            || out.action
            || out.actions.iter().any(Response::clicked);

        if any_action && self.claim_row(id) {
            if out.fold {
                self.capture.events.push(Event::Fold { id, open: !open.unwrap_or(false) });
            }
            if effective_eye {
                self.capture.events.push(Event::Eye { id, visible: !row_spec.eye.unwrap_or(true) });
            }
            if out.radio {
                self.capture.events.push(Event::Activate(id));
            }
            if out.action {
                self.capture.events.push(Event::NameAction(id));
            }
            for (action_resp, action_spec) in out.actions.iter().zip(row_spec.actions.iter()) {
                if action_resp.clicked() {
                    self.capture.events.push(Event::Action { id, action: action_spec.target.to_owned(), params: None });
                }
            }
            if out.double {
                self.capture.events.push(Event::Open(id));
            } else if out.clicked && !editing {
                self.handle_click(id, node.select, node.click_folds, open);
            }
            if let (Some(at), NodeMenu::Host) = (out.secondary, node.menu) {
                self.capture.events.push(Event::Menu { id, at });
            }
        }

        if let (Some(response), NodeMenu::Items(items_fn)) = (out.resp.as_ref(), node.menu) {
            let chosen = Menu::context(response, |menu_ui| {
                let mut picked: Option<(String, Option<serde_json::Value>)> = None;
                for item in items_fn() {
                    if item.is_sep() {
                        Menu::separator(menu_ui);
                    } else if item.is_heading() {
                        Menu::heading(menu_ui, &item.label);
                    } else {
                        let entry = MenuItem::from_item(&item, false).show(menu_ui);
                        torno_ui_registry::publish_handle(&format!("browser:menu:{}", item.id), entry.rect.center());
                        if entry.clicked() && item.enabled {
                            picked = Some((item.id, item.params));
                            menu_ui.close();
                        }
                    }
                }
                picked
            })
            .and_then(|inner| inner.inner);

            if let Some((action, params)) = chosen {
                self.capture.events.push(Event::Action { id, action, params });
            }
        }

        let mut drag_started = false;
        let mut drop_zone = None;
        if let Some(response) = out.resp.as_ref() {
            if response.drag_started() {
                self.state.drag_widget = Some(widget);
                if let Some(class) = node.drag
                    && !out.on_control
                    && !editing
                {
                    self.capture.drag_start = Some((id, class, row_spec.selected));
                    drag_started = true;
                }
            }
            if (node.drops.before || node.drops.into)
                && let Some(rect) = out.rect
            {
                drop_zone = self.evaluate_drop_target(id, rect, response, node.drops, node.accept);
            }
        }

        if editing && let (Some(label_rect), Some(row_id)) = (out.label_rect, out.row_id) {
            self.show_inline_editor(id, handle, label_rect, row_id);
        }

        let row_events = if self.per_row {
            let mut mine = self.capture.events.split_off(event_mark);
            let mut remaining_held = Vec::with_capacity(self.state.held.len());
            for held_event in self.state.held.drain(..) {
                if event_target_id(&held_event) == Some(id) {
                    mine.push(held_event);
                } else {
                    remaining_held.push(held_event);
                }
            }
            self.state.held = remaining_held;
            mine
        } else {
            Vec::new()
        };

        RowOut {
            rect: out.rect,
            label_rect: out.label_rect,
            widget: out.row_id,
            hovered: out.hovered,
            clicked: out.clicked && !out.double,
            double: out.double,
            secondary: out.secondary,
            drag_started,
            drop_zone,
            fold_at: out.fold_at,
            eye_at: out.eye_at,
            eye_rect: out.eye_rect,
            radio_at: out.radio_at,
            response: out.resp,
            on_control: out.on_control,
            events: row_events,
        }
    }
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;
