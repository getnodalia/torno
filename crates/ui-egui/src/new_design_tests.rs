//! What the engineering design changes for everyone: Preferences that apply at once, a Browser
//! whose search is always there, and the readings at the end of the History.

use serde_json::json;

use crate::scenario::{Harness, handle_at, rect_of};

#[test]
fn preferences_apply_at_once_can_be_undone_and_stay_when_the_window_closes() {
    let mut h = Harness::new();
    h.app.home.open = false;
    assert!(!h.app.preferences.prefs_answer_buttons);
    h.call("ui.resize", json!({"width": 1400, "height": 1100}));
    h.call("ui.prefs", json!({"open": "Layout"}));
    h.frames(20);
    assert!(rect_of("prefs:live_note").is_some(), "the footer says that changes apply at once");
    for answer in ["prefs:ok", "prefs:cancel", "prefs:apply", "prefs:undo"] {
        assert!(rect_of(answer).is_none(), "{answer}: nothing to answer or take back yet");
    }

    crate::prefs::reveal_preference(&mut h, "prefs:browser_search_bar");
    h.step(&json!({"click": {"handle": "prefs:browser_search_bar"}})).unwrap();
    h.frames(3);
    assert!(!h.app.preferences.browser_search_bar, "applied at once");
    h.step(&json!({"click": {"handle": "prefs:undo"}})).unwrap();
    h.frames(3);
    assert!(h.app.preferences.browser_search_bar && h.app.prefs_window.shell.open, "taken back, with the window still open");

    crate::prefs::reveal_preference(&mut h, "prefs:browser_search_bar");
    h.step(&json!({"click": {"handle": "prefs:browser_search_bar"}})).unwrap();
    h.step(&json!({"key": "Escape"})).unwrap();
    h.frames(3);
    assert!(!h.app.prefs_window.shell.open);
    assert!(!h.app.preferences.browser_search_bar, "closing keeps what was changed");
}

#[test]
fn the_browser_search_is_always_there_unless_turned_off() {
    let mut h = Harness::new();
    h.app.home.open = false;
    h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
    h.settle();
    assert!(handle_at("browser:search").is_some() && handle_at("browser:magnifier").is_none());
    h.app.preferences.browser_search_bar = false;
    h.settle();
    assert!(handle_at("browser:search").is_none() && handle_at("browser:magnifier").is_some(), "the magnifier opens it, as before");
}

#[test]
fn the_history_ends_with_the_readings_unless_turned_off() {
    let mut h = Harness::with_docked_history();
    h.app.home.open = false;
    h.call("ui.resize", json!({"width": 1500, "height": 900}));
    h.app.run("solid.box", json!({"length": 10, "width": 10, "height": 10})).unwrap();
    h.settle();
    let history = h.app.shell.history.unwrap();
    let grid = rect_of("status:grid").unwrap();
    assert!(history.contains_rect(grid) && grid.center().x > history.center().x, "{grid:?} {history:?}");
    let shown = h.app.ui.show_grid;
    h.step(&json!({"click": {"handle": "status:grid"}})).unwrap();
    assert_ne!(h.app.ui.show_grid, shown, "the grid reading is its switch");
    h.app.preferences.history_status = false;
    h.settle();
    assert!(rect_of("status:grid").is_none(), "the History is features alone again");
}
