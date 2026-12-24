//! Windows over the whole app: questions, reports, forms and the Preferences.
use crate::frame::Side;
use crate::metrics::{dimension, header_height, row_height};
use crate::{Action, Container, Footer, Surface, scope};
use egui::{Align2, Context, Frame, Id, Key, Modifiers, Pos2, ScrollArea, Ui, Vec2, vec2};
use nodalia_theme::engineering::{Look, island};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::heading::{Accessory, Mark, heading};
use super::pages::{PAGE_ROWS, PageListHooks, WindowPage, page_list};
use super::scroll_edges;

/// The width of a question, in cards.
const QUESTION_CARDS: f32 = 1.5;
/// The widest a window can be asked to be, in cards.
const MAX_CARDS: f32 = 16.0;

/// Where a window opens.
#[derive(Clone, Copy)]
enum Place {
    /// A little above the middle; the user can move it.
    Middle,
    /// With this corner at this point; the user can move it.
    At(Align2, Pos2),
    /// Fixed to this corner of the screen, this far away from it.
    Pinned(Align2, Vec2),
}

/// A window: a heading, a body that scrolls when the screen is short, and its actions.
pub struct Window<'a> {
    id: Id,
    icon: &'a str,
    title: &'a str,
    place: Place,
    width: f32,
    ok: &'a str,
    cancel: &'a str,
    apply: Option<&'a str>,
    apply_enabled: bool,
    closeable: bool,
    enter_accepts: bool,
    escape_closes: bool,
}

impl<'a> Window<'a> {
    /// A question answered with OK or Cancel.
    pub fn new(id: Id, icon: &'a str, title: &'a str) -> Self {
        Self {
            id,
            icon,
            title,
            place: Place::Middle,
            width: Tokens::get().form_card_width * QUESTION_CARDS,
            ok: "OK",
            cancel: "Cancel",
            apply: None,
            apply_enabled: true,
            closeable: true,
            enter_accepts: true,
            escape_closes: true,
        }
    }

    /// Fix it to `align` of the screen, `offset` away. It can't be moved then.
    pub fn anchor(self, align: Align2, offset: Vec2) -> Self {
        Self { place: Place::Pinned(align, offset), ..self }
    }

    /// Open it with its corner `pivot` at `pos`.
    pub fn placed(self, pivot: Align2, pos: Pos2) -> Self {
        Self { place: Place::At(pivot, pos), ..self }
    }

    /// The words of its actions; `apply` goes between the other two, and an empty word leaves
    /// its action out.
    pub fn actions(self, ok: &'a str, cancel: &'a str, apply: Option<&'a str>) -> Self {
        Self { ok, cancel, apply, ..self }
    }

    /// Whether Apply has anything to do. A window that stays open says so by greying it for the
    /// pointer, the keyboard and assistive tools alike (#8561).
    pub fn apply_enabled(self, enabled: bool) -> Self {
        Self { apply_enabled: enabled, ..self }
    }

    /// Enter belongs to the fields of the window and never accepts it.
    pub fn fields(self) -> Self {
        Self { enter_accepts: false, ..self }
    }

    /// Esc does not close it: for one holding a long text that must not be lost by a keystroke.
    pub fn keep_open_on_escape(self) -> Self {
        Self { escape_closes: false, ..self }
    }

    /// Its width, in cards.
    pub fn cards(self, cards: f32) -> Self {
        if !cards.is_finite() || cards <= 0.0 {
            return self;
        }
        Self { width: Tokens::get().form_card_width * cards.min(MAX_CARDS), ..self }
    }

    /// It has to be answered in its body: neither its heading nor Esc dismiss it.
    pub fn required(self) -> Self {
        Self { closeable: false, escape_closes: false, ..self }
    }

    /// Shows it with its actions. Returns whether its close control was pressed, and the action
    /// asked for.
    pub fn show(self, ctx: &Context, valid: bool, body: impl FnOnce(&mut Ui)) -> (bool, Action) {
        self.surface(ctx, card_frame(ctx), |ui| self.question(ui, valid, body, None::<fn(&mut Ui)>))
    }

    /// [`Self::show`] with something of its own at the left of the actions.
    pub fn show_with_left(self, ctx: &Context, valid: bool, body: impl FnOnce(&mut Ui), left: impl FnOnce(&mut Ui)) -> (bool, Action) {
        self.surface(ctx, card_frame(ctx), |ui| self.question(ui, valid, body, Some(left)))
    }

    /// Shows it without actions: a report, or a body with its own. Returns whether its close
    /// control was pressed.
    pub fn show_body(self, ctx: &Context, body: impl FnOnce(&mut Ui)) -> bool {
        self.fields().actions("", "", None).show(ctx, true, body).0
    }

    /// Shows what is going on. Nothing in it closes it, and it leaves Enter and Esc alone.
    pub fn show_passive_body(self, ctx: &Context, body: impl FnOnce(&mut Ui)) {
        let passive = Self { closeable: false, enter_accepts: true, escape_closes: true, ..self };
        passive.actions("", "", None).show(ctx, true, body);
    }

    /// The contents of [`Self::show_with_left`] inside another surface.
    pub fn content(&self, ui: &mut Ui, valid: bool, body: impl FnOnce(&mut Ui), left: impl FnOnce(&mut Ui)) -> (bool, Action) {
        self.question(ui, valid, body, Some(left))
    }

    fn question(&self, ui: &mut Ui, valid: bool, body: impl FnOnce(&mut Ui), left: Option<impl FnOnce(&mut Ui)>) -> (bool, Action) {
        scope(ui, |ui| {
            let t = Tokens::get();
            ui.spacing_mut().item_spacing.y = 0.0;
            let closed = heading(ui, Mark::Icon(self.icon), self.title, self.closeable, None, None);
            // All the room the screen leaves, not what the window had last frame: one first laid
            // out while the page was tiny would never let its body grow (#9472).
            let screen = dimension(ui.ctx().content_rect().height());
            let room = (screen - header_height() - t.form_footer_height - t.space_24 * 2.0).max(0.0);
            Frame::NONE.inner_margin(t.space_12).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = t.form_gap_y;
                let shown = ScrollArea::vertical()
                    .id_salt("window_body")
                    .max_height(room)
                    .min_scrolled_height(room)
                    .auto_shrink([false, true])
                    .show(ui, body);
                scroll_edges(ui, &shown);
            });
            (closed, self.footer(ui, valid, left))
        })
    }

    /// The actions, once the keys that are not theirs have been taken out of the way.
    fn footer(&self, ui: &mut Ui, valid: bool, left: Option<impl FnOnce(&mut Ui)>) -> Action {
        for (answers, key) in [(self.enter_accepts, Key::Enter), (self.escape_closes, Key::Escape)] {
            if !answers {
                ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            }
        }
        let silent = self.ok.is_empty() && self.cancel.is_empty() && self.apply.is_none();
        if silent && left.is_none() {
            return Action::None;
        }
        let options = Footer { apply: self.apply, nothing_to_apply: !self.apply_enabled, ..Default::default() };
        crate::actions::footer_with_left(ui, self.ok, self.cancel, valid, options, |ui| {
            if let Some(left) = left {
                left(ui);
            }
        })
    }

    /// Shows a list of pages at the left and the chosen one beside it. `left` stands at the left
    /// of the actions.
    #[cfg(any(test, feature = "test-support"))]
    pub fn show_pages<S>(
        self,
        ctx: &Context,
        selected: &mut usize,
        pages: &[WindowPage<'_, S>],
        state: &mut S,
        left: impl FnOnce(&mut Ui),
    ) -> (bool, Action) {
        self.paged(ctx, selected, pages, state, None, left)
    }

    /// [`Self::show_pages`] with what the Preferences add: a search field in the heading, what
    /// runs when a page is chosen and a block under the list.
    pub fn show_pages_with_header<S>(
        self,
        ctx: &Context,
        selected: &mut usize,
        pages: &[WindowPage<'_, S>],
        state: &mut S,
        hooks: &PageListHooks<'_, S>,
        left: impl FnOnce(&mut Ui),
    ) -> (bool, Action) {
        self.paged(ctx, selected, pages, state, Some(hooks), left)
    }

    fn paged<S>(
        self,
        ctx: &Context,
        selected: &mut usize,
        pages: &[WindowPage<'_, S>],
        state: &mut S,
        hooks: Option<&PageListHooks<'_, S>>,
        left: impl FnOnce(&mut Ui),
    ) -> (bool, Action) {
        self.surface(ctx, pages_frame(), |ui| {
            scope(ui, |ui| {
                let t = Tokens::get();
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut search = |ui: &mut Ui| {
                    if let Some(hooks) = hooks {
                        (hooks.header)(ui, state);
                    }
                };
                let accessory =
                    hooks.is_some().then_some(Accessory { width: t.space_24 * 9.0 + t.space_14, height: t.form_close_size, add: &mut search });
                let closed = heading(ui, Mark::Bare, self.title, self.closeable, None, accessory);
                page_list(ui, selected, pages, state, PAGE_ROWS, hooks);
                (closed, self.footer(ui, true, Some(left)))
            })
        })
    }

    /// The window itself, held to its width and to the screen.
    fn surface(&self, ctx: &Context, frame: Frame, add: impl FnOnce(&mut Ui) -> (bool, Action)) -> (bool, Action) {
        let screen = ctx.content_rect();
        let width = (self.width.min(dimension(screen.width())) - frame.total_margin().sum().x).max(0.0);
        let window = Container::new(ctx, Surface::Window)
            .window(self.title)
            .id(self.id)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .scroll(false)
            .fade_in(false)
            .fade_out(false)
            .min_width(width)
            .default_width(width)
            .max_width(width)
            .frame(frame);
        let window = match self.place {
            Place::Middle => window.pivot(Align2::CENTER_CENTER).default_pos(screen.center() - vec2(0.0, row_height() * 2.5)),
            Place::At(pivot, pos) => window.pivot(pivot).default_pos(pos),
            Place::Pinned(align, offset) => window.anchor(align, offset),
        };
        let shown = crate::container::FeatureWindow::new(window, self.id, frame).show(ctx, |ui| {
            let answer = add(ui);
            Container::finish_content(ui, frame);
            answer
        });
        let Some(shown) = shown else { return (false, Action::None) };
        publish_rect("dialog:window", shown.response.rect);
        shown.inner.unwrap_or((false, Action::None))
    }
}

/// The surface of a question or a report.
fn card_frame(ctx: &Context) -> Frame {
    Container::new(ctx, Surface::Window).frame(ctx, Tokens::get().dialog_body, Side::Right).inner_margin(0.0)
}

/// The surface of the Preferences: the island of the Engineering apps, which lets nothing of the
/// window behind it show through (#9078).
fn pages_frame() -> Frame {
    let island = island(&Look::new(torno_theme::ndl::palette(torno_theme::is_dark())));
    Container::menu_frame().inner_margin(0).fill(island.fill).corner_radius(island.corner_radius)
}
