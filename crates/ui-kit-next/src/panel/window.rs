// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modal/modeless dialog windows and paged settings windows built on `Container` and `FeatureWindow`.

use egui::{Align2, Context, Frame, Id, Key, Modifiers, Pos2, ScrollArea, Ui, Vec2, vec2};
use nodalia_theme::engineering::{Look, island};
use torno_theme::Tokens;
use torno_ui_registry::publish_rect;

use super::heading::{Accessory, Mark, heading};
use super::pages::{PAGE_ROWS, PageListHooks, WindowPage, page_list};
use super::scroll_edges;
use crate::actions::{Action, Footer, footer_with_left};
use crate::container::FeatureWindow;
use crate::frame::Side;
use crate::{Container, Surface, dimension, header_height, row_height, scope};

const QUESTION_CARDS: f32 = 1.5;
const MAX_CARDS: f32 = 16.0;

#[derive(Clone, Copy)]
enum Placement {
    Middle,
    At(Align2, Pos2),
    Pinned(Align2, Vec2),
}

/// Configurable dialog or paged window container.
pub struct Window<'a> {
    id: Id,
    icon: &'a str,
    title: &'a str,
    place: Placement,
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
    /// Creates a centered dialog window with default 1.5-card width and OK/Cancel actions.
    pub fn new(id: Id, icon: &'a str, title: &'a str) -> Self {
        Self {
            id,
            icon,
            title,
            place: Placement::Middle,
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

    pub fn anchor(mut self, align: Align2, offset: Vec2) -> Self {
        self.place = Placement::Pinned(align, offset);
        self
    }

    pub fn placed(mut self, pivot: Align2, pos: Pos2) -> Self {
        self.place = Placement::At(pivot, pos);
        self
    }

    pub fn actions(mut self, ok: &'a str, cancel: &'a str, apply: Option<&'a str>) -> Self {
        self.ok = ok;
        self.cancel = cancel;
        self.apply = apply;
        self
    }

    pub fn apply_enabled(mut self, enabled: bool) -> Self {
        self.apply_enabled = enabled;
        self
    }

    /// Disables Enter-to-accept for dialogs containing editable fields.
    pub fn fields(mut self) -> Self {
        self.enter_accepts = false;
        self
    }

    /// Keeps the dialog open when Escape is pressed.
    pub fn keep_open_on_escape(mut self) -> Self {
        self.escape_closes = false;
        self
    }

    /// Sets the target width as a multiple of `form_card_width`, clamped to `(0, 16]`.
    pub fn cards(mut self, cards: f32) -> Self {
        if cards.is_finite() && cards > 0.0 {
            self.width = Tokens::get().form_card_width * cards.min(MAX_CARDS);
        }
        self
    }

    /// Marks the window as requiring an explicit choice (no close button, Escape ignored).
    pub fn required(mut self) -> Self {
        self.closeable = false;
        self.escape_closes = false;
        self
    }

    fn card_frame(ctx: &Context) -> Frame {
        Container::new(ctx, Surface::Window).frame(ctx, Tokens::get().dialog_body, Side::Right).inner_margin(0.0)
    }

    fn pages_frame() -> Frame {
        let look = Look::new(torno_theme::ndl::palette(torno_theme::is_dark()));
        let card = island(&look);
        Container::menu_frame().inner_margin(0).fill(card.fill).corner_radius(card.corner_radius)
    }

    fn surface(&self, ctx: &Context, frame: Frame, add: impl FnOnce(&mut Ui) -> (bool, Action)) -> (bool, Action) {
        let screen = ctx.content_rect();
        let width = (self.width.min(dimension(screen.width())) - frame.total_margin().sum().x).max(0.0);
        let mut window = Container::new(ctx, Surface::Window)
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

        window = match self.place {
            Placement::Middle => window.pivot(Align2::CENTER_CENTER).default_pos(screen.center() - vec2(0.0, row_height() * 2.5)),
            Placement::At(pivot, pos) => window.pivot(pivot).default_pos(pos),
            Placement::Pinned(align, offset) => window.anchor(align, offset),
        };

        let shown = FeatureWindow::new(window, self.id, frame).show(ctx, |ui| {
            let answer = add(ui);
            Container::finish_content(ui, frame);
            answer
        });

        if let Some(shown) = shown {
            publish_rect("dialog:window", shown.response.rect);
            shown.inner.unwrap_or((false, Action::None))
        } else {
            (false, Action::None)
        }
    }

    fn footer(&self, ui: &mut Ui, valid: bool, left: Option<impl FnOnce(&mut Ui)>) -> Action {
        ui.ctx().input_mut(|input| {
            if !self.enter_accepts {
                input.consume_key(Modifiers::NONE, Key::Enter);
            }
            if !self.escape_closes {
                input.consume_key(Modifiers::NONE, Key::Escape);
            }
        });

        if self.ok.is_empty() && self.cancel.is_empty() && self.apply.is_none() && left.is_none() {
            return Action::None;
        }

        let options = Footer { apply: self.apply, nothing_to_apply: !self.apply_enabled, ..Footer::default() };
        match left {
            Some(draw_left) => footer_with_left(ui, self.ok, self.cancel, valid, options, draw_left),
            None => footer_with_left(ui, self.ok, self.cancel, valid, options, |_| {}),
        }
    }

    fn question(&self, ui: &mut Ui, valid: bool, body: impl FnOnce(&mut Ui), left: Option<impl FnOnce(&mut Ui)>) -> (bool, Action) {
        let t = Tokens::get();
        scope(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let closed = heading(ui, Mark::Icon(self.icon), self.title, self.closeable, None, None);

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

            let action = self.footer(ui, valid, left);
            (closed, action)
        })
    }

    /// Shows the dialog window and returns `(closed_by_x, action)`.
    pub fn show(self, ctx: &Context, valid: bool, body: impl FnOnce(&mut Ui)) -> (bool, Action) {
        let frame = Self::card_frame(ctx);
        self.surface(ctx, frame, |ui| self.question(ui, valid, body, Option::<fn(&mut Ui)>::None))
    }

    /// Shows the dialog window with an extra left-side footer region.
    pub fn show_with_left(self, ctx: &Context, valid: bool, body: impl FnOnce(&mut Ui), left: impl FnOnce(&mut Ui)) -> (bool, Action) {
        let frame = Self::card_frame(ctx);
        self.surface(ctx, frame, |ui| self.question(ui, valid, body, Some(left)))
    }

    /// Shows a body-only closeable window with no footer actions.
    pub fn show_body(self, ctx: &Context, body: impl FnOnce(&mut Ui)) -> bool {
        self.fields().actions("", "", None).show(ctx, true, body).0
    }

    /// Shows a passive window with no close button, no footer, and unconsumed Enter/Escape.
    pub fn show_passive_body(mut self, ctx: &Context, body: impl FnOnce(&mut Ui)) {
        self.closeable = false;
        self.enter_accepts = true;
        self.escape_closes = true;
        self.actions("", "", None).show(ctx, true, body);
    }

    /// Renders window heading, body, and footer inline inside the caller's `Ui`.
    pub fn content(&self, ui: &mut Ui, valid: bool, body: impl FnOnce(&mut Ui), left: impl FnOnce(&mut Ui)) -> (bool, Action) {
        self.question(ui, valid, body, Some(left))
    }

    fn paged<S>(
        &self,
        ctx: &Context,
        selected: &mut usize,
        pages: &[WindowPage<'_, S>],
        state: &mut S,
        hooks: Option<&PageListHooks<'_, S>>,
        left: impl FnOnce(&mut Ui),
    ) -> (bool, Action) {
        let frame = Self::pages_frame();
        self.surface(ctx, frame, |ui| {
            let t = Tokens::get();
            scope(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let closed = if let Some(h) = hooks {
                    let mut draw_header = |ui: &mut Ui| (h.header)(ui, state);
                    let accessory = Accessory { width: t.space_24 * 9.0 + t.space_14, height: t.form_close_size, add: &mut draw_header };
                    heading(ui, Mark::Bare, self.title, self.closeable, None, Some(accessory))
                } else {
                    heading(ui, Mark::Bare, self.title, self.closeable, None, None)
                };
                page_list(ui, selected, pages, state, PAGE_ROWS, hooks);
                let action = self.footer(ui, true, Some(left));
                (closed, action)
            })
        })
    }

    /// Shows a paged window with sidebar navigation and left footer content.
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

    /// Shows a paged window with header accessory, selection callback, and optional sidebar footer.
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
}
