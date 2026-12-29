// SPDX-License-Identifier: MIT OR Apache-2.0
//! Responsive File / Start page shell built on Nodalia Design's engineering and office islands.

mod recovery;
mod samples;
mod sections;

use std::borrow::Cow;

use egui::{CursorIcon, Frame, Key, Margin, Modifiers, Response, RichText, ScrollArea, Stroke, StrokeKind, TextureId, Ui, Vec2};
use nodalia_theme::{engineering as eng, office};
use torno_theme::{Tokens, ndl};
use torno_ui_registry::{publish_handle, publish_rect};

use crate::{BackingTooltipExt as _, Container, Icon, Menu, MenuItem, Surface, Text};

/// Borrowed or owned display text passed by the host.
pub type Label<'a> = Cow<'a, str>;

/// Shared height of a start-action card in points.
pub const CARD_HEIGHT: f32 = eng::START_CARD.y;

/// Breakpoint below which the two-island layout folds the rail into a top dropdown.
const TWO_ISLANDS: f32 = 640.0;

/// Full plain-data description of a File / Start screen rendered by [`show`].
pub struct Page<'a, A> {
    pub id: &'a str,
    pub name: Label<'a>,
    pub interactive: bool,
    pub header: Option<Header<'a>>,
    pub back: Option<Back<'a, A>>,
    pub rail: Vec<RailItem<'a, A>>,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    pub error: Option<Label<'a>>,
    pub body: Body<'a, A>,
}

/// Optional branded app header shown at the top of the start section.
pub struct Header<'a> {
    pub icon: Option<TextureId>,
    pub app: Label<'a>,
    pub caption: Label<'a>,
}

/// Back-to-document action shown at the top of the rail and triggered by Escape.
pub struct Back<'a, A> {
    pub template: Label<'a>,
    pub document: Label<'a>,
    pub shortcut: Label<'a>,
    pub chosen: A,
    pub escape: bool,
}

/// One entry or separator in the start page's navigation rail.
pub enum RailItem<'a, A> {
    Entry(RailEntry<'a, A>),
    Separator,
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

/// Start section body combining optional recovery banner, new-document tiles, recents, and samples.
pub struct Start<'a, A> {
    pub banner: Option<Banner<'a, A>>,
    pub actions_title: Label<'a>,
    pub actions: Tiles<'a, A>,
    pub recent_title: Label<'a>,
    pub recent_empty: Label<'a>,
    pub recent: Vec<Recent<'a, A>>,
    pub samples_title: Label<'a>,
    pub samples: Vec<Sample<'a, A>>,
}

/// Wrapping grid of action tiles.
pub struct Tiles<'a, A> {
    pub tiles: Vec<Tile<'a, A>>,
}

/// Single action tile card (e.g. New Metric, New Inches, Export format).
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
    pub path: Label<'a>,
    pub when: Label<'a>,
    pub kind: Label<'a>,
    pub security: Option<Label<'a>>,
    pub thumbnail: Option<(TextureId, Vec2)>,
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
    pub thumbnail: Option<(TextureId, Vec2)>,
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
    pub home: office::Look,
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
    let home = eng::home_look(&look);
    let kit = Kit { id: page.id, look, home };
    let window = Container::new(ui.ctx(), Surface::Viewport);
    let frame = window.edge_frame(Tokens::get().file_background);
    let interactive = page.interactive;

    Container::show_central(ui, window.central(), frame, |ui| ui.add_enabled_ui(interactive, |ui| layout(ui, &kit, page)).inner).inner
}

fn layout<A>(ui: &mut Ui, kit: &Kit<'_>, page: Page<'_, A>) -> Option<A> {
    let whole = ui.available_rect_before_wrap();
    publish_rect(&format!("{}:page", kit.id), whole);

    let Page { interactive, header, back, rail, title, hint, error, body, name, .. } = page;

    if interactive
        && back.as_ref().is_some_and(|b| b.escape)
        && !egui::Popup::is_any_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        return back.map(|b| b.chosen);
    }

    let mut section_choice = None;
    let navigation_choice = if whole.width() < TWO_ISLANDS {
        let nav = sections::drop_down(ui, kit, &name, back, rail);
        let p = &kit.look.palette;
        let gap = office::GAP as i8;
        let island_frame = Frame::NONE
            .fill(ndl::c(p.surface_panel))
            .corner_radius(16)
            .outer_margin(Margin { left: gap, right: gap, top: 0, bottom: gap })
            .inner_margin(Margin::symmetric(18, 0));
        Container::show_backing(ui, island_frame, |ui| {
            ScrollArea::vertical().id_salt("home_narrow").auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(18.0);
                section_choice = draw_page_content(ui, kit, header, &title, &hint, error.as_deref(), body);
                ui.add_space(6.0);
            });
        });
        nav
    } else {
        sections::island(ui, kit, back, rail, |ui| {
            section_choice = draw_page_content(ui, kit, header, &title, &hint, error.as_deref(), body);
        })
    };

    section_choice.or(navigation_choice)
}

fn draw_page_content<A>(
    ui: &mut Ui,
    kit: &Kit<'_>,
    header: Option<Header<'_>>,
    title: &str,
    hint: &str,
    error: Option<&str>,
    body: Body<'_, A>,
) -> Option<A> {
    if let Some(h) = header {
        eng::home_header(ui, &kit.look, h.icon, &h.app, &h.caption);
    } else {
        ui.label(RichText::new(title).font(eng::page_title()).color(ndl::c(kit.look.palette.text_primary)));
        ui.add_space(4.0);
        office::hint(ui, &kit.home, hint);
        ui.add_space(22.0);
    }

    if let Some(message) = error {
        crate::text(ui, message, Text::Error(&format!("{}_status", kit.id)));
        ui.add_space(12.0);
    }

    match body {
        Body::Start(start) => {
            let Start { banner, actions_title, actions, recent_title, recent_empty, recent, samples_title, samples } = *start;
            let restored = banner.and_then(|b| {
                let picked = recovery::banner(ui, kit, b);
                ui.add_space(22.0);
                picked
            });
            let begun = office::section(ui, &kit.home, &actions_title, |ui| draw_tiles(ui, kit, actions));
            let reopened = office::section(ui, &kit.home, &recent_title, |ui| draw_recent(ui, kit, &recent_empty, recent));
            let sampled = office::section(ui, &kit.home, &samples_title, |ui| samples::show(ui, kit, samples));
            restored.or(begun).or(reopened).or(sampled)
        }
        Body::Tiles(tiles) => draw_tiles(ui, kit, tiles),
        Body::Reviews(reviews) => recovery::reviews(ui, kit, reviews),
    }
}

fn draw_tiles<A>(ui: &mut Ui, kit: &Kit<'_>, tiles: Tiles<'_, A>) -> Option<A> {
    let faces: Vec<eng::StartCard<'_>> =
        tiles.tiles.iter().map(|t| eng::StartCard { icon: t.icon, name: t.title.as_ref(), detail: t.hint.as_ref() }).collect();
    let picked = eng::start_cards_with(ui, &kit.look, &faces, |index, response| {
        if let Some(tile) = tiles.tiles.get(index) {
            kit.publish(&tile.id, response, 14.0);
        }
    });
    picked.and_then(|index| tiles.tiles.into_iter().nth(index).map(|t| t.chosen))
}

fn draw_recent<A>(ui: &mut Ui, kit: &Kit<'_>, empty: &str, recent: Vec<Recent<'_, A>>) -> Option<A> {
    let folders: Vec<String> =
        recent.iter().map(|row| if row.kind.is_empty() { row.path.as_ref().to_owned() } else { format!("{} · {}", row.path, row.kind) }).collect();
    let faces: Vec<eng::RecentDocument<'_>> = recent
        .iter()
        .zip(folders.iter())
        .map(|(row, folder)| eng::RecentDocument {
            name: row.title.as_ref(),
            folder: folder.as_str(),
            when: row.when.as_ref(),
            icon: if row.thumbnail_failed { "error" } else { "cube" },
            thumbnail: row.thumbnail.map(|(tex, _)| tex),
        })
        .collect();

    let mut menu_choice: Option<(usize, usize)> = None;
    let opened = eng::recent_documents_with(ui, &kit.look, &faces, empty, |index, response| {
        kit.publish(&format!("{}:recent:{index}", kit.id), response, 12.0);
        if let Some(row) = recent.get(index) {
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
        }
    });

    if let Some((row_idx, entry_idx)) = menu_choice {
        return recent.into_iter().nth(row_idx).and_then(|row| row.menu.into_iter().nth(entry_idx).map(|e| e.chosen));
    }
    opened.and_then(|index| recent.into_iter().nth(index).map(|row| row.chosen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{context, raw_frame};
    use egui::{Event, PointerButton, Pos2, Rect, vec2};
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
        for _ in 0..13 {
            window.key(Key::Tab);
        }
        for _ in 0..12 {
            window.pass(Vec::new());
        }
        let rect = rect_of(last).expect("last sample rect");
        assert!(rect.top() >= 0.0 && rect.bottom() <= 420.0, "{rect:?}");
    }

    #[test]
    fn the_samples_of_a_row_share_their_top_and_foot() {
        let _window = Harness::open(vec2(1400.0, 1300.0), || sample_page(true, 0, 0));
        let first = rect_of("p:sample:0").expect("sample 0");
        let long = rect_of("p:sample:1").expect("sample 1");
        assert_eq!((first.top(), first.bottom()), (long.top(), long.bottom()));
        assert!(long.height() > 200.0);
        assert_eq!(samples::columns(100.0, 5), (1, 100.0));
        assert_eq!(samples::columns(5_000.0, 2).0, 2);
    }
}
