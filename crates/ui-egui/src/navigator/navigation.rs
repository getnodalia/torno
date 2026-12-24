// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 3D controls as NDL draws them: a floating pill with round buttons. The view and the
//! Preferences editor share these measurements and painters.
use crate::ink::Ink;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use torno_ui_kit::{Container, Surface, icons};

/// The pill: its outline, the room around its buttons, and between them.
pub const NAV_BORDER: f32 = 1.0;
pub const NAV_PADDING: f32 = 4.0;
pub const NAV_GAP: f32 = 2.0;
/// The pill's distance from the view's top or bottom edge, and from its sides.
pub const NAV_BOTTOM: f32 = 12.0;
pub const NAV_EDGE: f32 = 12.0;
/// A separator's length along the bar, and the length of its line across it.
pub const NAV_SEPARATOR: f32 = 9.0;
pub const NAV_SEPARATOR_HEIGHT: f32 = 16.0;
/// A menu's button in a row: icon, value and arrow.
pub const NAV_MENU_LEFT: f32 = 8.0;
pub const NAV_MENU_RIGHT: f32 = 8.0;
pub const NAV_MENU_GAP: f32 = 4.0;
pub const NAV_CHEVRON: f32 = 12.0;
/// A labelled button in a row.
pub const NAV_TEXT: f32 = nodalia_theme::engineering::size::BODY;
pub const NAV_LABEL_GAP: f32 = 6.0;
pub const NAV_LABEL_PADDING: f32 = 10.0;
/// The keyboard focus ring.
pub const NAV_FOCUS_WIDTH: f32 = 2.0;
pub const NAV_FOCUS_OFFSET: f32 = 1.0;
/// How strongly the bar shows while the pointer is elsewhere, and a slot this canvas lacks.
pub const NAV_IDLE_OPACITY: f32 = 0.85;
pub const NAV_HIDDEN_OPACITY: f32 = 0.4;
pub const NAV_FADE_SECONDS: f32 = 0.12;
/// WCAG small-text contrast for an active slot on its fill.
pub const NAV_ACTIVE_MIN_CONTRAST: f64 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationKind {
    Action,
    Tool,
    Toggle,
    Menu,
    Separator,
}

/// The edge of the 3D view the bar is on: a column down one side, or a row on the top (under the
/// ribbon) or bottom edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationEdge {
    Bottom,
    Top,
    Left,
    #[default]
    Right,
}

impl NavigationEdge {
    /// The bar is a column.
    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Where a popup of something at `anchor` opens, `gap` away, so that it opens into the view:
    /// the popup's corner that is pinned, and the point it is pinned to.
    pub fn popup(self, anchor: Rect, gap: f32) -> (egui::Align2, Pos2) {
        use egui::Align2;
        match self {
            Self::Bottom => (Align2::RIGHT_BOTTOM, anchor.right_top() - vec2(0.0, gap)),
            Self::Top => (Align2::RIGHT_TOP, anchor.right_bottom() + vec2(0.0, gap)),
            Self::Left => (Align2::LEFT_TOP, anchor.right_top() + vec2(gap, 0.0)),
            Self::Right => (Align2::RIGHT_TOP, anchor.left_top() - vec2(gap, 0.0)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationSize {
    Compact,
    #[default]
    Regular,
}

impl NavigationSize {
    /// The side of a button.
    pub fn points(self) -> f32 {
        NavigationMetrics::for_size(self).button
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationIdle {
    Always,
    #[default]
    Fade,
    Hide,
}

/// The measurements of a bar of one size. A button is a circle; the pill's ends follow it.
#[derive(Clone, Copy, Debug)]
pub struct NavigationMetrics {
    pub button: f32,
    pub icon: f32,
}

impl NavigationMetrics {
    pub fn for_size(size: NavigationSize) -> Self {
        match size {
            NavigationSize::Regular => Self { button: 30.0, icon: 18.0 },
            NavigationSize::Compact => Self { button: 26.0, icon: 16.0 },
        }
    }

    /// The metrics a button drawn in `rect` was measured with (its short side is the size's).
    fn of(rect: Rect) -> Self {
        let regular = Self::for_size(NavigationSize::Regular);
        if rect.width().min(rect.height()) < regular.button { Self::for_size(NavigationSize::Compact) } else { regular }
    }

    /// The bar's thickness.
    pub fn height(self) -> f32 {
        self.button + 2.0 * (NAV_BORDER + NAV_PADDING)
    }

    pub fn radius(self) -> u8 {
        (self.height() / 2.0) as u8
    }

    pub fn button_radius(self) -> u8 {
        (self.button / 2.0) as u8
    }
}

pub struct NavigationButton<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub selected: bool,
    pub kind: NavigationKind,
    pub labels: bool,
    pub menu: bool,
}

/// What is behind a button's icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationFill {
    None,
    Hover,
    Press,
    Active,
}

impl NavigationFill {
    /// The fill of a button: a press shows first, then a tool or toggle that is on, then the
    /// pointer. An action is never on, an open menu looks pressed, and keyboard focus is a ring
    /// of its own, not a fill.
    pub fn of(kind: NavigationKind, on: bool, hovered: bool, pressed: bool) -> Self {
        match kind {
            _ if pressed => Self::Press,
            NavigationKind::Menu if on => Self::Press,
            NavigationKind::Tool | NavigationKind::Toggle if on => Self::Active,
            _ if hovered => Self::Hover,
            _ => Self::None,
        }
    }

    pub fn colour(self, t: &Ink) -> Option<Color32> {
        match self {
            Self::None => None,
            Self::Hover => Some(t.nav_hover),
            Self::Press => Some(t.nav_press),
            Self::Active => Some(t.selected_bg),
        }
    }

    /// The icon and label on this fill. The accent, where it reads on the active fill.
    pub fn ink(self, t: &Ink) -> Color32 {
        if self == Self::Active { t.ink_on(t.selected_bg, t.form_primary, NAV_ACTIVE_MIN_CONTRAST) } else { t.form_ink }
    }
}

pub fn navigation_opacity(idle: NavigationIdle, active: bool) -> f32 {
    match (active, idle) {
        (true, _) | (_, NavigationIdle::Always) => 1.0,
        (_, NavigationIdle::Fade) => NAV_IDLE_OPACITY,
        (_, NavigationIdle::Hide) => 0.0,
    }
}

pub fn navigation_button(ui: &mut Ui, rect: Rect, button: NavigationButton<'_>) -> Response {
    navigation_button_editable(ui, rect, button, false)
}

/// A slot's button in `rect`: a circle with the icon, or a capsule with its text and arrow.
/// `editing`: it can be dragged too.
pub fn navigation_button_editable(ui: &mut Ui, rect: Rect, button: NavigationButton<'_>, editing: bool) -> Response {
    let t = Ink::get();
    let sense = if editing { Sense::click_and_drag() } else { Sense::click() };
    let response = ui.interact(rect, ui.make_persistent_id(("nav_slot", button.id)), sense);
    let pressed = response.is_pointer_button_down_on();
    // The ring is for the keyboard: a click leaves the focus where it was going.
    if pressed || response.clicked_by(egui::PointerButton::Primary) {
        response.surrender_focus();
    }
    let fill = NavigationFill::of(button.kind, button.selected, response.hovered(), pressed);
    let radius = NavigationMetrics::of(rect).button_radius();
    if let Some(colour) = fill.colour(&t) {
        ui.painter().rect_filled(rect, radius, colour);
    }
    if response.has_focus() {
        focus_ring(ui.painter(), rect, radius, NAV_FOCUS_OFFSET, &t);
    }
    paint_face(ui.painter(), rect, &button, fill.ink(&t), &t);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), button.selected, button.label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The icon, with the text and the arrow that go beside it in a row. A round menu button has no
/// room for an arrow: a small corner mark says it opens something.
fn paint_face(painter: &Painter, rect: Rect, button: &NavigationButton<'_>, ink: Color32, t: &Ink) {
    let metrics = NavigationMetrics::of(rect);
    let icon = |x: f32| icons::paint_ink(painter, Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(metrics.icon)), button.icon, ink);
    if rect.width() <= metrics.button + 0.5 {
        icon(rect.center().x);
        if button.menu {
            let corner = rect.center() + Vec2::splat(metrics.button * 0.3);
            let mark = vec![corner, corner - vec2(4.0, 0.0), corner - vec2(0.0, 4.0)];
            painter.add(Shape::convex_polygon(mark, t.form_dim, Stroke::NONE));
        }
        return;
    }
    let gap = if button.menu { NAV_MENU_GAP } else { NAV_LABEL_GAP };
    let text = button.labels.then(|| painter.layout_no_wrap(button.label.to_owned(), torno_ui_kit::type_face::medium(NAV_TEXT), ink));
    let wide = metrics.icon + text.as_ref().map_or(0.0, |text| gap + text.size().x);
    let left = if button.menu { rect.left() + NAV_MENU_LEFT } else { rect.center().x - wide / 2.0 };
    icon(left + metrics.icon / 2.0);
    if let Some(text) = text {
        painter.galley(pos2(left + metrics.icon + gap, rect.center().y - text.size().y / 2.0), text, ink);
    }
    if button.menu {
        torno_ui_kit::disclosure_up(painter, pos2(rect.right() - NAV_MENU_RIGHT - NAV_CHEVRON / 2.0, rect.center().y), t.form_dim);
    }
}

fn focus_ring(painter: &Painter, rect: Rect, radius: u8, offset: f32, t: &Ink) {
    let out = offset + NAV_FOCUS_WIDTH;
    let radius = CornerRadius::same(radius.saturating_add(out as u8));
    painter.rect_stroke(rect.expand(out), radius, Stroke::new(NAV_FOCUS_WIDTH, t.form_primary), StrokeKind::Inside);
}

/// The line between two groups, across the bar: `rect` is short along it.
pub fn navigation_separator(ui: &Ui, rect: Rect) {
    let t = Ink::get();
    let stroke = Stroke::new(NAV_BORDER, t.control_border);
    let (at, half) = (rect.center(), NAV_SEPARATOR_HEIGHT / 2.0);
    if rect.width() > rect.height() {
        ui.painter().hline(at.x - half..=at.x + half, at.y, stroke);
    } else {
        ui.painter().vline(at.x, at.y - half..=at.y + half, stroke);
    }
}

/// The editor's marks on a slot: dashes around one this canvas doesn't show, and a ring around the
/// chosen one.
pub fn navigation_edit_outline(ui: &Ui, rect: Rect, hidden: bool, selected: bool) {
    let t = Ink::get();
    let radius = NavigationMetrics::of(rect).button_radius().min((rect.width() / 2.0) as u8);
    if hidden {
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(NAV_HIDDEN_OPACITY);
        let mut outline = torno_ui_kit::preferences::rounded_perimeter(rect.shrink(NAV_BORDER / 2.0), f32::from(radius));
        outline.extend(outline.first().copied());
        painter.extend(Shape::dashed_line(&outline, Stroke::new(NAV_BORDER, t.control_border), 4.0, 3.0));
    }
    if selected {
        focus_ring(ui.painter(), rect, radius, 0.0, &t);
    }
}

/// The pill behind the slots.
pub fn navigation_surface(ui: &Ui, rect: Rect, size: NavigationSize) {
    let t = Ink::get();
    let frame = Container::new(ui.ctx(), Surface::Navigation)
        .frame(ui.ctx(), t.panel_header, torno_ui_kit::frame::Side::Left)
        .fill(t.panel_header)
        .stroke(Stroke::new(NAV_BORDER, t.border))
        .corner_radius(NavigationMetrics::for_size(size).radius());
    Container::paint_frame(ui.painter(), frame, rect.shrink(NAV_BORDER));
}
