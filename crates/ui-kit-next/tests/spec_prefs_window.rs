// SPDX-License-Identifier: MIT OR Apache-2.0
//! Clean-room behavioural specifications for `prefs_window` transactional editing, search, and pages.

use egui::{Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use torno_ui_kit_next::prefs_window::{self, Host, Labels, Options, Page, State};
use torno_ui_kit_next::test_support::{context, raw_frame};
use torno_ui_kit_next::{Icon, checkbox};

#[derive(Clone, PartialEq, Eq)]
struct DemoSnapshot {
    grid: bool,
    snap: bool,
}

struct DemoHost {
    state: State<DemoSnapshot>,
    grid: bool,
    snap: bool,
    applied: usize,
    refuse_confirm: bool,
}

impl DemoHost {
    fn new() -> Self {
        Self { state: State::default(), grid: true, snap: false, applied: 0, refuse_confirm: false }
    }
}

impl Host for DemoHost {
    type Snapshot = DemoSnapshot;

    fn window(&mut self) -> &mut State<Self::Snapshot> {
        &mut self.state
    }

    fn window_ref(&self) -> &State<Self::Snapshot> {
        &self.state
    }

    fn take_snapshot(&self) -> Self::Snapshot {
        DemoSnapshot { grid: self.grid, snap: self.snap }
    }

    fn matches(&self, snapshot: &Self::Snapshot) -> bool {
        self.grid == snapshot.grid && self.snap == snapshot.snap
    }

    fn restore(&mut self, snapshot: &Self::Snapshot) -> Result<(), String> {
        self.grid = snapshot.grid;
        self.snap = snapshot.snap;
        Ok(())
    }

    fn confirm(&mut self) -> Result<(), String> {
        if self.refuse_confirm {
            return Err("Invalid setting".into());
        }
        self.applied += 1;
        Ok(())
    }
}

const PAGES: &[Page<DemoHost>] = &[
    Page {
        icon: Icon::Kit(""),
        label: "General",
        group: Some("Workspace"),
        handle: "general",
        scroll: true,
        draw: |ui, host| {
            let _ = checkbox(ui, "Show grid", &mut host.grid);
        },
        defaults: |host| host.grid = true,
    },
    Page {
        icon: Icon::Kit(""),
        label: "Snapping",
        group: Some("Workspace"),
        handle: "snapping",
        scroll: true,
        draw: |ui, host| {
            let _ = checkbox(ui, "Enable snap", &mut host.snap);
        },
        defaults: |host| host.snap = false,
    },
];

fn run_prefs(ctx: &egui::Context, host: &mut DemoHost, events: Vec<Event>) {
    torno_ui_registry::clear_handles();
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 680.0))), focused: true, events, ..Default::default() };
    let options = Options {
        id: Id::unique("spec_prefs_window"),
        prefix: "spec_prefs",
        labels: Labels {
            title: "Preferences",
            icon: "",
            ok: "OK",
            cancel: "Cancel",
            apply: "Apply",
            search: "Search preferences",
            no_results: "No matching settings",
            restore_defaults: "Restore defaults",
            restore_defaults_hint: "Reset current page",
        },
        sidebar_footer: None,
        above_page: None,
        live: None,
    };
    let _ = raw_frame(ctx, input, |ui| {
        let _ = prefs_window::show(ui.ctx(), host, PAGES, &options, |_| {});
    });
}

fn click(pos: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ]
}

#[test]
fn prefs_window_opens_switches_pages_and_cancel_restores_snapshot() {
    let ctx = context();
    let mut host = DemoHost::new();
    host.state.open_at(0, PAGES.len());
    run_prefs(&ctx, &mut host, Vec::new());
    run_prefs(&ctx, &mut host, Vec::new());

    assert!(host.state.open);
    assert!(torno_ui_registry::rect_of("general").is_some());
    let snap_tab = torno_ui_registry::rect_of("snapping").expect("snapping page target").center();

    // Mutate value, switch page, then Cancel should restore snapshot
    host.grid = false;
    run_prefs(&ctx, &mut host, click(snap_tab));
    assert_eq!(host.state.section, 1);

    let cancel_pos = torno_ui_registry::handle_at("spec_prefs:cancel")
        .or_else(|| torno_ui_registry::rect_of("spec_prefs:cancel").map(|r| r.center()))
        .expect("cancel handle");
    run_prefs(&ctx, &mut host, click(cancel_pos));
    assert!(!host.state.open);
    assert!(host.grid, "Cancel must restore initial snapshot");
}

#[test]
fn prefs_window_apply_commits_and_failed_confirm_keeps_window_open() {
    let ctx = context();
    let mut host = DemoHost::new();
    host.state.open_at(0, PAGES.len());
    run_prefs(&ctx, &mut host, Vec::new());

    host.grid = false;
    host.refuse_confirm = true;
    run_prefs(&ctx, &mut host, Vec::new());

    let ok_pos =
        torno_ui_registry::handle_at("spec_prefs:ok").or_else(|| torno_ui_registry::rect_of("spec_prefs:ok").map(|r| r.center())).expect("ok handle");
    run_prefs(&ctx, &mut host, click(ok_pos));
    assert!(host.state.open, "failed confirm keeps preferences open");

    host.refuse_confirm = false;
    run_prefs(&ctx, &mut host, click(ok_pos));
    assert!(!host.state.open);
    assert_eq!(host.applied, 1);
    assert!(!host.grid);
}
