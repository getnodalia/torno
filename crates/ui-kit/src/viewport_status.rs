//! What is on over the model, such as an analysis or a section: a pill for each, or one for all of
//! them when they are many. The owner says what there is and does what is asked.
mod presentation;
mod summary;

pub use presentation::StatusPresentation;
pub use summary::viewport_status_summary;

use crate::container::Area;
use crate::type_face::semibold;
use crate::{BackingTooltipExt as _, Button, Container, Surface, icons};
use egui::{
    Align, Align2, Color32, Context, FontId, Frame, Id, Layout, Margin, Order, Rect, Response, RichText, Role, Sense, StrokeKind, TextWrapMode, Ui,
    WidgetInfo, pos2, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_count, publish_rect, publish_target};
use torno_ui_text::format as text;

/// What something that is on means. Each has its own icon, so that color is not all that tells
/// them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    /// A way of seeing the model.
    Mode,
    /// Something that was measured.
    Result,
    /// Something to look into.
    Attention,
}

impl StatusKind {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Mode => "eye",
            Self::Result => "status_pin",
            Self::Attention => "warning",
        }
    }

    /// The ground of its icon.
    fn ground(self) -> Color32 {
        let t = Tokens::get();
        match self {
            Self::Mode => t.accent_soft,
            Self::Result => t.text_dim.gamma_multiply(0.1),
            Self::Attention => t.warning.gamma_multiply(0.12),
        }
    }

    /// Draws its icon on a disc that fills `rect`.
    fn paint(self, ui: &Ui, rect: Rect) {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, self.ground());
        icons::paint_icon(ui.painter(), rect.shrink(Tokens::get().space_3), self.icon(), 1.0);
    }
}

/// One thing that is on, in the words to show.
pub struct StatusItem {
    pub id: String,
    pub kind: StatusKind,
    pub name: String,
    /// Its value, with the units of the design.
    pub setting: String,
    /// Whether it has a card that explains it.
    pub has_key: bool,
    /// Whether its value can be changed.
    pub editable: bool,
}

impl StatusItem {
    /// The name of one of its parts for the tests and for the guides.
    fn target(&self, part: &str) -> String {
        format!("viewport_status:{}:{part}", self.id)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum StatusAction {
    Clear(String),
    ClearAll,
    Edit(String),
}

/// How tall a line with a control is.
fn line_height(ui: &Ui) -> f32 {
    ui.spacing().interact_size.y.max(Tokens::get().control_height)
}

/// The ground of a pill: an island, with nothing around it.
fn pill(container: &Container, ctx: &Context, margin: impl Into<Margin>) -> Frame {
    let frame = container.frame(ctx, Tokens::get().overlay, crate::frame::Side::Left);
    frame.stroke(egui::Stroke::NONE).inner_margin(margin)
}

/// Where the pills go: at the top of `free`, in its middle.
fn place(id: &str, free: Rect) -> impl FnOnce(&Container) -> Area + '_ {
    let at = pos2(free.center().x, free.top() + Tokens::get().space_8);
    move |container| container.area(Id::unique(id)).movable(false).pivot(Align2::CENTER_TOP).fixed_pos(at)
}

/// A button of an item with only an icon.
fn icon_button(ui: &mut Ui, item: &StatusItem, part: &str, icon: &str, words: [&str; 2], flipped: bool) -> Response {
    let t = Tokens::get();
    let target = item.target(part);
    let (rect, _) = ui.allocate_exact_size(vec2(t.space_24, line_height(ui)), Sense::hover());
    let response = crate::button_at(ui, &target, rect, "", Button::Ghost);
    if response.clicked() {
        response.request_focus();
    }
    if response.hovered() {
        ui.painter().rect_filled(response.rect, t.control_radius, t.hover);
    }
    let glyph = Rect::from_center_size(response.rect.center(), vec2(t.space_16, t.space_16));
    if flipped {
        icons::paint_ink_flipped(ui.painter(), glyph, icon, t.text_dim);
    } else {
        icons::paint_icon(ui.painter(), glyph, icon, 1.0);
    }
    let [name, hint] = words;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    publish_target(&target, response.rect);
    publish_target(&item.target(&format!("{part}_glyph")), glyph);
    response.backing_on_hover_text(hint)
}

/// What was used of an item.
#[derive(Default)]
struct Used {
    action: Option<StatusAction>,
    /// Its button for the card, and whether it was pressed.
    key: Option<(Id, bool)>,
}

/// All that an item shows, in a line: its icon, its name, its value and its buttons.
fn parts(ui: &mut Ui, item: &StatusItem, state: &mut StatusPresentation) -> Used {
    let t = Tokens::get();
    let mut used = Used::default();
    let disc = t.space_24 - t.space_4;
    let (icon, _) = ui.allocate_exact_size(vec2(disc, disc), Sense::hover());
    item.kind.paint(ui, icon);
    publish_target(&item.target("icon"), icon);

    let name = ui.label(RichText::new(&item.name).font(semibold(t.font_label)).color(t.text));
    publish_target(&item.target("name"), name.rect);
    if !item.setting.is_empty() {
        let words = RichText::new(&item.setting).font(FontId::monospace(t.font_small)).color(t.text_dim);
        let setting = if item.editable { crate::button(ui, words, Button::Ghost) } else { ui.label(words) };
        publish_target(&item.target("setting"), setting.rect);
        if item.editable {
            state.owns(setting.id);
            used.action = setting.clicked().then(|| StatusAction::Edit(item.id.clone()));
        }
    }
    let name = [("name", item.name.as_str())];
    if item.has_key {
        let words = text("ui.viewport_status_key", &name);
        let key = icon_button(ui, item, "key", "chevron", [&words, &words], state.shows(item));
        state.owns(key.id);
        used.key = Some((key.id, key.clicked()));
    }
    let words = [text("ui.viewport_status_clear", &name), text("ui.viewport_status_clear_hint", &name)];
    let close = icon_button(ui, item, "close", "close", [&words[0], &words[1]], false);
    state.owns(close.id);
    if close.clicked() {
        used.action = Some(StatusAction::Clear(item.id.clone()));
    }
    used
}

/// The pill of an item. Tells where it is and what was asked with it.
pub fn viewport_status_item(ui: &mut Ui, item: &StatusItem, state: &mut StatusPresentation) -> (Rect, Option<StatusAction>) {
    let t = Tokens::get();
    let container = Container::new(ui.ctx(), Surface::ViewportStatus);
    let frame = pill(&container, ui.ctx(), Margin::symmetric(t.space_8 as i8, t.space_4 as i8));
    let bounds = ui.max_rect();
    let shown = container.show_frame(ui, frame, bounds, |ui| {
        // The height is set before anything is in the line: a taller part that came later would
        // leave the ones before it off the middle.
        let height = |font: FontId| ui.fonts_mut(|fonts| fonts.row_height(&font));
        let height = line_height(ui).max(height(semibold(t.font_label))).max(height(FontId::monospace(t.font_small)));
        let line = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
            ui.spacing_mut().item_spacing.x = t.space_6;
            ui.spacing_mut().interact_size.y = height;
            parts(ui, item, state)
        })
        .inner
    });
    let (rect, used) = (shown.response.rect, shown.inner);
    if let Some((id, pressed)) = used.key {
        let edits = matches!(used.action, Some(StatusAction::Edit(_)));
        if pressed || edits || state.shows(item) {
            state.return_to(id);
        }
        state.give_back(ui.ctx(), id);
        if pressed {
            state.open_key = if state.shows(item) { None } else { Some(item.id.clone()) };
        }
    }
    let whole = ui.interact(rect, Id::unique(item.target("item")), Sense::focusable_noninteractive());
    state.owns(whole.id);
    whole.widget_info(|| WidgetInfo::labeled(Role::Label, ui.is_enabled(), format!("{} {}", item.name, item.setting)));
    if whole.has_focus() {
        ui.painter().rect_stroke(rect.expand(t.space_3), frame.corner_radius, ui.visuals().selection.stroke, StrokeKind::Outside);
    }
    publish_target(&item.target("item"), rect);
    (rect, used.action)
}

/// A row of pills, the oldest first. Between them the view keeps the pointer.
pub fn viewport_status_row(
    ctx: &Context,
    free: Rect,
    items: &[StatusItem],
    state: &mut StatusPresentation,
    mut key_contents: impl FnMut(&mut Ui, &str),
) -> Vec<StatusAction> {
    state.begin(items);
    if items.is_empty() {
        return Vec::new();
    }
    let mut actions = Vec::new();
    let mut card = None;
    let container = Container::new(ctx, Surface::ViewportStatus);
    let row = place("viewport_status_row", free)(&container).show(ctx, |ui| {
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = Tokens::get().space_8;
            for item in items {
                let (rect, action) = viewport_status_item(ui, item, state);
                actions.extend(action);
                if state.shows(item) {
                    card = Some((rect.left_bottom(), item.id.as_str()));
                }
            }
        });
    });
    let row = row.response.rect;
    publish_row(row, items);
    state.forget_lost_return();
    match card {
        Some((at, id)) => show_card(ctx, free, at, row, id, state, &mut key_contents),
        None => state.card_closed(),
    }
    actions
}

fn publish_row(rect: Rect, items: &[StatusItem]) {
    publish_rect("viewport_status:row", rect);
    publish_count("viewport_status:count", items.len() as f64);
}

/// The card that explains the item `id`, under `anchor`. A press out of it and of `owner`, the
/// pills, closes it.
pub fn show_card(
    ctx: &Context,
    free: Rect,
    anchor: egui::Pos2,
    owner: Rect,
    id: &str,
    state: &mut StatusPresentation,
    contents: &mut impl FnMut(&mut Ui, &str),
) {
    if state.live_details && state.suspended() {
        return;
    }
    let just_opened = state.card_opened(ctx, id);
    // A press that closes a menu of the card is not for the card.
    let menu_open = egui::Popup::is_any_open(ctx);
    let t = Tokens::get();
    let container = Container::new(ctx, Surface::Popup);
    let area = container.area(Id::unique("viewport_status_key")).order(Order::Background).movable(false);
    let shown = area.fixed_pos(anchor + vec2(0.0, t.space_6)).show(ctx, |ui| {
        let frame = container.frame(ctx, t.overlay, crate::frame::Side::Left).inner_margin(t.space_12);
        container.show_frame(ui, frame, free, |ui| contents(ui, id));
    });
    let card = shown.response.rect;
    publish_target("viewport_status:card", card);
    if just_opened || menu_open || egui::Popup::is_any_open(ctx) {
        return;
    }
    let pressed = ctx.input(|input| input.pointer.any_pressed().then(|| input.pointer.interact_pos()).flatten());
    if pressed.is_some_and(|at| !card.contains(at) && !owner.contains(at)) {
        state.close_details();
    }
}
