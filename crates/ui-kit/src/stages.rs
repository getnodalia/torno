//! The bar of a workspace that goes by stages, Render: their numbers in the first row, the tools
//! of the one that is open in the second. What each does is the workspace's matter.
use crate::text::paint_text;
use crate::type_face::semibold;
use crate::{Container, LayoutMode, Surface, actions, dropdown_indicator, icon_button_at, icons};
use egui::scroll_area::ScrollBarVisibility;
use egui::{Color32, FontId, Id, Rect, Response, Role, ScrollArea, Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2};
use torno_theme::{TabAccent, Tokens};

/// Where the two cards over the view go, the workspace's own and the ribbon, and where the view
/// can start.
#[derive(Clone, Copy, Debug)]
pub struct Cards {
    pub workspace: Rect,
    pub ribbon: Rect,
    pub bottom: f32,
}

impl Cards {
    /// The cards in the layout `mode`, floating or against the edges.
    pub fn new(available: Rect, mode: LayoutMode, ribbon_height: f32, workspace_width: f32) -> Self {
        let chrome = Container::for_layout(mode, Surface::Chrome);
        let gap = chrome.gap();
        // Against the edges the line under the workspace card belongs to the card below.
        let line = if chrome.floating() { 0.0 } else { 1.0 };
        let cards = Self::side_by_side(available.min + Vec2::splat(gap), available.right() - gap, gap, workspace_width, ribbon_height);
        Self { workspace: cards.workspace.with_max_y(cards.workspace.bottom() - line), bottom: cards.bottom + gap, ..cards }
    }

    fn side_by_side(corner: egui::Pos2, right: f32, gap: f32, first: f32, height: f32) -> Self {
        let right = right.max(corner.x);
        let bottom = corner.y + height;
        let split = (corner.x + first).min(right);
        Self {
            workspace: Rect::from_min_max(corner, pos2(split, bottom)),
            ribbon: Rect::from_min_max(pos2((split + gap).min(right), corner.y), pos2(right, bottom)),
            bottom,
        }
    }
}

/// A button at the end of the stages.
pub struct StageAction<'a> {
    pub icon: Option<&'a str>,
    pub label: &'a str,
    pub enabled: bool,
    pub primary: bool,
    /// Why it cannot be pressed now.
    pub reason: Option<&'a str>,
}

/// What was clicked, and where each thing is as far as it can be seen.
#[derive(Default)]
pub struct StageResponse {
    pub stage: Option<usize>,
    pub action: Option<usize>,
    pub chips: Vec<Rect>,
    pub actions: Vec<Rect>,
}

pub struct StageBar;

impl StageBar {
    pub const HEIGHT: f32 = 88.0;
    pub const HEADER_HEIGHT: f32 = 36.0;
    const WORKSPACE_WIDTH: f32 = 104.0;

    /// The cards of this bar, which has its height whatever the ribbon's is.
    pub fn cards(available: Rect) -> Cards {
        let gap = Tokens::get().space_8;
        let top = (available.top() + gap).min(available.bottom());
        let height = Self::HEIGHT.min(available.bottom() - top).max(0.0);
        let corner = pos2(available.left() + gap, top);
        let cards = Cards::side_by_side(corner, available.right() - gap, gap, Self::WORKSPACE_WIDTH, height);
        Cards { bottom: (cards.bottom + gap).min(available.bottom()), ..cards }
    }

    /// The workspace's own card: its icon, its name and, under it, what the click opens.
    pub fn workspace(ui: &Ui, rect: Rect, icon: &str, label: &str, caption: &str) {
        let t = Tokens::get();
        let middle = rect.center();
        let side = Vec2::splat(t.control_height + t.space_2);
        icons::paint_icon(ui.painter(), Rect::from_center_size(middle - vec2(0.0, t.space_16), side), icon, 1.0);
        centred(ui, middle + vec2(0.0, t.space_8), label, semibold(t.font_button), TabAccent::current(ui.ctx()).ink);
        let arrow = Vec2::splat(t.space_8);
        let words = centred(ui, middle + vec2(-t.space_4, t.space_24), caption, FontId::proportional(t.font_small), t.text_dim);
        let place = Rect::from_center_size(pos2(words.right() + t.space_6, words.center().y), arrow);
        dropdown_indicator(ui.painter(), place, t.text_dim);
    }

    /// A line between two groups of tools.
    pub fn separator(ui: &mut Ui) {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(vec2(1.0, t.space_16 + t.space_4), Sense::hover());
        ui.painter().vline(rect.center().x, rect.y_range(), t.control_border_stroke(t.dialog_rule));
    }

    pub fn icon_action(ui: &mut Ui, icon: &str, label: &str) -> Response {
        let t = Tokens::get();
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(t.control_height - t.space_2), Sense::hover());
        icon_button_at(ui, rect, icon, label)
    }

    pub fn tool_gap(ui: &mut Ui) {
        ui.add_space(Tokens::get().space_4);
    }

    /// The name of the tools after it.
    pub fn caption(ui: &mut Ui, label: &str) {
        let t = Tokens::get();
        let font = semibold(t.font_small);
        let words = width(ui, label, &font);
        let (rect, _) = ui.allocate_exact_size(vec2(words + t.space_8, t.control_height), Sense::hover());
        paint_text(ui, rect.shrink2(vec2(t.space_4, 0.0)), label, font, t.text_dim, false);
    }

    /// Something to know, cut at `max_width`; the caller adds the tooltip with all of it.
    pub fn note_bounded(ui: &mut Ui, label: &str, max_width: f32) -> Response {
        let t = Tokens::get();
        let font = FontId::proportional(t.font_label);
        let lead = t.space_8 + t.space_14 + t.space_6;
        let most = max_width.max(t.control_height);
        let size = vec2((lead + width(ui, label, &font) + t.space_8).min(most), t.control_height - t.space_2);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter().rect_filled(rect, t.control_radius, t.dialog_footer);
        let icon = Rect::from_center_size(pos2(rect.left() + t.space_8 + t.space_14 / 2.0, rect.center().y), Vec2::splat(t.space_14));
        icons::paint_ink(ui.painter(), icon, "help", t.text_dim);
        paint_text(ui, rect.with_min_x((rect.left() + lead).min(rect.right())), label, font, t.text_dim, false);
        response
    }

    /// One of the two rows of `card`, the stages or the tools, which scrolls sideways when it does
    /// not fit. Nothing when there is no room for it.
    pub fn row<R>(ui: &mut Ui, card: Rect, tools: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let t = Tokens::get();
        let split = (card.top() + Self::HEADER_HEIGHT).min(card.bottom());
        let area = if tools { card.with_min_y(split) } else { card.with_max_y(split) };
        if !area.is_finite() || area.size().min_elem() < t.control_height {
            return None;
        }
        if tools {
            t.secondary_hline(ui.painter(), area.x_range(), area.top() + 0.5, t.dialog_rule);
        }
        let (margin, gap) = if tools { (t.space_8, t.space_8) } else { (t.space_6, t.space_4) };
        let inner = area.shrink2(vec2(margin, 0.0));
        let builder = UiBuilder::new().id_salt(("torno_stages", tools)).max_rect(inner);
        let shown = ui.scope_builder(builder, |ui| {
            ui.shrink_clip_rect(area);
            let scroll = ScrollArea::horizontal().id_salt("row").auto_shrink([false; 2]).animated(false);
            let row = scroll.scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.set_width(inner.width());
                ui.set_height(inner.height());
                crate::scope(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(gap, 0.0);
                    ui.horizontal_centered(add).inner
                })
            });
            row.inner
        });
        Some(shown.inner)
    }

    /// The stages by number, the actions and, at the end, the place of the command search. A
    /// stage is somewhere to go: being in the third does not say that the first two are done.
    pub fn header(ui: &mut Ui, selected: usize, labels: &[&str], actions: &[StageAction<'_>]) -> StageResponse {
        let t = Tokens::get();
        let mut out = StageResponse::default();
        for (index, label) in labels.iter().enumerate() {
            if index > 0 {
                let (line, _) = ui.allocate_exact_size(vec2(t.space_16, t.control_height), Sense::hover());
                t.secondary_hline(ui.painter(), line.x_range(), line.center().y, t.dialog_rule);
            }
            let chip = stage(ui, index, label, index == selected);
            out.chips.push(chip.rect.intersect(ui.clip_rect()));
            if chip.clicked() {
                out.stage = Some(index);
            }
        }

        let search = crate::CommandSearch::closed_width(ui.ctx(), Some("S")).max(188.0);
        let buttons: f32 = actions.iter().map(|action| actions::icon_label_width(ui, action.label, action.icon, action.primary)).sum();
        let gaps = t.space_4 * (actions.len() + 2) as f32;
        ui.add_space((ui.available_width() - search - buttons - gaps).max(t.space_8));
        for (index, action) in actions.iter().enumerate() {
            let button = actions::icon_label_action(ui, action.label, action.icon, action.enabled, action.primary);
            out.actions.push(button.rect.intersect(ui.clip_rect()));
            if button.clicked() {
                out.action = Some(index);
            }
            if let Some(reason) = action.reason {
                crate::BackingTooltipExt::backing_on_disabled_hover_text(button, reason);
            }
        }

        ui.add_space((ui.available_width() - search).max(0.0));
        let (place, _) = ui.allocate_exact_size(vec2(search, t.control_height), Sense::hover());
        let place = place.intersect(ui.clip_rect());
        // The search is drawn over this by its owner, which looks here for where.
        let key = Id::unique("sc_ribbon_search");
        ui.ctx().data_mut(|data| {
            data.remove::<Rect>(key);
            if place.is_positive() {
                data.insert_temp(key, place);
            }
        });
        out
    }
}

/// A stage: its number in a disc and its name. It has room for the bold name of the open one, so
/// the others do not move when it changes.
fn stage(ui: &mut Ui, index: usize, label: &str, open: bool) -> Response {
    let t = Tokens::get();
    let accent = TabAccent::current(ui.ctx());
    let disc = t.space_16 + t.space_2;
    let lead = t.space_6 + disc + t.space_8;
    let bold = semibold(t.font_button);
    let size = vec2(lead + width(ui, label, &bold).ceil() + t.space_14, t.control_height + t.space_2);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (fill, disc_fill, number, ink) = if open {
        (accent.soft, accent.color, t.on_accent, accent.ink)
    } else {
        let fill = if response.hovered() { t.hover } else { Color32::TRANSPARENT };
        (fill, t.control_fill.lerp_to_gamma(t.text_dim, 0.18), t.text, t.text)
    };
    ui.painter().rect_filled(rect, rect.height() / 2.0, fill);
    let middle = pos2(rect.left() + t.space_6 + disc / 2.0, rect.center().y);
    ui.painter().circle_filled(middle, disc / 2.0, disc_fill);
    centred(ui, middle, &(index + 1).to_string(), semibold(t.font_small), number);
    let font = if open { bold } else { FontId::proportional(t.font_button) };
    paint_text(ui, rect.with_min_x(rect.left() + lead).with_max_x(rect.right() - t.space_12), label, font, ink, false);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), open, label));
    response
}

fn width(ui: &Ui, words: &str, font: &FontId) -> f32 {
    ui.painter().layout_no_wrap(words.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x
}

/// A line of text with its middle at `at`. Returns the place it takes.
fn centred(ui: &Ui, at: egui::Pos2, words: &str, font: FontId, ink: Color32) -> Rect {
    let place = Rect::from_center_size(at, vec2(width(ui, words, &font), Tokens::get().space_16));
    paint_text(ui, place, words, font, ink, false);
    place
}
