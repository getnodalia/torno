//! Home, the screen Torno opens on and the one File returns to.
//!
//! It is the engineering suite's Home: the sections in an island on the left, the section being
//! read in an island beside it. A window too narrow for both keeps the reading island and folds
//! the sections into a drop-down above it, so there is one design at every size.
//!
//! The host describes the page as data and tags each thing a person can choose with a value of
//! its own type `A`. [`show`] draws the page and hands back the value that was chosen.
//!
//! Everything clickable is published for tests and agents. With the page's id as `home`:
//! `home:page`, `home:back`, `home:recent:0`, `home:sample:0`, `home:recovery:recover`,
//! `home:recovery:0:discard`; rail entries and tiles go by the id the host gave them.
use crate::{Container, Icon, Surface};
use nodalia_theme::{engineering as eng, icons as ndl_icons, office};
use std::borrow::Cow;
use torno_theme::{Tokens, ndl};

mod recovery;
mod samples;
mod sections;
#[cfg(test)]
mod tests;

/// Words from the host, borrowed or made for this frame.
pub type Label<'a> = Cow<'a, str>;

/// Height of a start card.
pub const CARD_HEIGHT: f32 = eng::START_CARD.y;

/// The narrowest window that shows the two islands side by side.
const TWO_ISLANDS: f32 = 640.0;

pub struct Page<'a, A> {
    /// Leads the id of everything the page publishes.
    pub id: &'a str,
    /// What the drop-down of sections is called in a narrow window.
    pub name: Label<'a>,
    /// Off while something else, such as a file picker, has the person's attention.
    pub interactive: bool,
    /// Opens the page in place of `title` and `hint`: the start section has it, the others don't.
    pub header: Option<Header<'a>>,
    /// The way back to the open design, when there is one.
    pub back: Option<Back<'a, A>>,
    pub rail: Vec<RailItem<'a, A>>,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    /// Something went wrong; said above the section.
    pub error: Option<Label<'a>>,
    pub body: Body<'a, A>,
}

pub struct Header<'a> {
    pub icon: Option<egui::TextureId>,
    pub app: Label<'a>,
    /// A line under the name: the version.
    pub caption: Label<'a>,
}

pub struct Back<'a, A> {
    /// The row's words, `{name}` standing for the design.
    pub template: Label<'a>,
    pub document: Label<'a>,
    pub shortcut: Label<'a>,
    pub chosen: A,
    /// Whether Escape means this row. A host with windows of its own over the page says no and
    /// reads the key itself.
    pub escape: bool,
}

pub enum RailItem<'a, A> {
    Entry(RailEntry<'a, A>),
    /// The entries after the last one sit at the foot of the island.
    Separator,
}

pub struct RailEntry<'a, A> {
    pub id: Label<'a>,
    pub label: Label<'a>,
    /// A Nodalia Design icon.
    pub icon: &'a str,
    /// Shown where there is room for it, in the drop-down.
    pub shortcut: Label<'a>,
    pub selected: bool,
    /// An entry that cannot be used is left out rather than drawn dead.
    pub enabled: bool,
    pub chosen: A,
}

pub enum Body<'a, A> {
    Start(Box<Start<'a, A>>),
    Tiles(Tiles<'a, A>),
    Reviews(Reviews<'a, A>),
}

/// The first section: ways to start, what was open lately and the samples.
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

pub struct Tiles<'a, A> {
    pub tiles: Vec<Tile<'a, A>>,
}

pub struct Tile<'a, A> {
    pub id: Label<'a>,
    /// A Nodalia Design icon.
    pub icon: &'a str,
    pub title: Label<'a>,
    pub hint: Label<'a>,
    pub chosen: A,
}

/// Work that a crash left behind, offered above the start section.
pub struct Banner<'a, A> {
    pub title: Label<'a>,
    pub before_filename: Label<'a>,
    pub filename: Label<'a>,
    pub after_filename: Label<'a>,
    pub recover: (Label<'a>, A),
    /// Only when the banner is about a single design.
    pub discard: Option<(Label<'a>, A)>,
}

pub struct Recent<'a, A> {
    pub title: Label<'a>,
    pub path: Label<'a>,
    pub when: Label<'a>,
    pub kind: Label<'a>,
    /// Who signed the file, said on hover.
    pub security: Option<Label<'a>>,
    pub thumbnail: Option<(egui::TextureId, egui::Vec2)>,
    /// There will be no picture, as opposed to not yet.
    pub thumbnail_failed: bool,
    pub chosen: A,
    /// What a right click on the row offers.
    pub menu: Vec<MenuEntry<'a, A>>,
}

pub struct MenuEntry<'a, A> {
    pub label: Label<'a>,
    pub icon: Icon<'a>,
    pub chosen: A,
}

pub struct Sample<'a, A> {
    pub title: Label<'a>,
    pub description: Label<'a>,
    /// The Nodalia Design icon that stands in until there is a picture.
    pub icon: &'a str,
    pub thumbnail: Option<(egui::TextureId, egui::Vec2)>,
    pub chosen: A,
}

/// Every design a crash left behind.
pub struct Reviews<'a, A> {
    pub empty: Label<'a>,
    pub items: Vec<Review<'a, A>>,
}

pub struct Review<'a, A> {
    pub title: Label<'a>,
    pub detail: Label<'a>,
    pub recover: (Label<'a>, A),
    pub discard: (Label<'a>, A),
}

/// What the page's parts draw with and publish under.
struct Kit<'a> {
    id: &'a str,
    look: eng::Look,
    home: office::Look,
}

impl Kit<'_> {
    fn ink(&self, pick: impl FnOnce(&nodalia_theme::Palette) -> nodalia_theme::Rgba) -> egui::Color32 {
        ndl::c(pick(&self.look.palette))
    }

    /// Publishes a control and keeps it in view and visible when the keyboard reaches it.
    fn publish(&self, ui: &egui::Ui, id: &str, response: &egui::Response, radius: f32) {
        torno_ui_registry::publish_handle(id, response.rect.center());
        torno_ui_registry::publish_rect(id, response.rect);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            let ring = egui::Stroke::new(1.0, self.ink(|p| p.border_focus));
            ui.painter().rect_stroke(response.rect, radius, ring, egui::StrokeKind::Inside);
        }
        if response.enabled() && response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

/// Draws the page. Returns what was chosen this frame.
pub fn show<A>(ui: &mut egui::Ui, page: Page<'_, A>) -> Option<A> {
    let look = eng::Look::new(ndl::palette(torno_theme::is_dark()));
    let kit = Kit { id: page.id, home: eng::home_look(&look), look };
    let interactive = page.interactive;
    let window = Container::new(ui.ctx(), Surface::Viewport);
    let frame = window.edge_frame(Tokens::get().file_background);
    let drawn = Container::show_central(ui, window.central(), frame, |ui| ui.add_enabled_ui(interactive, |ui| layout(ui, &kit, page)).inner);
    drawn.inner
}

fn layout<A>(ui: &mut egui::Ui, kit: &Kit<'_>, page: Page<'_, A>) -> Option<A> {
    let whole = ui.available_rect_before_wrap();
    torno_ui_registry::publish_rect(&format!("{}:page", kit.id), whole);
    let Page { name, interactive, header, back, rail, title, hint, error, body, .. } = page;
    // A menu of the page's own closes on Escape first.
    let leaves = interactive && back.as_ref().is_some_and(|back| back.escape) && !egui::Popup::is_any_open(ui.ctx());
    if leaves && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        return back.map(|back| back.chosen);
    }
    let entries = sections::sort(rail);
    let mut chosen = None;
    let read = |ui: &mut egui::Ui| chosen = section(ui, kit, header, (&title, &hint, error.as_deref()), body);
    let went = if whole.width() < TWO_ISLANDS {
        let went = sections::drop_down(ui, kit, &name, back, entries);
        island(ui, kit, read);
        went
    } else {
        sections::island(ui, kit, back, entries, read)
    };
    chosen.or(went)
}

/// The reading island of a narrow window, down to the window's foot.
fn island(ui: &mut egui::Ui, kit: &Kit<'_>, read: impl FnOnce(&mut egui::Ui)) {
    let gap = office::GAP as i8;
    let frame = egui::Frame::NONE
        .fill(kit.ink(|p| p.surface_panel))
        .corner_radius(16)
        .outer_margin(egui::Margin { left: gap, right: gap, top: 0, bottom: gap })
        .inner_margin(egui::Margin::symmetric(18, 0));
    Container::show_backing(ui, frame, |ui| {
        egui::ScrollArea::vertical().id_salt("home_narrow").auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(18.0);
            read(ui);
            ui.add_space(6.0);
        });
    });
}

/// The section being read.
fn section<A>(
    ui: &mut egui::Ui,
    kit: &Kit<'_>,
    header: Option<Header<'_>>,
    (title, hint, error): (&str, &str, Option<&str>),
    body: Body<'_, A>,
) -> Option<A> {
    if let Some(header) = header {
        eng::home_header(ui, &kit.look, header.icon, &header.app, &header.caption);
    } else {
        ui.label(egui::RichText::new(title).font(eng::page_title()).color(kit.ink(|p| p.text_primary)));
        ui.add_space(4.0);
        office::hint(ui, &kit.home, hint);
        ui.add_space(22.0);
    }
    if let Some(error) = error {
        crate::text(ui, error, crate::Text::Error(&format!("{}_status", kit.id)));
        ui.add_space(12.0);
    }
    match body {
        Body::Start(start) => start_section(ui, kit, *start),
        Body::Tiles(tiles) => cards(ui, kit, tiles),
        Body::Reviews(reviews) => recovery::reviews(ui, kit, reviews),
    }
}

fn start_section<A>(ui: &mut egui::Ui, kit: &Kit<'_>, start: Start<'_, A>) -> Option<A> {
    let restored = start.banner.and_then(|banner| {
        let chosen = recovery::banner(ui, kit, banner);
        ui.add_space(22.0);
        chosen
    });
    let begun = office::section(ui, &kit.home, &start.actions_title, |ui| cards(ui, kit, start.actions));
    let reopened = office::section(ui, &kit.home, &start.recent_title, |ui| recent(ui, kit, &start.recent_empty, start.recent));
    let sampled = office::section(ui, &kit.home, &start.samples_title, |ui| samples::show(ui, kit, start.samples));
    restored.or(begun).or(reopened).or(sampled)
}

fn cards<A>(ui: &mut egui::Ui, kit: &Kit<'_>, tiles: Tiles<'_, A>) -> Option<A> {
    let mut tiles = tiles.tiles;
    let faces: Vec<_> = tiles.iter().map(|tile| eng::StartCard { icon: tile.icon, name: &tile.title, detail: &tile.hint }).collect();
    let mut drawn = Vec::with_capacity(faces.len());
    let picked = eng::start_cards_with(ui, &kit.look, &faces, |_, response| drawn.push(response.clone()));
    for (tile, response) in tiles.iter().zip(&drawn) {
        kit.publish(ui, &tile.id, response, 14.0);
    }
    let picked = picked.filter(|index| *index < tiles.len())?;
    Some(tiles.swap_remove(picked).chosen)
}

fn recent<A>(ui: &mut egui::Ui, kit: &Kit<'_>, empty: &str, mut rows: Vec<Recent<'_, A>>) -> Option<A> {
    let places: Vec<Label<'_>> =
        rows.iter().map(|row| if row.kind.is_empty() { Cow::Borrowed(&*row.path) } else { format!("{} · {}", row.path, row.kind).into() }).collect();
    let faces: Vec<_> = rows
        .iter()
        .zip(&places)
        .map(|(row, folder)| eng::RecentDocument {
            name: &row.title,
            folder,
            when: &row.when,
            icon: if row.thumbnail_failed { "error" } else { "cube" },
            thumbnail: row.thumbnail.map(|(texture, _)| texture),
        })
        .collect();
    let mut drawn = Vec::with_capacity(faces.len());
    let opened = eng::recent_documents_with(ui, &kit.look, &faces, empty, |_, response| drawn.push(response.clone()));
    // Which row's menu was used, and which of its entries.
    let mut used = None;
    for (index, (row, response)) in rows.iter().zip(&drawn).enumerate() {
        kit.publish(ui, &format!("{}:recent:{index}", kit.id), response, 12.0);
        if let Some(signer) = &row.security {
            crate::BackingTooltipExt::backing_on_hover_text(response.clone(), signer.as_ref());
        }
        crate::Menu::context(response, |ui| {
            for (entry, choice) in row.menu.iter().enumerate() {
                if crate::MenuItem::new(&choice.label, &choice.label, choice.icon).show(ui).clicked() {
                    used = Some((index, entry));
                    ui.close();
                }
            }
        });
    }
    if let Some((row, entry)) = used {
        return rows.into_iter().nth(row)?.menu.into_iter().nth(entry).map(|choice| choice.chosen);
    }
    let opened = opened.filter(|index| *index < rows.len())?;
    Some(rows.swap_remove(opened).chosen)
}

/// Paints a Nodalia Design icon with its accent parts in the accent.
fn paint_icon(kit: &Kit<'_>, painter: &egui::Painter, rect: egui::Rect, name: &str, ink: egui::Color32) {
    if let Some(glyph) = ndl_icons::get(name) {
        let style = ndl_icons::Style { accent: Some(kit.ink(|p| p.accent_default)), ..ndl_icons::Style::regular(ink) };
        ndl_icons::paint(painter, rect, glyph, style);
    }
}
