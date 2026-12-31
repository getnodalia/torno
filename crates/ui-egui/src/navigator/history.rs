// SPDX-License-Identifier: MIT OR Apache-2.0
//! Shared history strip primitives: section headings, feature chips, rollback marker, drop bar,
//! and transport buttons.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align2, Color32, CursorIcon, FontId, Galley, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use nodalia_theme::engineering::{layout, size};
use torno_theme::TabAccent;
use torno_ui_kit::BackingTooltipExt as _;

use super::history_group::{DIM_OPACITY, HISTORY_CHIP};
use crate::ink::Ink;

/// Standard height of a named history / tree row.
pub const TREE_ROW_HEIGHT: f32 = layout::TREE_ROW;

const TRANSPORT_SIDE: f32 = 24.0;
const TRANSPORT_GAP: f32 = 2.0;
const KNOB_OFFSET: f32 = 5.0;
const KNOB_RADIUS: f32 = 4.25;
const KNOB_RING: f32 = 1.5;
const MARK_RADIUS: f32 = 3.0;

/// Pre-measured semibold heading label for strip headers.
pub struct StripHeading(Arc<Galley>);

impl StripHeading {
    /// Measures `title` using the theme heading font.
    pub fn new(painter: &Painter, title: &str) -> Self {
        let ink = Ink::get();
        let font = torno_ui_kit::type_face::semibold(ink.font_heading);
        Self(painter.layout_no_wrap(title.to_owned(), font, ink.text))
    }

    /// Total horizontal footprint including trailing spacing.
    pub fn width(&self) -> f32 {
        self.0.size().x + 12.0
    }

    /// Paints the heading left-centered inside `rect` and returns the aligned text bounds.
    pub fn paint(&self, painter: &Painter, rect: Rect) -> Rect {
        let aligned = Align2::LEFT_CENTER.align_size_within_rect(self.0.size(), rect);
        painter.galley(aligned.min, Arc::clone(&self.0), Ink::get().text);
        aligned
    }

    /// Allocates and renders the heading inside `ui` with label accessibility metadata.
    pub fn show(&self, ui: &mut Ui) -> Response {
        let ink = Ink::get();
        let alloc_w = (self.width() - ui.spacing().item_spacing.x).max(self.0.size().x);
        let (rect, response) = ui.allocate_exact_size(vec2(alloc_w, ink.control_height), Sense::hover());
        self.paint(ui.painter(), rect);
        let enabled = ui.is_enabled();
        let text = self.0.text();
        response.widget_info(|| WidgetInfo::labeled(Role::Label, enabled, text));
        response
    }
}

/// Visual layout mode for [`HistoryChip`].
#[derive(Clone, Copy, PartialEq)]
pub enum HistoryStyle {
    Bottom,
    Icons,
    Names,
}

impl HistoryStyle {
    /// Outer height of one history entry in this presentation style.
    pub fn height(self) -> f32 {
        match self {
            Self::Bottom => HISTORY_CHIP,
            Self::Icons => HISTORY_CHIP + 10.0,
            Self::Names => TREE_ROW_HEIGHT,
        }
    }

    fn icon_side(self) -> f32 {
        match self {
            Self::Bottom => 20.0,
            Self::Icons => 22.0,
            Self::Names => 16.0,
        }
    }
}

/// Visual specification for one feature chip in the bottom or side history view.
pub struct HistoryChip<'a> {
    pub icon: &'a str,
    pub name: &'a str,
    pub icon_accent: Option<&'a str>,
    pub selected: bool,
    pub hovered: bool,
    pub dim: bool,
    pub suppressed: bool,
    pub error: bool,
    pub warning: bool,
    pub reference: bool,
    pub accent: TabAccent,
    pub ink: Option<Color32>,
}

impl HistoryChip<'_> {
    /// Paints the chip into `rect` according to `style`.
    pub fn paint(&self, painter: &Painter, rect: Rect, style: HistoryStyle) {
        let ink = Ink::get();
        let mut p = painter.clone();
        if self.dim || self.suppressed {
            p.multiply_opacity(DIM_OPACITY);
        }

        let (fill, stroke) = if self.error {
            (ink.form_error_fill, Stroke::new(1.0, ink.form_error))
        } else if self.selected {
            (self.accent.soft, Stroke::NONE)
        } else if self.hovered {
            (ink.hover, Stroke::NONE)
        } else if style == HistoryStyle::Bottom {
            (ink.hover.gamma_multiply(0.45), Stroke::NONE)
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        p.rect(rect, layout::ROW_RADIUS, fill, stroke, StrokeKind::Inside);

        let side = style.icon_side();
        let icon_center = match style {
            HistoryStyle::Names => pos2(rect.left() + 8.0 + side / 2.0, rect.center().y),
            HistoryStyle::Bottom | HistoryStyle::Icons => rect.center(),
        };
        let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(side));

        torno_ui_kit::icons::paint_accented(&p, icon_rect, self.icon, self.icon_accent, 1.0);
        if let Some(color) = self.ink {
            let at = icon_rect.right_bottom() - Vec2::splat(MARK_RADIUS - 1.0);
            p.circle(at, MARK_RADIUS, color, Stroke::new(1.0, ink.panel));
        }

        if self.suppressed {
            p.line_segment([icon_rect.left_bottom(), icon_rect.right_top()], Stroke::new(1.5, ink.text_dim));
        }

        let badge = if self.error {
            Some("error")
        } else if self.warning {
            Some("warning")
        } else {
            None
        };

        let mut text_right = rect.right() - 8.0;
        if let Some(mark) = badge {
            let badge_rect = match style {
                HistoryStyle::Names => {
                    text_right -= 16.0;
                    Rect::from_center_size(pos2(rect.right() - 11.0, rect.center().y), Vec2::splat(12.0))
                }
                HistoryStyle::Bottom | HistoryStyle::Icons => Rect::from_min_size(pos2(rect.right() - 11.0, rect.top()), Vec2::splat(11.0)),
            };
            torno_ui_kit::icons::paint_icon(&p, badge_rect, mark, 1.0);
        }

        if style == HistoryStyle::Names {
            let (font, color) = if self.selected {
                (torno_ui_kit::type_face::semibold(size::BODY), self.accent.ink)
            } else if self.reference {
                (FontId::proportional(size::BODY), ink.text_dim)
            } else {
                (FontId::proportional(size::BODY), ink.text)
            };
            let left = icon_rect.right() + 6.0;
            let mut job = LayoutJob::single_section(self.name.to_owned(), TextFormat { font_id: font, color, ..Default::default() });
            job.wrap = TextWrapping::truncate_at_width((text_right - left).max(0.0));
            let galley = p.layout_job(job);
            let pos = pos2(left, rect.center().y - galley.size().y / 2.0);
            p.galley(pos, galley, color);
        }
    }
}

/// Paints a 2 pt insertion bar across `rect` horizontally (when `vertical`) or vertically.
pub fn history_drop_bar(p: &Painter, rect: Rect, vertical: bool, colour: Color32) {
    let segment = if vertical { [rect.left_center(), rect.right_center()] } else { [rect.center_top(), rect.center_bottom()] };
    p.line_segment(segment, Stroke::new(2.0, colour));
}

/// Computes the center position of the rollback marker's circular terminal inside `rect`.
pub fn history_knob(rect: Rect, vertical: bool) -> Pos2 {
    if vertical { pos2(rect.right() - KNOB_OFFSET, rect.center().y) } else { pos2(rect.center().x, rect.bottom() - KNOB_OFFSET) }
}

/// Paints the history rollback indicator (2 pt stem + ringed circle at its end).
pub fn history_marker(p: &Painter, rect: Rect, vertical: bool, accent: TabAccent) {
    let ink = Ink::get();
    let end = history_knob(rect, vertical);
    let start = if vertical { rect.left_center() } else { rect.center_top() };
    let ring = if vertical { ink.panel } else { ink.timeline };
    p.line_segment([start, end], Stroke::new(2.0, accent.color));
    p.circle(end, KNOB_RADIUS, accent.color, Stroke::new(KNOB_RING, ring));
}

/// Total horizontal width of `count` transport buttons separated by `2.0` pt gaps.
pub fn history_controls_width(count: usize) -> f32 {
    TRANSPORT_SIDE * count as f32 + TRANSPORT_GAP * count.saturating_sub(1) as f32
}

/// Width of the standard 4-button transport cluster (First, Back, Forward, Last).
pub fn history_transport_width() -> f32 {
    history_controls_width(HistoryTransport::ALL.len())
}

/// Minimum width of a docked vertical history panel in named or icon-only mode.
pub fn history_width(names: bool) -> f32 {
    if names { history_transport_width() + 28.0 } else { 2.0 * HISTORY_CHIP }
}

/// Localized labels for the toggleable play/stop history transport button.
#[derive(Clone, Copy, Debug)]
pub struct PlayLabels<'a> {
    pub play: &'a str,
    pub stop: &'a str,
}

/// Step-navigation controls for the history strip.
#[derive(Clone, Copy, PartialEq)]
pub enum HistoryTransport {
    First,
    Back,
    Play,
    Forward,
    Last,
}

impl HistoryTransport {
    /// Four-button transport strip without Play.
    pub const ALL: [Self; 4] = [Self::First, Self::Back, Self::Forward, Self::Last];
    /// Five-button transport strip including Play.
    pub const WITH_PLAY: [Self; 5] = [Self::First, Self::Back, Self::Play, Self::Forward, Self::Last];

    /// Returns the slice of transport buttons to display depending on whether Play is included.
    pub fn shown(play: bool) -> &'static [Self] {
        if play { &Self::WITH_PLAY } else { &Self::ALL }
    }

    /// Stable identifier suffix used for widget IDs, glyph lookup, and registry handles.
    pub fn id(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Back => "back",
            Self::Play => "play",
            Self::Forward => "forward",
            Self::Last => "last",
        }
    }

    /// Localized accessible name and tooltip for this transport button.
    pub fn label<'a>(self, playing: bool, play: PlayLabels<'a>) -> &'a str {
        match self {
            Self::First => torno_ui_text::tr("ui.history_first"),
            Self::Back => torno_ui_text::tr("ui.history_back"),
            Self::Play => {
                if playing {
                    play.stop
                } else {
                    play.play
                }
            }
            Self::Forward => torno_ui_text::tr("ui.history_forward"),
            Self::Last => torno_ui_text::tr("ui.history_last"),
        }
    }

    /// Renders this transport button using the default `"history:"` registry prefix.
    pub fn show(self, ui: &mut Ui, rect: Rect, playing: bool, play: PlayLabels<'_>) -> Response {
        self.show_as(ui, rect, playing, "history:", play)
    }

    /// Renders this transport button in `rect` and publishes `{prefix}{id}` to the UI registry.
    pub fn show_as(self, ui: &mut Ui, rect: Rect, playing: bool, prefix: &str, play: PlayLabels<'_>) -> Response {
        let ink = Ink::get();
        let response = ui.interact(rect, ui.scope_id().with(("history_transport", self.id())), Sense::click());
        torno_ui_registry::publish_target(&format!("{prefix}{}", self.id()), rect);

        if response.hovered() {
            let fill = if response.is_pointer_button_down_on() { ink.nav_press } else { ink.hover };
            ui.painter().rect_filled(rect, layout::ROW_RADIUS, fill);
        }

        let glyph = if self == Self::Play && playing { "pause" } else { self.id() };
        let color = if response.hovered() { ink.text } else { ink.icon };
        torno_ui_kit::icons::glyphs::transport_glyph(ui.painter(), rect.center(), glyph, color);

        let text = self.label(playing, play);
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
        response.on_hover_cursor(CursorIcon::PointingHand).backing_on_hover_text(text)
    }
}
