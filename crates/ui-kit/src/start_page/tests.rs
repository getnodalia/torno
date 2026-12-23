use super::*;
use crate::test_support::{context, raw_frame};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use torno_ui_registry::{handle_at, rect_of};

const WIDE: Vec2 = vec2(1400.0, 900.0);
const NARROW: Vec2 = vec2(420.0, 800.0);

/// The page as an app would describe it, each choice tagged with its own name.
fn sample_page(with_design: bool, recent: usize, damaged: usize) -> Page<'static, String> {
    let entry = |name: &'static str, enabled| {
        RailItem::Entry(RailEntry {
            id: name.into(),
            label: name.into(),
            icon: "home",
            shortcut: "".into(),
            selected: name == "p:start",
            enabled,
            chosen: name.to_owned(),
        })
    };
    let tile = |name: &'static str| Tile { id: name.into(), icon: "new", title: name.into(), hint: "Millimetres".into(), chosen: name.to_owned() };
    let row = |index: usize| Recent {
        title: format!("plate-{index}.torno").into(),
        path: "~/Designs".into(),
        when: "Yesterday".into(),
        kind: "Torno".into(),
        security: None,
        thumbnail: None,
        thumbnail_failed: index == 1,
        chosen: format!("recent {index}"),
        menu: vec![MenuEntry { label: "Forget".into(), icon: "delete".into(), chosen: format!("forget {index}") }],
    };
    let sample = |index: usize| Sample {
        title: format!("Sample {index}").into(),
        description: if index == 1 { "A longer account of the sample, ".repeat(6).into() } else { "Short".into() },
        icon: "cube",
        thumbnail: None,
        chosen: format!("sample {index}"),
    };
    let banner = Banner {
        title: "Recovered".into(),
        before_filename: " · ".into(),
        filename: "lid.torno".into(),
        after_filename: " · just now".into(),
        recover: ("Recover".into(), "recover".to_owned()),
        discard: (damaged == 1).then(|| ("Discard".into(), "discard".to_owned())),
    };
    Page {
        id: "p",
        name: "File".into(),
        interactive: true,
        header: None,
        back: with_design.then(|| Back {
            template: "Back to {name}".into(),
            document: "Plate".into(),
            shortcut: "Esc".into(),
            chosen: "back".to_owned(),
            escape: true,
        }),
        rail: vec![entry("p:start", true), entry("p:save", false), RailItem::Separator, entry("p:about", true)],
        title: "Start".into(),
        hint: "".into(),
        error: None,
        body: Body::Start(Box::new(Start {
            banner: (damaged > 0).then_some(banner),
            actions_title: "New".into(),
            actions: Tiles { tiles: vec![tile("p:metric"), tile("p:inches")] },
            recent_title: "Recent".into(),
            recent_empty: "Nothing yet".into(),
            recent: (0..recent).map(row).collect(),
            samples_title: "Samples".into(),
            samples: (0..5).map(sample).collect(),
        })),
    }
}

/// A window showing whatever page `describe` gives, and everything chosen in it.
struct Window<F> {
    ctx: egui::Context,
    size: Vec2,
    describe: F,
    time: f64,
    chosen: Vec<String>,
}

impl<F: Fn() -> Page<'static, String>> Window<F> {
    fn open(size: Vec2, describe: F) -> Self {
        let mut window = Self { ctx: context(), size, describe, time: 0.0, chosen: Vec::new() };
        window.pass(Vec::new());
        window.pass(Vec::new());
        window
    }

    fn pass(&mut self, events: Vec<Event>) {
        torno_ui_registry::clear_handles();
        self.time += 0.1;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, self.size));
        let input = egui::RawInput { screen_rect, time: Some(self.time), focused: true, events, ..Default::default() };
        let (describe, chosen) = (&self.describe, &mut self.chosen);
        raw_frame(&self.ctx, input, |ui| chosen.extend(show(ui, describe())));
    }

    fn press(&mut self, id: &str, button: PointerButton) {
        let pos = handle_at(id).unwrap_or_else(|| panic!("{id} is not on the page"));
        let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.pass(vec![Event::PointerMoved(pos), event(true)]);
        self.pass(vec![event(false)]);
        self.pass(Vec::new());
    }

    fn click(&mut self, id: &str) -> &[String] {
        self.press(id, PointerButton::Primary);
        &self.chosen
    }

    fn key(&mut self, key: Key) {
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        self.pass(vec![event(true), event(false)]);
        self.pass(Vec::new());
    }
}

#[test]
fn every_part_of_the_page_answers_with_the_value_its_host_gave_it() {
    let tall = vec2(1400.0, 1300.0);
    for (id, value) in [
        ("p:metric", "p:metric"),
        ("p:inches", "p:inches"),
        ("p:back", "back"),
        ("p:about", "p:about"),
        ("p:recent:1", "recent 1"),
        ("p:sample:4", "sample 4"),
        ("p:recovery:recover", "recover"),
        ("p:recovery:discard", "discard"),
    ] {
        let mut window = Window::open(tall, || sample_page(true, 2, 1));
        assert_eq!(window.click(id), [value], "{id}");
    }
}

#[test]
fn a_recent_rows_menu_acts_on_that_row() {
    let mut window = Window::open(WIDE, || sample_page(true, 3, 0));
    window.press("p:recent:2", PointerButton::Secondary);
    assert_eq!(window.click("menu:Forget"), ["forget 2"]);
}

#[test]
fn an_entry_that_cannot_be_used_and_a_way_back_to_nothing_are_left_out() {
    let _window = Window::open(WIDE, || sample_page(false, 0, 2));
    assert!(handle_at("p:about").is_some());
    assert!(handle_at("p:save").is_none(), "saving needs a design");
    assert!(handle_at("p:back").is_none(), "there is no design to go back to");
    assert!(handle_at("p:recovery:discard").is_none(), "a banner about several designs discards none of them");
}

#[test]
fn a_narrow_window_keeps_the_page_and_folds_the_sections_into_a_drop_down() {
    let mut window = Window::open(NARROW, || sample_page(true, 2, 1));
    let whole = rect_of("p:page").unwrap();
    for id in ["p:metric", "p:inches", "p:recovery:recover", "p:recovery:discard", "p:recent:0"] {
        let rect = rect_of(id).unwrap_or_else(|| panic!("{id} is missing"));
        assert!(whole.x_range().contains(rect.left()) && whole.x_range().contains(rect.right()), "{id}: {rect:?} outside {whole:?}");
    }
    assert!(handle_at("p:about").is_none(), "folded away");
    let button = Pos2::new(whole.center().x, whole.top() + 22.0);
    torno_ui_registry::publish_handle("folded", button);
    window.press("folded", PointerButton::Primary);
    assert!(handle_at("p:back").is_some(), "the drop-down holds the way back too");
    assert_eq!(window.click("p:about"), ["p:about"]);
}

#[test]
fn escape_goes_back_unless_a_menu_is_open_or_the_host_reads_the_key() {
    for size in [WIDE, NARROW] {
        let mut window = Window::open(size, || sample_page(true, 0, 0));
        window.key(Key::Escape);
        assert_eq!(window.chosen, ["back"], "{size:?}");
    }
    let mut menu = Window::open(WIDE, || sample_page(true, 1, 0));
    menu.press("p:recent:0", PointerButton::Secondary);
    menu.key(Key::Escape);
    assert!(menu.chosen.is_empty(), "the key closed the menu");
    let mut hosts = Window::open(WIDE, || {
        let mut page = sample_page(true, 0, 0);
        page.back.as_mut().unwrap().escape = false;
        page
    });
    hosts.key(Key::Escape);
    assert!(hosts.chosen.is_empty() && handle_at("p:back").is_some());
}

#[test]
fn tab_brings_what_it_reaches_into_view() {
    let mut window = Window::open(vec2(1000.0, 420.0), || sample_page(false, 4, 0));
    let last = "p:sample:4";
    assert!(rect_of(last).is_none_or(|rect| rect.top() > 420.0), "the samples start below the window");
    // Two rail entries, two cards, four recent files and five samples.
    for _ in 0..13 {
        window.key(Key::Tab);
    }
    for _ in 0..12 {
        window.pass(Vec::new());
    }
    let rect = rect_of(last).unwrap();
    assert!(rect.top() >= 0.0 && rect.bottom() <= 420.0, "{rect:?}");
}

#[test]
fn the_samples_of_a_row_share_their_top_and_foot() {
    let _window = Window::open(vec2(1400.0, 1300.0), || sample_page(true, 0, 0));
    let first = rect_of("p:sample:0").unwrap();
    let long = rect_of("p:sample:1").unwrap();
    assert_eq!((first.top(), first.bottom()), (long.top(), long.bottom()));
    assert!(long.height() > 200.0, "the long description is given its lines: {long:?}");
    assert_eq!(super::samples::columns(100.0, 5), (1, 100.0), "a card never outgrows the page");
    assert_eq!(super::samples::columns(5_000.0, 2).0, 2);
}
