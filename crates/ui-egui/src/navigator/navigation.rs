// SPDX-License-Identifier: MIT OR Apache-2.0
//! Navigation bar geometry tokens, semantic states, and surface/button/separator painters.

use egui::epaint::Shape;
use egui::{Align2, Color32, CursorIcon, PointerButton, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2};
use nodalia_theme::engineering::size;
use serde::{Deserialize, Serialize};
use torno_ui_kit::{Container, Surface};

use crate::ink::Ink;

pub const NAV_BORDER: f32 = 1.0;
pub const NAV_PADDING: f32 = 4.0;
pub const NAV_GAP: f32 = 2.0;
pub const NAV_BOTTOM: f32 = 12.0;
pub const NAV_EDGE: f32 = 12.0;
pub const NAV_SEPARATOR: f32 = 9.0;
pub const NAV_SEPARATOR_HEIGHT: f32 = 16.0;
pub const NAV_MENU_LEFT: f32 = 8.0;
pub const NAV_MENU_RIGHT: f32 = 8.0;
pub const NAV_MENU_GAP: f32 = 4.0;
pub const NAV_CHEVRON: f32 = 12.0;
pub const NAV_TEXT: f32 = size::BODY;
pub const NAV_LABEL_GAP: f32 = 6.0;
pub const NAV_LABEL_PADDING: f32 = 10.0;
pub const NAV_FOCUS_WIDTH: f32 = 2.0;
pub const NAV_FOCUS_OFFSET: f32 = 1.0;
pub const NAV_IDLE_OPACITY: f32 = 0.85;
pub const NAV_HIDDEN_OPACITY: f32 = 0.4;
pub const NAV_FADE_SECONDS: f32 = 0.12;
pub const NAV_ACTIVE_MIN_CONTRAST: f64 = 4.5;

/// Semantic behaviour of a navigation bar slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationKind {
    Action,
    Tool,
    Toggle,
    Menu,
    Separator,
}

/// Viewport edge where the navigation bar docks.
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
    /// Returns true for vertical left/right bar orientations.
    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Returns `(pivot, anchor_pos)` for opening a popup menu beside `anchor` separated by `gap`.
    pub fn popup(self, anchor: Rect, gap: f32) -> (Align2, Pos2) {
        match self {
            Self::Bottom => (Align2::RIGHT_BOTTOM, anchor.right_top() - vec2(0.0, gap)),
            Self::Top => (Align2::RIGHT_TOP, anchor.right_bottom() + vec2(0.0, gap)),
            Self::Left => (Align2::LEFT_TOP, anchor.right_top() + vec2(gap, 0.0)),
            Self::Right => (Align2::RIGHT_TOP, anchor.left_top() - vec2(gap, 0.0)),
        }
    }
}

/// Button density preset for the navigation bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationSize {
    Compact,
    #[default]
    Regular,
}

impl NavigationSize {
    /// Square button side length in logical points.
    pub fn points(self) -> f32 {
        NavigationMetrics::for_size(self).button
    }
}

/// Visibility policy when the user is not hovering or interacting with the navigation bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationIdle {
    Always,
    #[default]
    Fade,
    Hide,
}

/// Derived button and icon dimensions for a [`NavigationSize`].
#[derive(Clone, Copy, Debug)]
pub struct NavigationMetrics {
    pub button: f32,
    pub icon: f32,
}

impl NavigationMetrics {
    /// Returns the metrics corresponding to `size`.
    pub fn for_size(size: NavigationSize) -> Self {
        match size {
            NavigationSize::Regular => Self { button: 30.0, icon: 18.0 },
            NavigationSize::Compact => Self { button: 26.0, icon: 16.0 },
        }
    }

    pub(super) fn inferred(rect: Rect) -> Self {
        let compact = rect.width().min(rect.height()) < 30.0;
        Self::for_size(if compact { NavigationSize::Compact } else { NavigationSize::Regular })
    }

    /// Outer pill thickness including border and inner padding.
    pub fn height(self) -> f32 {
        self.button + 2.0 * (NAV_BORDER + NAV_PADDING)
    }

    /// Outer pill corner radius.
    pub fn radius(self) -> u8 {
        (self.height() / 2.0) as u8
    }

    /// Inner button pill corner radius.
    pub fn button_radius(self) -> u8 {
        (self.button / 2.0) as u8
    }
}

/// Descriptor for rendering one interactive button on the navigation bar.
pub struct NavigationButton<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub selected: bool,
    pub kind: NavigationKind,
    pub labels: bool,
    pub menu: bool,
}

/// Background fill state of a navigation bar button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationFill {
    None,
    Hover,
    Press,
    Active,
}

impl NavigationFill {
    /// Resolves the visual fill state from slot kind and pointer interaction flags.
    pub fn of(kind: NavigationKind, on: bool, hovered: bool, pressed: bool) -> Self {
        if pressed || (kind == NavigationKind::Menu && on) {
            Self::Press
        } else if matches!(kind, NavigationKind::Tool | NavigationKind::Toggle) && on {
            Self::Active
        } else if hovered {
            Self::Hover
        } else {
            Self::None
        }
    }

    /// Theme fill colour for this state, or `None` when transparent.
    pub fn colour(self, t: &Ink) -> Option<Color32> {
        match self {
            Self::None => None,
            Self::Hover => Some(t.nav_hover),
            Self::Press => Some(t.nav_press),
            Self::Active => Some(t.selected_bg),
        }
    }

    /// Foreground ink colour maintaining readable contrast over the fill.
    pub fn ink(self, t: &Ink) -> Color32 {
        if self == Self::Active { t.ink_on(t.selected_bg, t.form_primary, NAV_ACTIVE_MIN_CONTRAST) } else { t.form_ink }
    }
}

/// Target bar opacity for `idle` policy and current `active` interaction state.
pub fn navigation_opacity(idle: NavigationIdle, active: bool) -> f32 {
    if active || idle == NavigationIdle::Always {
        1.0
    } else if idle == NavigationIdle::Fade {
        NAV_IDLE_OPACITY
    } else {
        0.0
    }
}

fn paint_focus_ring(ui: &Ui, rect: Rect, radius: u8, offset: f32) {
    let ink = Ink::get();
    let expand = offset + NAV_FOCUS_WIDTH;
    ui.painter().rect_stroke(
        rect.expand(expand),
        radius.saturating_add(expand as u8),
        Stroke::new(NAV_FOCUS_WIDTH, ink.form_primary),
        StrokeKind::Inside,
    );
}

/// Renders a standard navigation bar button inside `rect`.
pub fn navigation_button(ui: &mut Ui, rect: Rect, button: NavigationButton<'_>) -> Response {
    navigation_button_editable(ui, rect, button, false)
}

/// Renders a navigation bar button inside `rect`, optionally enabling drag sense for bar editing.
pub fn navigation_button_editable(ui: &mut Ui, rect: Rect, button: NavigationButton<'_>, editing: bool) -> Response {
    let ink = Ink::get();
    let metrics = NavigationMetrics::inferred(rect);
    let radius = metrics.button_radius();

    let sense = if editing { Sense::click_and_drag() } else { Sense::click() };
    let response = ui.interact(rect, ui.make_persistent_id(("nav_slot", button.id)), sense);
    let pressed = response.is_pointer_button_down_on();
    if pressed || response.clicked_by(PointerButton::Primary) {
        response.surrender_focus();
    }

    let fill_state = NavigationFill::of(button.kind, button.selected, response.hovered(), pressed);
    if let Some(bg) = fill_state.colour(&ink) {
        ui.painter().rect_filled(rect, radius, bg);
    }
    if response.has_focus() {
        paint_focus_ring(ui, rect, radius, NAV_FOCUS_OFFSET);
    }

    let fg = fill_state.ink(&ink);
    let painter = ui.painter();
    if rect.width() <= metrics.button + 0.5 {
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(metrics.icon));
        torno_ui_kit::icons::paint_ink(painter, icon_rect, button.icon, fg);
        if button.menu {
            let corner = rect.center() + Vec2::splat(metrics.button * 0.3);
            painter.add(Shape::convex_polygon(vec![corner, corner - vec2(4.0, 0.0), corner - vec2(0.0, 4.0)], ink.form_dim, Stroke::NONE));
        }
    } else {
        let gap = if button.menu { NAV_MENU_GAP } else { NAV_LABEL_GAP };
        let galley = button.labels.then(|| painter.layout_no_wrap(button.label.to_owned(), torno_ui_kit::type_face::medium(NAV_TEXT), fg));
        let content_w = metrics.icon + galley.as_ref().map_or(0.0, |g| gap + g.size().x);
        let left = if button.menu { rect.left() + NAV_MENU_LEFT } else { rect.center().x - content_w / 2.0 };
        let icon_rect = Rect::from_center_size(pos2(left + metrics.icon / 2.0, rect.center().y), Vec2::splat(metrics.icon));
        torno_ui_kit::icons::paint_ink(painter, icon_rect, button.icon, fg);
        if let Some(text) = galley {
            let text_pos = pos2(left + metrics.icon + gap, rect.center().y - text.size().y / 2.0);
            painter.galley(text_pos, text, fg);
        }
        if button.menu {
            let indicator = pos2(rect.right() - NAV_MENU_RIGHT - NAV_CHEVRON / 2.0, rect.center().y);
            torno_ui_kit::disclosure_up(painter, indicator, ink.form_dim);
        }
    }

    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, button.selected, button.label));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Paints a vertical or horizontal divider line centered inside `rect`.
pub fn navigation_separator(ui: &Ui, rect: Rect) {
    let half = NAV_SEPARATOR_HEIGHT / 2.0;
    let center = rect.center();
    let segment = if rect.width() > rect.height() {
        [pos2(center.x - half, center.y), pos2(center.x + half, center.y)]
    } else {
        [pos2(center.x, center.y - half), pos2(center.x, center.y + half)]
    };
    ui.painter().line_segment(segment, Stroke::new(NAV_BORDER, Ink::get().control_border));
}

/// Paints dashed hidden-slot outline and/or selection ring during Preferences customisation.
pub fn navigation_edit_outline(ui: &Ui, rect: Rect, hidden: bool, selected: bool) {
    let ink = Ink::get();
    let radius = NavigationMetrics::inferred(rect).button_radius().min((rect.width() / 2.0) as u8);
    if hidden {
        let mut p = ui.painter().clone();
        p.multiply_opacity(NAV_HIDDEN_OPACITY);
        let mut ring = torno_ui_kit::preferences::rounded_perimeter(rect.shrink(NAV_BORDER / 2.0), f32::from(radius));
        if let Some(&first) = ring.first() {
            ring.push(first);
        }
        p.add(Shape::dashed_line(&ring, Stroke::new(NAV_BORDER, ink.control_border), 4.0, 3.0));
    }
    if selected {
        paint_focus_ring(ui, rect, radius, 0.0);
    }
}

/// Paints the floating pill backdrop of the navigation bar.
pub fn navigation_surface(ui: &Ui, rect: Rect, size: NavigationSize) {
    let ink = Ink::get();
    let frame = Container::new(ui.ctx(), Surface::Navigation)
        .frame(ui.ctx(), ink.panel_header, torno_ui_kit::frame::Side::Left)
        .fill(ink.panel_header)
        .stroke(Stroke::new(NAV_BORDER, ink.border))
        .corner_radius(NavigationMetrics::for_size(size).radius());
    Container::paint_frame(ui.painter(), frame, rect.shrink(NAV_BORDER));
}
