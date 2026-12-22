// SPDX-License-Identifier: MIT OR Apache-2.0
//! The pieces of the History, drawn to NDL Engineering: its title, a step's chip (an icon in the
//! bar and the narrow panel, a named row in the wide one), the marker, the mark of a drop and the
//! playback controls. A step is a surface with no box round it at rest: it takes a tint under the
//! pointer or in the selection, so a long history reads as a line of icons.
use crate::ink::Ink;
use egui::{Color32, FontId, Painter, Rect, Stroke, pos2, vec2};
use nodalia_theme::engineering::{layout, size};
use torno_theme::TabAccent;
use torno_ui_kit::BackingTooltipExt as _;
use torno_ui_kit::icons;

/// A row of the Browser or of the named History.
pub const TREE_ROW_HEIGHT: f32 = layout::TREE_ROW;
/// The side of a playback button and the gap between two.
const TRANSPORT: f32 = 24.0;
const TRANSPORT_GAP: f32 = 2.0;
/// The knob the marker is dragged by.
const KNOB: f32 = 5.0;
/// What a step after the marker, or a suppressed one, keeps of its strength.
const FADED: f32 = super::DIM_OPACITY;

/// The title at the start of a strip.
pub struct StripHeading(std::sync::Arc<egui::Galley>);

impl StripHeading {
    pub fn new(painter: &Painter, title: &str) -> Self {
        let font = torno_ui_kit::type_face::semibold(Ink::get().font_heading);
        Self(painter.layout_no_wrap(title.to_owned(), font, Ink::get().text))
    }

    /// The title's width with the gap that follows it.
    pub fn width(&self) -> f32 {
        self.0.size().x + 12.0
    }

    /// Draws the title at the left of `rect`, centred on its height; returns where it is.
    pub fn paint(&self, painter: &Painter, rect: Rect) -> Rect {
        let at = egui::Align2::LEFT_CENTER.align_size_within_rect(self.0.size(), rect);
        painter.galley(at.min, self.0.clone(), Ink::get().text);
        at
    }

    pub fn show(&self, ui: &mut egui::Ui) -> egui::Response {
        let width = (self.width() - ui.spacing().item_spacing.x).max(self.0.size().x);
        let (rect, response) = ui.allocate_exact_size(vec2(width, Ink::get().control_height), egui::Sense::hover());
        self.paint(ui.painter(), rect);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), self.0.text()));
        response
    }
}

/// Where a step is drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum HistoryStyle {
    /// The bar along the bottom.
    Bottom,
    /// The narrow panel at the side.
    Icons,
    /// The wide panel, a row with the step's name.
    Names,
}

impl HistoryStyle {
    pub fn height(self) -> f32 {
        match self {
            Self::Bottom => super::HISTORY_CHIP,
            Self::Icons => super::HISTORY_CHIP + 10.0,
            Self::Names => TREE_ROW_HEIGHT,
        }
    }

    fn icon(self) -> f32 {
        match self {
            Self::Bottom => 20.0,
            Self::Icons => 22.0,
            Self::Names => 16.0,
        }
    }
}

pub struct HistoryChip<'a> {
    pub icon: &'a str,
    pub name: &'a str,
    /// An icon palette the host gives the step (`None`: the artwork's own colours).
    pub icon_accent: Option<&'a str>,
    pub selected: bool,
    pub hovered: bool,
    pub dim: bool,
    pub suppressed: bool,
    pub error: bool,
    pub warning: bool,
    /// A row that points at an item listed elsewhere (a sketch under its first feature): its name
    /// is in the secondary colour.
    pub reference: bool,
    pub accent: TabAccent,
    /// Draw the icon in this one colour instead of its artwork: a sketch's solve state.
    pub ink: Option<Color32>,
}

impl HistoryChip<'_> {
    pub fn paint(&self, painter: &Painter, rect: Rect, style: HistoryStyle) {
        let ink = Ink::get();
        let mut p = painter.clone();
        if self.dim || self.suppressed {
            p.multiply_opacity(FADED);
        }
        // Only a failed step has an edge: it has to be found in a long line of healthy ones.
        let (fill, edge) = match (self.error, self.selected, self.hovered) {
            (true, ..) => (ink.form_error_fill, Stroke::new(1.0, ink.form_error)),
            (_, true, _) => (self.accent.soft, Stroke::NONE),
            (_, _, true) => (ink.hover, Stroke::NONE),
            _ => (Color32::TRANSPARENT, Stroke::NONE),
        };
        p.rect(rect, layout::ROW_RADIUS, fill, edge, egui::StrokeKind::Inside);

        let side = vec2(style.icon(), style.icon());
        let named = style == HistoryStyle::Names;
        let icon = Rect::from_center_size(if named { pos2(rect.left() + 8.0 + side.x / 2.0, rect.center().y) } else { rect.center() }, side);
        match self.ink {
            Some(one) => icons::paint_ink(&p, icon, self.icon, one),
            None => icons::paint_accented(&p, icon, self.icon, self.icon_accent, 1.0),
        }
        if self.suppressed {
            p.line_segment([icon.left_bottom(), icon.right_top()], Stroke::new(1.5, ink.text_dim));
        }
        let mark = if self.error {
            Some("error")
        } else if self.warning {
            Some("warning")
        } else {
            None
        };
        let mut end = rect.right() - 8.0;
        if let Some(mark) = mark {
            let at = if named {
                end -= 16.0;
                Rect::from_center_size(pos2(rect.right() - 11.0, rect.center().y), vec2(12.0, 12.0))
            } else {
                Rect::from_min_size(pos2(rect.right() - 11.0, rect.top()), vec2(11.0, 11.0))
            };
            icons::paint_icon(&p, at, mark, 1.0);
        }
        if named {
            let (font, color) = match (self.selected, self.reference) {
                (true, _) => (torno_ui_kit::type_face::semibold(size::BODY), self.accent.ink),
                (_, true) => (FontId::proportional(size::BODY), ink.text_dim),
                _ => (FontId::proportional(size::BODY), ink.text),
            };
            let left = icon.right() + 6.0;
            let mut job = egui::text::LayoutJob::simple_singleline(self.name.to_owned(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width((end - left).max(0.0));
            let name = p.layout_job(job);
            p.galley(pos2(left, rect.center().y - name.size().y / 2.0), name, color);
        }
    }
}

/// Where a dragged step or the marker would land: a rule across the strip.
pub fn history_drop_bar(p: &Painter, rect: Rect, vertical: bool, colour: Color32) {
    let ends = if vertical { [rect.left_center(), rect.right_center()] } else { [rect.center_top(), rect.center_bottom()] };
    p.line_segment(ends, Stroke::new(2.0, colour));
}

/// Where the marker's knob is in the marker's `rect`: at the bottom of a bar's marker, at the
/// right of one between rows (`vertical`).
pub fn history_knob(rect: Rect, vertical: bool) -> egui::Pos2 {
    if vertical { pos2(rect.right() - KNOB, rect.center().y) } else { pos2(rect.center().x, rect.bottom() - KNOB) }
}

/// The history marker: a stem across the strip and a solid knob to drag it by, like a slider's.
/// The ring round the knob is the panel's colour, which keeps it apart from what it runs over.
pub fn history_marker(p: &Painter, rect: Rect, vertical: bool, accent: TabAccent) {
    let ink = Ink::get();
    let knob = history_knob(rect, vertical);
    let start = if vertical { rect.left_center() } else { rect.center_top() };
    p.line_segment([start, knob], Stroke::new(2.0, accent.color));
    p.circle(knob, KNOB - 0.75, accent.color, Stroke::new(1.5, if vertical { ink.panel } else { ink.timeline }));
}

/// The host's names for the Play control: playing History, and stopping it while it plays.
#[derive(Clone, Copy, Debug)]
pub struct PlayLabels<'a> {
    pub play: &'a str,
    pub stop: &'a str,
}

/// The playback controls, the same wherever the History is.
#[derive(Clone, Copy, PartialEq)]
pub enum HistoryTransport {
    First,
    Back,
    Play,
    Forward,
    Last,
}

impl HistoryTransport {
    pub const ALL: [Self; 4] = [Self::First, Self::Back, Self::Forward, Self::Last];
    pub const WITH_PLAY: [Self; 5] = [Self::First, Self::Back, Self::Play, Self::Forward, Self::Last];

    /// The controls to show, with or without Play (a preference).
    pub fn shown(play: bool) -> &'static [Self] {
        if play { &Self::WITH_PLAY } else { &Self::ALL }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Back => "back",
            Self::Play => "play",
            Self::Forward => "forward",
            Self::Last => "last",
        }
    }

    pub fn label(self, playing: bool, play: PlayLabels<'_>) -> &str {
        let id = match self {
            Self::Play => return if playing { play.stop } else { play.play },
            Self::First => "ui.history_first",
            Self::Back => "ui.history_back",
            Self::Forward => "ui.history_forward",
            Self::Last => "ui.history_last",
        };
        torno_ui_text::tr(id)
    }

    /// The control in `rect`, published as `history:` and its [`HistoryTransport::id`].
    /// `playing` makes Play a Stop.
    pub fn show(self, ui: &mut egui::Ui, rect: Rect, playing: bool, play: PlayLabels<'_>) -> egui::Response {
        self.show_as(ui, rect, playing, "history:", play)
    }

    /// [`HistoryTransport::show`] published under another `prefix`.
    pub fn show_as(self, ui: &mut egui::Ui, rect: Rect, playing: bool, prefix: &str, play: PlayLabels<'_>) -> egui::Response {
        let ink = Ink::get();
        let response = ui.interact(rect, ui.scope_id().with(("history_transport", self.id())), egui::Sense::click());
        torno_ui_registry::publish_target(&format!("{prefix}{}", self.id()), rect);
        if response.hovered() {
            let fill = if response.is_pointer_button_down_on() { ink.nav_press } else { ink.hover };
            ui.painter().rect_filled(rect, layout::ROW_RADIUS, fill);
        }
        let glyph = if self == Self::Play && playing { "pause" } else { self.id() };
        let color = if response.hovered() { ink.text } else { ink.icon };
        icons::glyphs::transport_glyph(ui.painter(), rect.center(), glyph, color);
        let label = self.label(playing, play);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
        response.on_hover_cursor(egui::CursorIcon::PointingHand).backing_on_hover_text(label)
    }
}

/// The width of the four controls side by side.
pub fn history_transport_width() -> f32 {
    history_controls_width(HistoryTransport::ALL.len())
}

/// The width of `count` controls side by side.
pub fn history_controls_width(count: usize) -> f32 {
    TRANSPORT * count as f32 + TRANSPORT_GAP * count.saturating_sub(1) as f32
}

/// The width of the side panel: the narrow one, or the least a named one can have.
pub fn history_width(names: bool) -> f32 {
    if names { history_transport_width() + 28.0 } else { 2.0 * super::HISTORY_CHIP }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_selection_error_and_rollback_use_tokens_in_both_themes() {
        let previous = torno_theme::is_dark();
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            let t = Ink::get();
            let accent = TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Surface);
            for style in [HistoryStyle::Icons, HistoryStyle::Names] {
                for (selected, error, dim) in [(true, false, false), (false, true, false), (true, false, true)] {
                    let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(158.0, style.height()));
                    let ctx = crate::fonts::test_context();
                    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                        HistoryChip {
                            icon: "surface_extrude",
                            name: "Offset1",
                            icon_accent: None,
                            selected,
                            hovered: false,
                            dim,
                            suppressed: false,
                            error,
                            warning: false,
                            reference: false,
                            accent,
                            ink: None,
                        }
                        .paint(ui.painter(), rect, style)
                    });
                    out.textures_delta.clear();
                    let background = out
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Rect(r) if r.rect == rect => Some(r),
                            _ => None,
                        })
                        .unwrap();
                    let opacity = if dim { 0.42 } else { 1.0 };
                    assert_eq!(background.fill, if error { t.form_error_fill } else { accent.soft }.gamma_multiply(opacity));
                    // NDL: a chip is a flat surface; only a failed step keeps an outline.
                    if error {
                        assert_eq!(background.stroke.color, t.form_error.gamma_multiply(opacity));
                    } else {
                        assert_eq!(background.stroke.width, 0.0, "no outline on a healthy chip");
                    }
                    if style == HistoryStyle::Names {
                        let text = out
                            .shapes
                            .iter()
                            .find_map(|s| match &s.shape {
                                egui::Shape::Text(t) => Some(t),
                                _ => None,
                            })
                            .unwrap();
                        assert_eq!(text.galley.text(), "Offset1");
                        assert_eq!(text.fallback_color, if selected { accent.ink } else { t.text }.gamma_multiply(opacity));
                    }
                }
            }
        }
        torno_theme::set_dark(previous);
    }

    #[test]
    fn chips_have_no_connector_shapes_in_either_theme_or_width() {
        let previous = torno_theme::is_dark();
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            let t = Ink::get();
            for style in [HistoryStyle::Bottom, HistoryStyle::Icons, HistoryStyle::Names] {
                let ctx = crate::fonts::test_context();
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    for index in 0..3 {
                        let rect = Rect::from_min_size(
                            pos2(20.0, 20.0 + index as f32 * (style.height() + t.space_4)),
                            vec2(if style == HistoryStyle::Names { 158.0 } else { style.height() }, style.height()),
                        );
                        HistoryChip {
                            icon: "box",
                            name: "Box",
                            icon_accent: None,
                            selected: index == 0,
                            hovered: false,
                            dim: index == 2,
                            suppressed: false,
                            error: false,
                            warning: false,
                            reference: false,
                            accent: TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Main),
                            ink: None,
                        }
                        .paint(ui.painter(), rect, style);
                    }
                });
                out.textures_delta.clear();
                let mut connections = 0;
                for clipped in out.shapes {
                    crate::ui_kit::test_support::each_shape(&clipped.shape, &mut |shape| {
                        if matches!(shape, egui::Shape::LineSegment { .. } | egui::Shape::Path(_)) {
                            connections += 1;
                        }
                    });
                }
                assert_eq!(connections, 0, "dark={dark}");
            }
        }
        torno_theme::set_dark(previous);
    }

    #[test]
    fn both_strip_orientations_share_the_drop_bar_and_marker_geometry() {
        let t = Ink::get();
        let accent = TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Surface);
        for vertical in [false, true] {
            let rect = Rect::from_min_size(pos2(20.0, 20.0), if vertical { vec2(160.0, 12.0) } else { vec2(12.0, 28.0) });
            let ctx = crate::fonts::test_context();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| history_drop_bar(ui.painter(), rect, vertical, accent.color));
            out.textures_delta.clear();
            let lines: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| if let egui::Shape::LineSegment { points, stroke } = s.shape { Some((points, stroke)) } else { None })
                .collect();
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].1, Stroke::new(t.space_2, accent.color));
            assert_eq!(lines[0].0, if vertical { [rect.left_center(), rect.right_center()] } else { [rect.center_top(), rect.center_bottom()] });
        }
        let previous = torno_theme::is_dark();
        for dark in [false, true] {
            torno_theme::set_dark(dark);
            let t = Ink::get();
            let accent = TabAccent::for_ramp(&torno_theme::Tokens::get(), torno_theme::AccentRamp::Surface);
            // Both vertical widths retain the 12 pt marker row; the bottom strip rotates it.
            for (vertical, size) in [(true, vec2(46.0, 12.0)), (true, vec2(158.0, 12.0)), (false, vec2(12.0, 28.0))] {
                let rect = Rect::from_min_size(pos2(20.0, 20.0), size);
                let ctx = crate::fonts::test_context();
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| history_marker(ui.painter(), rect, vertical, accent));
                out.textures_delta.clear();
                let lines: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match s.shape {
                        egui::Shape::LineSegment { points, stroke } => Some((points, stroke)),
                        _ => None,
                    })
                    .collect();
                assert_eq!(lines.len(), 1);
                assert_eq!(lines[0].1, Stroke::new(2.0, accent.color));
                let circles: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Circle(c) => Some(c),
                        _ => None,
                    })
                    .collect();
                assert_eq!(circles.len(), 1);
                let circle = circles[0];
                // A solid knob, ringed in the colour of what it lies on.
                assert_eq!(circle.fill, accent.color);
                assert_eq!(circle.stroke, Stroke::new(1.5, if vertical { t.panel } else { t.timeline }));
                assert_eq!(circle.center, history_knob(rect, vertical));
                let outer = circle.radius + circle.stroke.width / 2.0;
                assert_eq!(outer * 2.0, 10.0);
                let bounds = Rect::from_center_size(circle.center, vec2(outer * 2.0, outer * 2.0));
                assert!(rect.contains_rect(bounds));
                assert_eq!(lines[0].0[0], if vertical { rect.left_center() } else { rect.center_top() });
                assert_eq!(lines[0].0[1], circle.center, "the stem ends in the knob");
                if vertical {
                    assert_eq!(bounds.right(), rect.right());
                } else {
                    assert_eq!(bounds.bottom(), rect.bottom());
                }
                assert!(!out.shapes.iter().any(|s| matches!(s.shape, egui::Shape::Path(_))), "no arrowheads");
            }
        }
        torno_theme::set_dark(previous);
    }
}
