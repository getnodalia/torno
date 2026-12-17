//! The ribbon tab row from plain data, no app: what a click, a right-click, the + button, an
//! action button and the mouse wheel do.
use crate::ribbon_tabs::*;
use egui::{Rect, vec2};

const TAB_HANDLES: Handles<'static> = Handles { tab: "t:tab:", tab_rect: "t:tab_rect:", add: "t:add", action: "t:action:" };

/// A tab row with three tabs (the last contextual, under an alias), the + button and two buttons
/// after the search field, one of them not ready.
struct TabsRig {
    ctx: egui::Context,
    time: std::cell::Cell<f64>,
    width: f32,
}

impl TabsRig {
    fn new() -> TabsRig {
        TabsRig::with_width(900.0)
    }

    fn with_width(width: f32) -> TabsRig {
        let rig = TabsRig { ctx: crate::ui_kit::test_support::context(), time: std::cell::Cell::new(0.0), width };
        rig.frame(Vec::new());
        rig
    }

    fn frame(&self, events: Vec<egui::Event>) -> Vec<Action> {
        torno_ui_registry::clear_handles();
        self.time.set(self.time.get() + 1.0 / 60.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 400.0))),
            time: Some(self.time.get()),
            events,
            focused: true,
            ..Default::default()
        };
        let t = torno_theme::Tokens::get();
        let accent = torno_theme::TabAccent::for_ramp(&t, torno_theme::AccentRamp::Main);
        let row = Row {
            tabs: vec![
                Tab { id: "ONE", label: "One", accent, contextual: false, aliases: &[] },
                Tab { id: "TWO", label: "Two", accent, contextual: false, aliases: &[] },
                Tab { id: "EDIT", label: "Edit", accent, contextual: true, aliases: &["OLD"] },
            ],
            active: "ONE",
            add: Some("Tabs"),
            menu_open_from: &|_| false,
            search_width: 120.0,
            buttons: vec![Button { id: "go", label: "Go", ready: Ok(()) }, Button { id: "stop", label: "Stop", ready: Err("Nothing runs") }],
            underline: None,
            handles: TAB_HANDLES,
        };
        let mut actions = Vec::new();
        crate::ui_kit::test_support::raw_frame(&self.ctx, input, |ui| {
            actions = show(ui, &row, Rect::from_min_size(egui::Pos2::ZERO, vec2(self.width, HEIGHT))).actions;
        });
        actions
    }

    fn press(&self, at: egui::Pos2, button: egui::PointerButton) -> Vec<Action> {
        self.time.set(self.time.get() + 1.0);
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        let mut actions = self.frame(vec![egui::Event::PointerMoved(at)]);
        actions.extend(self.frame(vec![egui::Event::PointerMoved(at), event(true)]));
        actions.extend(self.frame(vec![egui::Event::PointerMoved(at), event(false)]));
        actions
    }

    fn click(&self, name: &str) -> Vec<Action> {
        let at = torno_ui_registry::rect_of(name).map(|r| r.center()).or_else(|| torno_ui_registry::handle_at(name));
        self.press(at.unwrap_or_else(|| panic!("{name} is drawn")), egui::PointerButton::Primary)
    }
}

/// A click on a tab selects it (saying whether it was the selected one), a right-click asks for
/// the menu, the + button for its menu at its rect, and a button that is ready runs while one
/// that is not runs nothing; an alias is published at its tab.
#[test]
fn the_tab_row_returns_what_was_clicked() {
    let rig = TabsRig::new();
    assert_eq!(rig.click("t:tab_rect:TWO"), vec![Action::Select { index: 1, already: false }]);
    assert_eq!(rig.click("t:tab_rect:ONE"), vec![Action::Select { index: 0, already: true }]);
    let edit = torno_ui_registry::rect_of("t:tab_rect:EDIT").expect("the contextual tab is drawn");
    assert_eq!(torno_ui_registry::handle_at("t:tab:OLD"), Some(edit.center()), "its alias is published at it");
    let actions = rig.press(edit.center(), egui::PointerButton::Secondary);
    assert!(matches!(actions.as_slice(), [Action::Menu { .. }]), "{actions:?}");
    let add = torno_ui_registry::rect_of("t:add").expect("the + button is drawn");
    assert_eq!(rig.click("t:add"), vec![Action::Add { rect: add }]);
    assert_eq!(rig.click("t:action:go"), vec![Action::Run { id: "go".into() }]);
    assert_eq!(rig.click("t:action:stop"), Vec::new(), "a button that is not ready runs nothing");
}

/// #17417: when the tabs do not fit the row, a plain mouse wheel over them scrolls them sideways,
/// as it does the History bar's strip.
#[test]
fn the_mouse_wheel_scrolls_tabs_that_do_not_fit_the_row() {
    // Only the first tab fits the room the row leaves beside the search field and the buttons.
    let rig = TabsRig::with_width(300.0);
    let over = torno_ui_registry::rect_of("t:tab_rect:ONE").expect("the first tab is drawn").center();
    assert!(torno_ui_registry::rect_of("t:tab_rect:EDIT").is_none(), "the last tab is out of view");
    for _ in 0..10 {
        let wheel = egui::Event::MouseWheel {
            source: egui::MouseWheelSource::Unknown,
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -60.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        };
        rig.frame(vec![egui::Event::PointerMoved(over), wheel]);
    }
    for _ in 0..30 {
        rig.frame(Vec::new());
    }
    assert!(torno_ui_registry::rect_of("t:tab_rect:EDIT").is_some(), "the wheel brought the last tab into view");
}
