// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room unit tests for [`crate::navigator::browser`].

use super::*;
use crate::ui_kit::test_support::raw_frame;
use egui::{Context, Event as InputEvent, Key, Modifiers, PointerButton, Pos2, RawInput, vec2};

const GROUP: NodeId = 1;
const NODE_A: NodeId = 2;
const NODE_B: NodeId = 3;
const NODE_C: NodeId = 4;
const SETTINGS: NodeId = 5;

struct Harness {
    ctx: Context,
    state: BrowserState,
    time: f64,
    selected: Vec<NodeId>,
    hidden: Vec<NodeId>,
    rename_mode: Rename,
    keyboard: bool,
    per_row: bool,
    active: bool,
    header_search: bool,
    last_rows: Vec<(NodeId, RowOut)>,
}

impl Harness {
    fn new() -> Self {
        let mut h = Self {
            ctx: crate::fonts::test_context(),
            state: BrowserState::default(),
            time: 1.0,
            selected: Vec::new(),
            hidden: Vec::new(),
            rename_mode: Rename::Inline,
            keyboard: false,
            per_row: false,
            active: true,
            header_search: false,
            last_rows: Vec::new(),
        };
        h.frame(Vec::new());
        h
    }

    fn frame_with_mods(&mut self, mods: Modifiers, mut events: Vec<InputEvent>) -> Output {
        torno_ui_registry::clear_handles();
        self.time += 0.05;
        events.insert(0, InputEvent::ModifiersChanged(mods));
        let input = RawInput { time: Some(self.time), events, ..Default::default() };
        let mut out = Output::default();
        let mut captured_rows = Vec::new();

        let _ = raw_frame(&self.ctx, input, |ui| {
            let mut b = Browser::new(&mut self.state, Style::default(), 7).keyboard(self.keyboard).events_per_row(self.per_row).active(self.active);
            if self.header_search {
                b = b.header(Header { title: "Objects", count: "5", collapsible: true, search: Some("Search") });
            }
            out = b.show(ui, |rows| {
                let r_grp = rows.row(Node {
                    id: GROUP,
                    key: "group",
                    row: Row { fold: Some(true), icon: "folder", label: "Bodies", ..Default::default() },
                    drops: Drops { before: false, into: true },
                    click_folds: true,
                    ..Default::default()
                });
                captured_rows.push((GROUP, r_grp));

                for (id, label) in [(NODE_A, "A"), (NODE_B, "B"), (NODE_C, "C")] {
                    let is_sel = self.selected.contains(&id);
                    let visible = !self.hidden.contains(&id);
                    let r = rows.row(Node {
                        id,
                        key: label,
                        row: Row { depth: 1, eye: Some(visible), icon: "body", label, name: true, selected: is_sel, ..Default::default() },
                        select: Selectable::Yes(0),
                        rename: self.rename_mode,
                        drag: Some(0),
                        drops: Drops { before: true, into: false },
                        menu: NodeMenu::Host,
                        ..Default::default()
                    });
                    captured_rows.push((id, r));
                }

                let r_set = rows.row(Node {
                    id: SETTINGS,
                    key: "settings",
                    row: Row { icon: "settings", label: "Settings", ..Default::default() },
                    select: Selectable::No,
                    ..Default::default()
                });
                captured_rows.push((SETTINGS, r_set));
            });
        });

        self.last_rows = captured_rows;
        out
    }

    fn frame(&mut self, events: Vec<InputEvent>) -> Output {
        self.frame_with_mods(Modifiers::NONE, events)
    }

    fn click(&mut self, pos: Pos2, mods: Modifiers) -> Vec<Event> {
        let mut events = self
            .frame_with_mods(
                mods,
                vec![
                    InputEvent::PointerMoved(pos),
                    InputEvent::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: mods },
                    InputEvent::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: mods },
                ],
            )
            .events;
        if self.per_row {
            for (_, r) in &self.last_rows {
                events.extend(r.events.clone());
            }
        }
        events
    }

    fn at(&self, handle: &str) -> Pos2 {
        torno_ui_registry::handle_at(handle).unwrap_or_else(|| panic!("missing handle {handle}"))
    }

    fn row_out(&self, id: NodeId) -> RowOut {
        self.last_rows.iter().find(|(nid, _)| *nid == id).map(|(_, r)| r.clone()).expect("row out")
    }
}

#[test]
fn pure_utilities_fold_memory_order_before_and_payload_behave_as_specified() {
    let mut folds = FoldMemory::default();
    assert!(folds.is_open("bodies", true));
    assert!(!folds.is_open("origins", false));
    assert!(folds.set_open("bodies", true, false));
    assert!(!folds.set_open("bodies", true, false));
    assert!(folds.toggle("origins", false));
    folds.apply(false, ["bodies", "origins"]);
    assert!(!folds.is_open("bodies", true) && !folds.is_open("origins", false));

    assert_eq!(order_before(&[1, 2, 3, 4], &[4, 1], Some(&3)), vec![2, 4, 1, 3]);
    assert_eq!(order_before(&[1, 2, 3], &[1], None), vec![2, 3, 1]);
    assert_eq!(order_before(&[1, 2, 3], &[2], Some(&99)), vec![1, 3, 2]);

    let p1 = Payload::new(42u32);
    let p2 = p1.clone();
    let p3 = Payload::new(42u32);
    assert_eq!(p1, p2);
    assert_ne!(p1, p3);
    assert_eq!(p1.get::<u32>(), Some(&42));
    assert_eq!(p1.get::<String>(), None);
}

#[test]
fn click_toggle_shift_range_and_non_selectable_click_work() {
    let mut h = Harness::new();
    let ev = h.click(h.at("row:A"), Modifiers::NONE);
    assert_eq!(ev, vec![Event::Select { id: NODE_A, how: How::Only }]);
    assert_eq!(h.state.anchor(), Some(NODE_A));

    let ev = h.click(h.at("row:C"), Modifiers::SHIFT);
    assert_eq!(ev, vec![Event::Select { id: NODE_C, how: How::Range(vec![NODE_A, NODE_B, NODE_C]) }]);

    let ev = h.click(h.at("row:B"), Modifiers::COMMAND);
    assert_eq!(ev, vec![Event::Select { id: NODE_B, how: How::Toggle }]);

    let ev = h.click(h.at("row:Settings"), Modifiers::NONE);
    assert_eq!(ev, vec![Event::Click(SETTINGS)]);

    // Group has click_folds = true and fold = Some(true)
    let ev = h.click(h.at("row:Bodies"), Modifiers::NONE);
    assert_eq!(ev, vec![Event::Click(GROUP), Event::Fold { id: GROUP, open: false }]);
}

#[test]
fn inline_and_host_rename_workflows_commit_cancel_and_request() {
    let mut h = Harness::new();
    h.state.start_rename(NODE_A, "A");
    assert_eq!(h.state.renaming(), Some(NODE_A));
    let _ = h.frame(Vec::new());
    assert!(torno_ui_registry::handle_at("rename:A").is_some());

    let cancel = h.frame(vec![InputEvent::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert!(cancel.events.is_empty());
    assert_eq!(h.state.renaming(), None);

    h.state.refuse_rename(NODE_A, "Renamed", "Duplicate name");
    let _ = h.frame(Vec::new());
    let commit = h.frame(vec![InputEvent::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(commit.events, vec![Event::Rename { id: NODE_A, text: "Renamed".into() }]);
    assert_eq!(h.state.renaming(), None);

    h.rename_mode = Rename::Host;
    h.state.request_rename(NODE_B);
    let req = h.frame(Vec::new());
    assert_eq!(req.events, vec![Event::RenameRequested(NODE_B)]);
}

#[test]
fn eye_drag_emits_begin_toggles_and_end_and_inactivation_cancels_gestures() {
    let mut h = Harness::new();
    let eye_a = h.at("eye:A");
    let eye_b = h.at("eye:B");

    let _ = h.frame(vec![InputEvent::PointerMoved(eye_a)]);
    let _ = h.frame(vec![InputEvent::PointerButton { pos: eye_a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    let started = h.frame(vec![InputEvent::PointerMoved(eye_b)]);
    assert_eq!(started.events.first(), Some(&Event::EyeGesture(Gesture::Begin)));
    assert!(started.events.contains(&Event::Eye { id: NODE_A, visible: false }));

    // Inactivating the presentation cleanly ends the eye gesture once
    h.active = false;
    let ended = h.frame(vec![InputEvent::PointerMoved(eye_b)]);
    assert_eq!(ended.events, vec![Event::EyeGesture(Gesture::End)]);
    assert!(ended.drawn.is_empty());
    assert!(h.frame(Vec::new()).events.is_empty());
}

#[test]
fn search_filters_rows_with_ancestors_and_header_collapses_body() {
    let mut h = Harness::new();
    h.header_search = true;
    let _ = h.frame(Vec::new());
    assert!(torno_ui_registry::handle_at("browser:search").is_some());

    h.state.set_query("c");
    let _ = h.frame(Vec::new());
    let filtered = h.frame(Vec::new());
    let labels: Vec<&str> = filtered.drawn.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(labels, vec!["Bodies", "C"]);

    h.state.set_query("");
    let all = h.frame(Vec::new());
    assert_eq!(all.drawn.len(), 5);

    let header_pos = h.at("browser:header");
    let _ = h.click(header_pos, Modifiers::NONE);
    assert!(h.state.collapsed());
    assert!(h.frame(Vec::new()).drawn.is_empty());
}

#[test]
fn keyboard_navigation_and_events_per_row_route_to_matching_rows() {
    let mut h = Harness::new();
    h.keyboard = true;
    h.per_row = true;
    let _ = h.frame(Vec::new());

    let ev = h.click(h.at("row:A"), Modifiers::NONE);
    assert_eq!(ev, vec![Event::Select { id: NODE_A, how: How::Only }]);
    assert!(h.state.focused());
    assert_eq!(h.row_out(NODE_A).events, vec![Event::Select { id: NODE_A, how: How::Only }]);
    assert!(h.row_out(NODE_B).events.is_empty());

    let out = h.frame(vec![InputEvent::Key { key: Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert!(out.events.is_empty(), "per_row moves row events onto RowOut");
    assert_eq!(h.row_out(NODE_B).events, vec![Event::Select { id: NODE_B, how: How::Only }]);
}

#[test]
fn drag_and_drop_emits_move_into_group_and_cancel_drag_respects_scope() {
    let mut h = Harness::new();
    let c_pos = h.at("row:C");
    let group_center = h.row_out(GROUP).rect.expect("group rect").center();

    let _ = h.frame(vec![InputEvent::PointerMoved(c_pos)]);
    let _ = h.frame(vec![InputEvent::PointerButton { pos: c_pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }]);
    let _ = h.frame(vec![InputEvent::PointerMoved(c_pos + vec2(0.0, 8.0))]);
    assert!(h.row_out(NODE_C).drag_started);

    // Wrong scope does not cancel our drag
    cancel_drag(&h.ctx, 999);
    assert!(DragAndDrop::payload::<Dragged>(&h.ctx).is_some());

    let _ = h.frame(vec![InputEvent::PointerMoved(group_center)]);
    let _ = h.frame(vec![InputEvent::PointerMoved(group_center)]);
    assert_eq!(h.row_out(GROUP).drop_zone, Some(Zone::Into));

    let drop_out =
        h.frame(vec![InputEvent::PointerButton { pos: group_center, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }]);
    assert!(matches!(drop_out.events.as_slice(), [Event::Move { target: GROUP, zone: Zone::Into, .. }]));
}
