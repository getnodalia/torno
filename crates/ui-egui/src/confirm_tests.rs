// SPDX-License-Identifier: MIT OR Apache-2.0
use super::*;
use crate::fonts::test_context;

/// One frame of `ctx` in a 900×700 window; returns what was painted.
fn frame(ctx: &egui::Context, events: Vec<egui::Event>, mut add: impl FnMut(&mut Ui)) -> Vec<egui::epaint::ClippedShape> {
    let screen = Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0)));
    let input = egui::RawInput { events, screen_rect: screen, focused: true, ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| add(ui));
    output.textures_delta.clear();
    output.shapes
}

fn key(key: egui::Key) -> Vec<egui::Event> {
    vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]
}

/// A pressed letter as the platform delivers it, so the match is layout-independent.
fn letter(ch: &str) -> Vec<egui::Event> {
    vec![egui::Event::Text(ch.to_owned())]
}

fn click(at: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    let button = egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    vec![egui::Event::PointerMoved(at), button]
}

type Labels<'a> = (&'a str, &'a str, Option<&'a str>);

/// Two frames (a modal answers from its second) with the accelerator on or off.
fn prompt(ctx: &egui::Context, on: bool, events: Vec<egui::Event>, valid: bool, labels: Labels<'_>) -> Action {
    set_dialog_mnemonics(on);
    let mut action = Action::None;
    let mut draw = |ui: &mut Ui| {
        let (ok, cancel, left) = labels;
        action = Confirm::new(ui.scope_id().with("prompt"), "status_warning", "Save changes?")
            .tone(Tone::Warning)
            .actions(ok, cancel, left)
            .secondary_left()
            .show(ui.ctx(), valid, |ui| {
                ui.label("Your changes will be lost.");
            })
            .1;
    };
    frame(ctx, vec![], &mut draw);
    frame(ctx, events, &mut draw);
    action
}

const LABELS: Labels<'static> = ("Save", "Cancel", Some("Don't Save"));

#[test]
fn first_letters_answer_only_while_the_host_turns_them_on() {
    let ctx = test_context();
    assert!(!dialog_mnemonics(), "off unless the host turns it on");
    assert_eq!(prompt(&ctx, false, letter("s"), true, LABELS), Action::None);
    assert_eq!(prompt(&ctx, true, letter("s"), true, LABELS), Action::Ok);
    assert_eq!(prompt(&ctx, true, letter("C"), true, LABELS), Action::Cancel, "either case");
    assert_eq!(prompt(&ctx, true, letter("d"), true, LABELS), Action::Apply);
    assert_eq!(prompt(&ctx, true, letter("x"), true, LABELS), Action::None);
    assert_eq!(prompt(&ctx, true, vec![], true, LABELS), Action::None, "a consumed letter does not answer again");
    assert_eq!(prompt(&ctx, true, letter("d"), true, ("Delete", "Discard", Some("Keep"))), Action::None, "ambiguous");
    assert_eq!(prompt(&ctx, true, letter("s"), false, LABELS), Action::None, "a disabled button swallows its letter");
    assert_eq!(prompt(&ctx, true, letter("c"), false, LABELS), Action::Cancel);
    let mut events = key(egui::Key::Escape);
    events.extend(letter("s"));
    assert_eq!(prompt(&ctx, true, events, true, LABELS), Action::Cancel, "Escape wins over a letter");
    set_dialog_mnemonics(false);
}

#[test]
fn first_letter_follows_the_translated_label() {
    let ctx = test_context();
    let _language = torno_ui_text::scope("de");
    let labels = (torno_ui_text::tr("ui.save"), torno_ui_text::tr("ui.cancel"), Some(torno_ui_text::tr("ui.don_t_save")));
    assert_eq!(labels, ("Speichern", "Abbrechen", Some("Nicht speichern")));
    assert_eq!(prompt(&ctx, true, letter("s"), true, labels), Action::Ok);
    assert_eq!(prompt(&ctx, true, letter("a"), true, labels), Action::Cancel);
    assert_eq!(prompt(&ctx, true, letter("n"), true, labels), Action::Apply);
    assert_eq!(prompt(&ctx, true, letter("d"), true, labels), Action::None);
    set_dialog_mnemonics(false);
}

#[test]
fn a_focused_text_field_keeps_the_typed_letter() {
    set_dialog_mnemonics(true);
    let ctx = test_context();
    let mut name = String::new();
    let mut action = Action::None;
    let mut draw = |ui: &mut Ui| {
        action = Confirm::new(ui.scope_id().with("name"), "save", "Save preset?")
            .actions("Save", "Cancel", None)
            .show(ui.ctx(), true, |ui| {
                ui.text_edit_singleline(&mut name).request_focus();
            })
            .1;
    };
    frame(&ctx, vec![], &mut draw);
    frame(&ctx, letter("s"), &mut draw);
    assert_eq!(action, Action::None);
    set_dialog_mnemonics(false);
}

#[test]
fn enter_and_escape_answer_and_the_modal_blocks_the_background() {
    for (pressed, valid, selected, expected) in [
        (egui::Key::Enter, true, Action::Ok, Action::Ok),
        (egui::Key::Enter, false, Action::Ok, Action::None),
        (egui::Key::Enter, true, Action::Apply, Action::Apply),
        (egui::Key::Escape, true, Action::Ok, Action::Cancel),
    ] {
        let ctx = test_context();
        let mut action = Action::None;
        let mut background = false;
        let mut at = egui::Pos2::ZERO;
        for pass in 0..5 {
            let events = match pass {
                2 => click(at, true),
                3 => click(at, false),
                4 => key(pressed),
                _ => vec![],
            };
            torno_ui_registry::clear_handles();
            frame(&ctx, events, |ui| {
                let button = ui.button("Background");
                at = button.rect.center();
                background |= button.clicked();
                action = Confirm::new(ui.scope_id().with("modal"), "status_warning", "Save changes?")
                    .tone(Tone::Warning)
                    .actions("Save", "Cancel", Some("Don't Save"))
                    .secondary_left()
                    .selected(selected)
                    .detail("Sample Plate")
                    .show(ui.ctx(), valid, |ui| {
                        ui.label("Your changes will be lost.");
                    })
                    .1;
            });
        }
        assert!(!background, "the modal takes the background's clicks");
        assert_eq!(action, expected, "{pressed:?}, valid={valid}, selected={selected:?}");
        let rect = |key: &str| torno_ui_registry::rect_of(key).unwrap();
        assert_eq!(rect("confirm:disc").size(), vec2(36.0, 36.0));
        let (left, cancel, main) = (rect("dialog:apply"), rect("dialog:cancel"), rect("dialog:ok"));
        assert!(left.right() < cancel.left() && cancel.right() < main.left());
        assert!(rect("dialog:window").contains_rect(rect("dialog:footer")));
        assert!(torno_ui_registry::rect_of("dialog:note:confirm_detail").is_some());
    }
}

#[test]
fn a_destructive_answer_is_filled_with_the_error_colour() {
    let was_dark = torno_theme::is_dark();
    for dark in [false, true] {
        torno_theme::set_dark(dark);
        let ctx = test_context();
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = frame(&ctx, vec![], |ui| {
                Confirm::new(ui.scope_id().with("delete"), "delete", "Delete").tone(Tone::Danger).actions("Delete", "Cancel", None).show(
                    ui.ctx(),
                    true,
                    |_| {},
                );
            });
        }
        let ink = Ink::get();
        let main = torno_ui_registry::rect_of("dialog:ok").unwrap();
        let filled = |s: &egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == main && r.fill == ink.form_error);
        assert!(shapes.iter().any(filled), "dark={dark}");
        // The dismissing button is told from the dialog by its fill alone, so it must have one.
        let cancel = torno_ui_registry::rect_of("dialog:cancel").unwrap();
        let backed = |s: &egui::epaint::ClippedShape| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == cancel && r.fill != ink.dialog_body && r.fill.a() == 255);
        assert!(shapes.iter().any(backed), "dark={dark}: Cancel has no fill of its own");
        assert!(torno_theme::contrast_ratio(ink.on_accent, ink.form_error) >= 3.0, "dark={dark}");
    }
    torno_theme::set_dark(was_dark);
}
