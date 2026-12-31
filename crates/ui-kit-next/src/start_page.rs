// SPDX-License-Identifier: MIT OR Apache-2.0
//! Responsive File / Start page shell built on Nodalia Design's engineering and office islands.

mod recovery;
mod sections;

use std::borrow::Cow;

use egui::{CursorIcon, Frame, Key, Margin, Modifiers, Painter, Rect, Response, ScrollArea, Stroke, StrokeKind, TextureId, Ui};
use nodalia_theme::engineering::{self as eng, home};
use torno_theme::{Tokens, ndl};
use torno_ui_registry::{publish_handle, publish_rect};

use crate::{BackingTooltipExt as _, Container, Icon, Menu, MenuItem, Surface, Text};

/// Borrowed or owned display text passed by the host.
pub type Label<'a> = Cow<'a, str>;

/// Breakpoint below which the two-island layout folds the rail into a top dropdown.
const TWO_ISLANDS: f32 = 640.0;
const NARROW_PAD: i8 = 14;
const CARD_RADIUS: f32 = eng::layout::ISLAND_RADIUS;

/// Full plain-data description of a File / Start screen rendered by [`show`].
pub struct Page<'a, A> {
    pub id: &'a str,
    pub name: Label<'a>,
    pub interactive: bool,
    pub back: Option<Back<'a, A>>,
    pub rail: Vec<RailItem<'a, A>>,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    pub error: Option<Label<'a>>,
    pub body: Body<'a, A>,
}

/// Back-to-document action shown at the top of the rail and triggered by Escape.
pub struct Back<'a, A> {
    pub template: Label<'a>,
    pub document: Label<'a>,
    pub shortcut: Label<'a>,
    pub chosen: A,
    pub escape: bool,
}

/// One line of the start page's navigation rail. What follows the last separator sits at its foot.
pub enum RailItem<'a, A> {
    Entry(RailEntry<'a, A>),
    /// The name of the rows after it.
    Heading(Label<'a>),
    App(RailApp<'a, A>),
    Separator,
}

/// Another app that can be opened from the rail, with its own icon.
pub struct RailApp<'a, A> {
    pub id: Label<'a>,
    pub name: Label<'a>,
    pub icon: Option<TextureId>,
    pub chosen: A,
}

/// Interactive section button inside the navigation rail or narrow dropdown.
pub struct RailEntry<'a, A> {
    pub id: Label<'a>,
    pub label: Label<'a>,
    pub icon: &'a str,
    pub shortcut: Label<'a>,
    pub selected: bool,
    pub enabled: bool,
    pub chosen: A,
}

/// Active body content of the start page.
pub enum Body<'a, A> {
    Start(Box<Start<'a, A>>),
    Tiles(Tiles<'a, A>),
    Reviews(Reviews<'a, A>),
}

/// Start section body: an optional recovery banner, what can be started, recents, samples and the
/// files of the other apps.
pub struct Start<'a, A> {
    pub banner: Option<Banner<'a, A>>,
    pub actions_title: Label<'a>,
    /// Chosen beside the title: the units of what is started.
    pub actions_choice: Option<Choice<'a, A>>,
    pub actions: Tiles<'a, A>,
    pub recent_title: Label<'a>,
    pub recent_choice: Option<Choice<'a, A>>,
    /// Recents as rows instead of cards with their picture.
    pub recent_rows: bool,
    pub recent_empty: Label<'a>,
    pub recent: Vec<Recent<'a, A>>,
    pub samples_title: Label<'a>,
    pub samples: Vec<Sample<'a, A>>,
    pub files_title: Label<'a>,
    pub files: Vec<File<'a, A>>,
}

/// Exclusive choices in words at the end of a title's row.
pub struct Choice<'a, A> {
    /// The id of the chosen one.
    pub current: Label<'a>,
    /// `(id, words, value)` of each; the ids are the handles published.
    pub options: Vec<(Label<'a>, Label<'a>, A)>,
}

/// A file of another app.
pub struct File<'a, A> {
    pub app: Option<TextureId>,
    pub name: Label<'a>,
    pub place: Label<'a>,
    pub when: Label<'a>,
    pub note: Label<'a>,
    pub chosen: A,
}

/// Wrapping grid of action tiles.
pub struct Tiles<'a, A> {
    pub tiles: Vec<Tile<'a, A>>,
}

/// Single action tile card (e.g. a new part, an export format).
pub struct Tile<'a, A> {
    pub id: Label<'a>,
    pub icon: &'a str,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    pub chosen: A,
}

/// Recovery warning banner displayed above start-page actions.
pub struct Banner<'a, A> {
    pub title: Label<'a>,
    pub before_filename: Label<'a>,
    pub filename: Label<'a>,
    pub after_filename: Label<'a>,
    pub recover: (Label<'a>, A),
    pub discard: Option<(Label<'a>, A)>,
}

/// Recent document row with optional thumbnail, security tooltip, and right-click menu.
pub struct Recent<'a, A> {
    pub title: Label<'a>,
    /// What its card says under the name; a row has a column for each part.
    pub detail: Label<'a>,
    pub path: Label<'a>,
    pub when: Label<'a>,
    pub kind: Label<'a>,
    pub security: Option<Label<'a>>,
    pub thumbnail: Option<TextureId>,
    pub thumbnail_failed: bool,
    pub chosen: A,
    pub menu: Vec<MenuEntry<'a, A>>,
}

/// Context-menu action attached to a [`Recent`] document row.
pub struct MenuEntry<'a, A> {
    pub label: Label<'a>,
    pub icon: Icon<'a>,
    pub chosen: A,
}

/// Sample document card with optional preview texture or icon fallback.
pub struct Sample<'a, A> {
    pub title: Label<'a>,
    pub description: Label<'a>,
    pub icon: &'a str,
    pub thumbnail: Option<TextureId>,
    pub chosen: A,
}

/// List of recoverable documents shown on the Recovery section.
pub struct Reviews<'a, A> {
    pub empty: Label<'a>,
    pub items: Vec<Review<'a, A>>,
}

/// Single recoverable document review row.
pub struct Review<'a, A> {
    pub title: Label<'a>,
    pub detail: Label<'a>,
    pub recover: (Label<'a>, A),
    pub discard: (Label<'a>, A),
}

struct Kit<'a> {
    pub id: &'a str,
    pub look: eng::Look,
}

impl Kit<'_> {
    fn publish(&self, id: &str, response: &Response, radius: f32) {
        publish_handle(id, response.rect.center());
        publish_rect(id, response.rect);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            let focus = ndl::c(self.look.palette.border_focus);
            response.ctx.layer_painter(response.layer_id).rect_stroke(response.rect, radius, Stroke::new(1.0, focus), StrokeKind::Inside);
        }
        if response.enabled() && response.hovered() {
            response.ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
    }
}

/// Renders the full File / Start page and returns the host value of whichever action was chosen.
pub fn show<A>(ui: &mut Ui, page: Page<'_, A>) -> Option<A> {
    let look = eng::Look::new(ndl::palette(torno_theme::is_dark()));
    let kit = Kit { id: page.id, look };
    let window = Container::new(ui.ctx(), Surface::Viewport);
    let frame = window.edge_frame(Tokens::get().file_background);
    let interactive = page.interactive;

    Container::show_central(ui, window.central(), frame, |ui| ui.add_enabled_ui(interactive, |ui| layout(ui, &kit, page)).inner).inner
}

fn layout<A>(ui: &mut Ui, kit: &Kit<'_>, page: Page<'_, A>) -> Option<A> {
    let whole = ui.available_rect_before_wrap();
    publish_rect(&format!("{}:page", kit.id), whole);

    let Page { interactive, back, rail, title, hint, error, body, name, .. } = page;

    if interactive
        && back.as_ref().is_some_and(|b| b.escape)
        && !egui::Popup::is_any_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        return back.map(|b| b.chosen);
    }

    let mut section_choice = None;
    let content = |ui: &mut Ui| section_choice = draw_page_content(ui, kit, &title, &hint, error.as_deref(), body);
    let navigation_choice = if whole.width() < TWO_ISLANDS {
        let nav = sections::drop_down(ui, kit, &name, back, rail);
        let margin = Margin { left: NARROW_PAD, right: NARROW_PAD, top: 6, bottom: NARROW_PAD };
        ScrollArea::vertical().id_salt("home_narrow").auto_shrink([false, false]).show(ui, |ui| {
            Frame::NONE.inner_margin(margin).show(ui, content);
        });
        nav
    } else {
        sections::island(ui, kit, back, rail, content)
    };

    section_choice.or(navigation_choice)
}

fn draw_page_content<A>(ui: &mut Ui, kit: &Kit<'_>, title: &str, hint: &str, error: Option<&str>, body: Body<'_, A>) -> Option<A> {
    home::greeting(ui, &kit.look, title, hint);

    if let Some(message) = error {
        crate::text(ui, message, Text::Error(&format!("{}_status", kit.id)));
        ui.add_space(12.0);
    }

    match body {
        Body::Start(start) => draw_start(ui, kit, *start),
        Body::Tiles(tiles) => draw_tiles(ui, kit, tiles),
        Body::Reviews(reviews) => recovery::reviews(ui, kit, reviews),
    }
}

fn draw_start<A>(ui: &mut Ui, kit: &Kit<'_>, start: Start<'_, A>) -> Option<A> {
    let look = &kit.look;
    let Start { banner, actions, recent, samples, files, .. } = start;
    let mut picked = banner.and_then(|b| {
        let picked = recovery::banner(ui, kit, b);
        ui.add_space(22.0);
        picked
    });

    let mut switched = None;
    let begun =
        home::section(ui, look, &start.actions_title, |ui| switched = draw_choice(ui, kit, start.actions_choice), |ui| draw_tiles(ui, kit, actions));
    picked = picked.or(switched).or(begun);

    let mut switched = None;
    let reopened = home::section(
        ui,
        look,
        &start.recent_title,
        |ui| switched = draw_choice(ui, kit, start.recent_choice),
        |ui| draw_recent(ui, kit, &start.recent_empty, start.recent_rows, recent),
    );
    picked = picked.or(switched).or(reopened);

    if !files.is_empty() {
        let opened = home::section(ui, look, &start.files_title, |_| (), |ui| draw_files(ui, kit, files));
        picked = picked.or(opened);
    }
    if !samples.is_empty() {
        let sampled = home::section(ui, look, &start.samples_title, |_| (), |ui| draw_samples(ui, kit, samples));
        picked = picked.or(sampled);
    }
    picked
}

fn draw_choice<A>(ui: &mut Ui, kit: &Kit<'_>, choice: Option<Choice<'_, A>>) -> Option<A> {
    let Choice { current, options } = choice?;
    let words: Vec<(&str, &str)> = options.iter().map(|(id, text, _)| (id.as_ref(), text.as_ref())).collect();
    let picked = home::switch(ui, &kit.look, &current, &words, |id, response| kit.publish(id, response, 6.0))?.to_owned();
    options.into_iter().find(|(id, ..)| *id == picked).map(|(.., chosen)| chosen)
}

fn draw_tiles<A>(ui: &mut Ui, kit: &Kit<'_>, tiles: Tiles<'_, A>) -> Option<A> {
    let art: Vec<_> = tiles.tiles.iter().map(|t| |painter: &Painter, rect: Rect| Icon::Kit(t.icon).paint(painter, rect, 1.0)).collect();
    let faces: Vec<home::Start<'_>> =
        tiles.tiles.iter().zip(&art).map(|(t, art)| home::Start { art, name: t.title.as_ref(), detail: t.hint.as_ref() }).collect();
    let picked = home::starts(ui, &kit.look, &faces, |index, response| {
        if let Some(tile) = tiles.tiles.get(index) {
            kit.publish(&tile.id, response, CARD_RADIUS);
        }
    });
    picked.and_then(|index| tiles.tiles.into_iter().nth(index).map(|t| t.chosen))
}

fn draw_recent<A>(ui: &mut Ui, kit: &Kit<'_>, empty: &str, rows: bool, recent: Vec<Recent<'_, A>>) -> Option<A> {
    if recent.is_empty() {
        crate::text(ui, empty, Text::Hint(&format!("{}_empty", kit.id)));
        return None;
    }
    let mut menu_choice: Option<(usize, usize)> = None;
    let on_item = |index: usize, response: &Response| {
        kit.publish(&format!("{}:recent:{index}", kit.id), response, CARD_RADIUS);
        let Some(row) = recent.get(index) else { return };
        if let Some(signer) = row.security.as_deref() {
            response.clone().backing_on_hover_text(signer);
        }
        if !row.menu.is_empty() {
            Menu::context(response, |ui| {
                for (entry_idx, choice) in row.menu.iter().enumerate() {
                    if MenuItem::new(&choice.label, &choice.label, choice.icon).show(ui).clicked() {
                        menu_choice = Some((index, entry_idx));
                        ui.close();
                    }
                }
            });
        }
    };
    let opened = if rows {
        let faces: Vec<home::File<'_>> = recent
            .iter()
            .map(|row| home::File { app: row.thumbnail, name: &row.title, place: &row.path, when: &row.when, note: &row.kind })
            .collect();
        home::files(ui, &kit.look, &faces, on_item)
    } else {
        let faces: Vec<home::Document<'_>> = recent
            .iter()
            .map(|row| home::Document {
                name: &row.title,
                detail: &row.detail,
                picture: row.thumbnail,
                icon: if row.thumbnail_failed { "error" } else { "cube" },
                app: None,
            })
            .collect();
        home::documents(ui, &kit.look, &faces, on_item)
    };

    if let Some((row_idx, entry_idx)) = menu_choice {
        return recent.into_iter().nth(row_idx).and_then(|row| row.menu.into_iter().nth(entry_idx).map(|e| e.chosen));
    }
    opened.and_then(|index| recent.into_iter().nth(index).map(|row| row.chosen))
}

fn draw_samples<A>(ui: &mut Ui, kit: &Kit<'_>, samples: Vec<Sample<'_, A>>) -> Option<A> {
    let faces: Vec<home::Document<'_>> =
        samples.iter().map(|s| home::Document { name: &s.title, detail: &s.description, picture: s.thumbnail, icon: s.icon, app: None }).collect();
    let picked = home::documents(ui, &kit.look, &faces, |index, response| {
        kit.publish(&format!("{}:sample:{index}", kit.id), response, CARD_RADIUS);
        if let Some(sample) = samples.get(index) {
            response.clone().backing_on_hover_text(sample.description.as_ref());
        }
    });
    picked.and_then(|index| samples.into_iter().nth(index).map(|s| s.chosen))
}

fn draw_files<A>(ui: &mut Ui, kit: &Kit<'_>, files: Vec<File<'_, A>>) -> Option<A> {
    let faces: Vec<home::File<'_>> =
        files.iter().map(|f| home::File { app: f.app, name: &f.name, place: &f.place, when: &f.when, note: &f.note }).collect();
    let picked = home::files(ui, &kit.look, &faces, |index, response| kit.publish(&format!("{}:file:{index}", kit.id), response, 7.0));
    picked.and_then(|index| files.into_iter().nth(index).map(|f| f.chosen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{context, raw_frame};
    use egui::{Event, PointerButton, Pos2, Rect, Vec2, vec2};
    use torno_ui_registry::{handle_at, rect_of};

    const WIDE: Vec2 = vec2(1400.0, 900.0);
    const NARROW: Vec2 = vec2(420.0, 800.0);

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
        let tile =
            |name: &'static str| Tile { id: name.into(), icon: "new", title: name.into(), hint: "Millimetres".into(), chosen: name.to_owned() };
        let row = |index: usize| Recent {
            title: format!("plate-{index}.tor").into(),
            detail: "Yesterday · ~/Designs".into(),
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
        let choice = |current: &'static str, other: &'static str| Choice {
            current: current.into(),
            options: [current, other].map(|id| (id.into(), id.into(), id.to_owned())).into(),
        };
        let banner = Banner {
            title: "Recovered".into(),
            before_filename: " · ".into(),
            filename: "lid.tor".into(),
            after_filename: " · just now".into(),
            recover: ("Recover".into(), "recover".to_owned()),
            discard: (damaged == 1).then(|| ("Discard".into(), "discard".to_owned())),
        };
        Page {
            id: "p",
            name: "File".into(),
            interactive: true,
            back: with_design.then(|| Back {
                template: "Back to {name}".into(),
                document: "Plate".into(),
                shortcut: "Esc".into(),
                chosen: "back".to_owned(),
                escape: true,
            }),
            rail: vec![
                entry("p:start", true),
                entry("p:save", false),
                RailItem::Heading("Suite".into()),
                RailItem::App(RailApp { id: "p:app:abaco".into(), name: "Ábaco".into(), icon: None, chosen: "abaco".to_owned() }),
                RailItem::Separator,
                entry("p:about", true),
            ],
            title: "Start".into(),
            hint: "".into(),
            error: None,
            body: Body::Start(Box::new(Start {
                banner: (damaged > 0).then_some(banner),
                actions_title: "New".into(),
                actions_choice: Some(choice("p:unit:mm", "p:unit:in")),
                actions: Tiles { tiles: vec![tile("p:metric"), tile("p:inches")] },
                recent_title: "Recent".into(),
                recent_choice: Some(choice("p:recents:cards", "p:recents:rows")),
                recent_rows: false,
                recent_empty: "Nothing yet".into(),
                recent: (0..recent).map(row).collect(),
                samples_title: "Samples".into(),
                samples: (0..5).map(sample).collect(),
                files_title: "From the suite".into(),
                files: vec![File {
                    app: None,
                    name: "shaft.abaco".into(),
                    place: "~/Designs".into(),
                    when: "Yesterday".into(),
                    note: "Ábaco".into(),
                    chosen: "file 0".to_owned(),
                }],
            })),
        }
    }

    struct Harness<F> {
        ctx: egui::Context,
        size: Vec2,
        describe: F,
        time: f64,
        chosen: Vec<String>,
    }

    impl<F: Fn() -> Page<'static, String>> Harness<F> {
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
        let tall = vec2(1400.0, 1700.0);
        for (id, value) in [
            ("p:metric", "p:metric"),
            ("p:inches", "p:inches"),
            ("p:back", "back"),
            ("p:about", "p:about"),
            ("p:recent:1", "recent 1"),
            ("p:sample:4", "sample 4"),
            ("p:file:0", "file 0"),
            ("p:app:abaco", "abaco"),
            ("p:unit:in", "p:unit:in"),
            ("p:recents:rows", "p:recents:rows"),
            ("p:recovery:recover", "recover"),
            ("p:recovery:discard", "discard"),
        ] {
            let mut window = Harness::open(tall, || sample_page(true, 2, 1));
            assert_eq!(window.click(id), [value], "{id}");
        }
    }

    #[test]
    fn a_recent_rows_menu_acts_on_that_row() {
        let mut window = Harness::open(WIDE, || sample_page(true, 3, 0));
        window.press("p:recent:2", PointerButton::Secondary);
        assert_eq!(window.click("menu:Forget"), ["forget 2"]);
    }

    #[test]
    fn recents_as_rows_open_and_keep_their_menu() {
        let rows = || {
            let mut page = sample_page(true, 3, 0);
            if let Body::Start(start) = &mut page.body {
                start.recent_rows = true;
            }
            page
        };
        let mut window = Harness::open(WIDE, rows);
        let row = rect_of("p:recent:0").expect("first row");
        assert!(row.width() > 6.0 * row.height(), "a row, not a card: {row:?}");
        assert_eq!(window.click("p:recent:1"), ["recent 1"]);
        window.press("p:recent:2", PointerButton::Secondary);
        assert_eq!(window.click("menu:Forget").last().map(String::as_str), Some("forget 2"));
    }

    #[test]
    fn an_entry_that_cannot_be_used_and_a_way_back_to_nothing_are_left_out() {
        let _window = Harness::open(WIDE, || sample_page(false, 0, 2));
        assert!(handle_at("p:about").is_some());
        assert!(handle_at("p:save").is_none());
        assert!(handle_at("p:back").is_none());
        assert!(handle_at("p:recovery:discard").is_none());
    }

    #[test]
    fn a_narrow_window_keeps_the_page_and_folds_the_sections_into_a_drop_down() {
        let mut window = Harness::open(NARROW, || sample_page(true, 2, 1));
        let whole = rect_of("p:page").expect("page rect");
        for id in ["p:metric", "p:inches", "p:recovery:recover", "p:recovery:discard", "p:recent:0"] {
            let rect = rect_of(id).unwrap_or_else(|| panic!("{id} is missing"));
            assert!(whole.x_range().contains(rect.left()) && whole.x_range().contains(rect.right()));
        }
        assert!(handle_at("p:about").is_none());
        let button = Pos2::new(whole.center().x, whole.top() + 22.0);
        torno_ui_registry::publish_handle("folded", button);
        window.press("folded", PointerButton::Primary);
        assert!(handle_at("p:back").is_some());
        assert_eq!(window.click("p:about"), ["p:about"]);
    }

    #[test]
    fn escape_goes_back_unless_a_menu_is_open_or_the_host_reads_the_key() {
        for size in [WIDE, NARROW] {
            let mut window = Harness::open(size, || sample_page(true, 0, 0));
            window.key(Key::Escape);
            assert_eq!(window.chosen, ["back"], "{size:?}");
        }
        let mut menu = Harness::open(WIDE, || sample_page(true, 1, 0));
        menu.press("p:recent:0", PointerButton::Secondary);
        menu.key(Key::Escape);
        assert!(menu.chosen.is_empty());
        let mut hosts = Harness::open(WIDE, || {
            let mut page = sample_page(true, 0, 0);
            if let Some(back) = page.back.as_mut() {
                back.escape = false;
            }
            page
        });
        hosts.key(Key::Escape);
        assert!(hosts.chosen.is_empty() && handle_at("p:back").is_some());
    }

    #[test]
    fn tab_brings_what_it_reaches_into_view() {
        let mut window = Harness::open(vec2(1000.0, 420.0), || sample_page(false, 4, 0));
        let last = "p:sample:4";
        assert!(rect_of(last).is_none_or(|rect| rect.top() > 420.0));
        for _ in 0..40 {
            window.key(Key::Tab);
            if rect_of(last).is_some_and(|rect| rect.bottom() <= 420.0) {
                break;
            }
        }
        for _ in 0..12 {
            window.pass(Vec::new());
        }
        let rect = rect_of(last).expect("last sample rect");
        assert!(rect.top() >= 0.0 && rect.bottom() <= 420.0, "{rect:?}");
    }

    #[test]
    fn the_samples_of_a_row_share_their_top_and_foot() {
        let _window = Harness::open(vec2(1400.0, 1700.0), || sample_page(true, 0, 0));
        let first = rect_of("p:sample:0").expect("sample 0");
        let long = rect_of("p:sample:1").expect("sample 1");
        assert_eq!((first.top(), first.bottom()), (long.top(), long.bottom()));
    }
}
