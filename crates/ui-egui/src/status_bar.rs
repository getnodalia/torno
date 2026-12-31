//! The status bar (Preferences › Interface › Status bar, #7243; off by default): a thin bar
//! along the window's bottom edge, below the History strip, with what is being edited, the open
//! sketch's state in that state's colour, and the design's units. A click on the units opens
//! the Units menu, whose rows run Change Design Units (`document.units`, one undo step). Beside
//! it, the mouse mapping (Preferences › Navigation) opens a menu of the mappings, and picking one
//! sets what that page sets for it (#7023). While the bar is on, the sketch's state is not also
//! painted in the view's top-left corner.
//!
//! The bar is window chrome like the application bar: full width and flat in either workspace
//! layout. It is allocated before the viewport, so the view and everything anchored to its
//! bottom (History, the navigation bar, toasts) sit above it, and it is one of the shell's
//! covered rects.
//!
//! While it is off, the docked History ends with a shorter version ([`inline`]): what is selected
//! and its size, the open sketch's state, the grid and the units (Preferences › Layout).

use crate::ui_kit::BackingTooltipExt as _;
use egui::{Color32, FontId, Rect, Sense, pos2, vec2};

use crate::SolveApp;
use crate::context_menu::Target;
use crate::ui_kit::{Container, Edge, Surface};
use torno_theme::Tokens;

/// The bar's height (logical pixels).
pub(crate) const HEIGHT: f32 = 24.0;

/// The bar is drawn: the preference is on, outside the compact browser embed (which has no
/// application chrome).
pub(crate) fn shown(app: &SolveApp) -> bool {
    app.preferences.status_bar && !app.embedded
}

/// The open sketch's state as its solve reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SketchState {
    /// Nothing drawn in it yet.
    Empty,
    /// Degrees of freedom remain.
    Under(usize),
    Full,
    /// The constraints conflict (the solve failed).
    Conflict,
}

impl SketchState {
    pub(crate) fn of(ss: &torno_engine::doc::SolvedSketch) -> SketchState {
        if !ss.report.shown_ok() {
            SketchState::Conflict
        } else if !crate::sketch_palette::has_geometry(&ss.sketch) {
            SketchState::Empty
        } else if ss.report.shown_dof() == 0 {
            SketchState::Full
        } else {
            SketchState::Under(ss.report.shown_dof())
        }
    }

    pub(crate) fn text(self) -> String {
        match self {
            SketchState::Conflict => torno_ui_text::tr("ui.constraints_conflict").to_string(),
            SketchState::Empty => torno_ui_text::tr("ui.no_geometry_yet").to_string(),
            SketchState::Full => torno_ui_text::tr("ui.fully_constrained").to_string(),
            SketchState::Under(dof) => torno_ui_text::format(
                if dof == 1 { "status.under_constrained_one" } else { "status.under_constrained" },
                &[("count", &dof.to_string())],
            ),
        }
    }

    /// The colour the sketch's curves take in this state, in the window's theme: the bar is
    /// window chrome, not part of the view.
    pub(crate) fn colour(self, t: &Tokens) -> Color32 {
        match self {
            SketchState::Conflict => t.error,
            SketchState::Empty => t.text_dim,
            SketchState::Full => t.sketch_fixed,
            SketchState::Under(_) => t.sketch,
        }
    }
}

/// What the bar shows now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Contents {
    /// "Editing Sketch1": the feature whose dialog edits it, else the sketch whose plane is being
    /// redefined, else the open sketch; nothing while idle or while a new feature is set up.
    pub editing: Option<String>,
    /// The open sketch's state.
    pub sketch: Option<SketchState>,
    /// The design's units (`mm`, `cm`, `m`, `in`, `ft`).
    pub units: String,
    /// The mouse mapping's name.
    pub navigation: String,
}

pub(crate) fn contents(app: &SolveApp) -> Contents {
    let st = crate::open_meshing::session_world(&app.session);
    let sketch = app.session.active_sketch.and_then(|id| st.sketch(id));
    let edited = app
        .dialog
        .as_ref()
        .and_then(|d| d.editing)
        .map(|(id, _)| id)
        .or(app.tree.redefine)
        .or(app.session.active_sketch)
        .and_then(|id| app.session.doc.feature(id).map(|f| f.name.clone()).or_else(|| st.sketch(id).map(|ss| ss.name.clone())));
    Contents {
        editing: edited.map(|name| torno_ui_text::format("status.editing", &[("name", &crate::i18n::tr_name(&name))])),
        sketch: sketch.map(SketchState::of),
        units: app.session.doc.units.clone(),
        navigation: crate::prefs::nav_preset(&app.preferences.nav).translated_label().to_string(),
    }
}

/// Draw the bar along the window's bottom edge. Call it before the panels and the viewport take
/// the rest of the window: the bar then spans the whole width and sits below History.
pub(crate) fn show(app: &mut SolveApp, ui: &mut egui::Ui) {
    app.shell.status_bar = None;
    if !shown(app) {
        return;
    }
    let t = Tokens::get();
    let contents = contents(app);
    let host = Container::new(ui.ctx(), Surface::ApplicationBar);
    let panel = host.edge("sc_status_bar", Edge::Bottom).exact_size(HEIGHT).show_separator_line(false);
    let response = host.show_edge(ui, panel, host.edge_frame(t.toolbar), |ui| paint(app, ui, &contents)).response;
    app.shell.status_bar = Some(response.rect);
    crate::scenario::publish_target("status:bar", response.rect);
}

/// The items, right-aligned from the window's right edge: units, the mouse mapping, the sketch's
/// state, what is being edited. The left end stays free (for next-step hints, #2325). An item
/// that would not fit is left out, the leftmost first.
fn paint(app: &mut SolveApp, ui: &mut egui::Ui, contents: &Contents) {
    let t = Tokens::get();
    let r = ui.max_rect();
    let painter = ui.painter().clone();
    painter.hline(r.x_range(), r.top() + 0.5, t.primary_border(t.border));
    let left = r.left() + t.space_8;
    let mut right = r.right() - t.space_6;

    // The units, then the mouse mapping: flat buttons that open their menus.
    let units = torno_ui_text::format("browser.units", &[("units", &contents.units)]);
    let button = menu_button(app, ui, r, right, Target::Units, &contents.units, &units, torno_ui_text::tr("status.units_tip"));
    let navigation = torno_ui_text::format("status.navigation", &[("mapping", &contents.navigation)]);
    let tip = torno_ui_text::tr("status.navigation_tip");
    let button = menu_button(app, ui, r, button.left() - t.space_4, Target::Navigation, &contents.navigation, &navigation, tip);
    right = button.left() - t.space_6;

    // The sketch's state, after a dot in its colour; then what is being edited.
    let mut items: Vec<(&str, String, Color32, Option<Color32>)> = Vec::new();
    if let Some(state) = contents.sketch {
        let colour = state.colour(&t);
        items.push(("status:sketch", state.text(), colour, Some(colour)));
    }
    if let Some(editing) = &contents.editing {
        items.push(("status:editing", editing.clone(), t.text_dim, None));
    }
    readings(ui, r, left, right, items);
}

/// Readings from `right` leftwards, a rule before each; those that would pass `left` are left
/// out. Returns where the last one starts.
fn readings(ui: &mut egui::Ui, r: Rect, left: f32, mut right: f32, items: Vec<(&str, String, Color32, Option<Color32>)>) -> f32 {
    let t = Tokens::get();
    let painter = ui.painter().clone();
    let font = FontId::proportional(t.font_body);
    for (handle, text, colour, dot) in items {
        let galley = painter.layout_no_wrap(text.clone(), font.clone(), colour);
        let dot_width = if dot.is_some() { t.space_8 + t.space_6 } else { 0.0 };
        let width = dot_width + galley.size().x;
        // A rule between this item and the one to its right.
        let rule = right - t.space_6;
        if rule - t.space_6 - width < left {
            break;
        }
        let half = (HEIGHT / 2.0 - t.space_6).min(r.height() / 2.0);
        t.secondary_vline(&painter, rule, (r.center().y - half)..=(r.center().y + half), t.border);
        let item = Rect::from_min_max(pos2(rule - t.space_6 - width, r.top()), pos2(rule - t.space_6, r.bottom()));
        if let Some(dot) = dot {
            painter.circle_filled(pos2(item.left() + t.space_4, item.center().y), t.space_3 + 0.5, dot);
        }
        painter.galley(pos2(item.left() + dot_width, item.center().y - galley.size().y / 2.0), galley, colour);
        ui.interact(item, egui::Id::unique(handle), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
        crate::scenario::publish_target(handle, item);
        right = item.left();
    }
    right
}

/// The narrowest History that has room for readings beside its features.
const INLINE_MIN: f32 = 860.0;

/// Whether the docked History ends with the readings, where it is wide enough.
pub(crate) fn in_history(app: &SolveApp) -> bool {
    app.preferences.history_status && !shown(app) && !app.embedded && app.ui.show_timeline
}

/// The readings at the right end of the History bar `r`. Returns where the features must end.
pub(crate) fn inline(app: &mut SolveApp, ui: &mut egui::Ui, r: Rect) -> f32 {
    if !in_history(app) || r.width() < INLINE_MIN {
        return r.right();
    }
    let t = Tokens::get();
    let contents = contents(app);
    let units = torno_ui_text::format("browser.units", &[("units", &contents.units)]);
    let row = Rect::from_center_size(r.center(), vec2(r.width(), HEIGHT));
    let button = menu_button(app, ui, row, r.right() - t.space_8, Target::Units, &contents.units, &units, torno_ui_text::tr("status.units_tip"));
    let grid = grid_button(app, ui, row, button.left() - t.space_4);
    let mut items: Vec<(&str, String, Color32, Option<Color32>)> = Vec::new();
    if let Some(state) = contents.sketch {
        let colour = state.colour(&t);
        items.push(("status:sketch", state.text(), colour, Some(colour)));
    }
    if let Some(text) = selected(app) {
        items.push(("status:selection", text, t.text_dim, None));
    }
    // The features keep the greater part of the bar.
    readings(ui, row, r.left() + r.width() * 0.5, grid.left() - t.space_4, items) - t.space_12
}

/// What is selected: its first sizes once they are measured, else how many things are.
fn selected(app: &SolveApp) -> Option<String> {
    let count = app.session.selection.len();
    if count == 0 {
        return None;
    }
    let sizes: Vec<String> = app.quick_measure.lines(app).into_iter().take(2).map(|(label, value)| format!("{label} {value}")).collect();
    Some(if sizes.is_empty() { torno_ui_text::format("status.selected", &[("count", &count.to_string())]) } else { sizes.join("   ") })
}

/// The grid's step in the view now, in the design's units and without idle zeros: `5 mm`.
fn grid_step(app: &SolveApp) -> String {
    let step = crate::prefs::show_mm(app, torno_engine::view::grid_step(app.cam.half_height()).0, 1);
    match step.split_once(' ') {
        Some((number, unit)) if number.contains('.') => format!("{} {unit}", number.trim_end_matches('0').trim_end_matches('.')),
        _ => step,
    }
}

/// The grid's step in the view now, a switch for the grid, its right edge at `right`.
fn grid_button(app: &mut SolveApp, ui: &mut egui::Ui, r: Rect, right: f32) -> Rect {
    let t = Tokens::get();
    let on = app.ui.show_grid;
    let step = grid_step(app);
    let text = torno_ui_text::format("status.grid", &[("step", &step)]);
    let painter = ui.painter().clone();
    let ink = if on { t.text } else { t.text_dim };
    let galley = painter.layout_no_wrap(text.clone(), FontId::proportional(t.font_body), ink);
    let button = Rect::from_min_max(pos2(right - galley.size().x - 2.0 * t.space_6, r.top() + t.space_3), pos2(right, r.bottom() - t.space_3));
    let response = ui.interact(button, egui::Id::unique("sc_status_grid"), Sense::click());
    if response.hovered() {
        painter.rect_filled(button, t.control_radius, t.hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    painter.galley(pos2(button.left() + t.space_6, button.center().y - galley.size().y / 2.0), galley, ink);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &text));
    crate::scenario::publish_target("status:grid", button);
    if response.backing_on_hover_text(torno_ui_text::tr("status.grid_tip")).clicked() {
        app.ui.show_grid = !on;
    }
    button
}

/// A flat button with the kit's dropdown chevron, its right edge at `right`; a click opens (or
/// closes) the `target` menu above the bar, its right edge on the button's.
#[expect(clippy::too_many_arguments)]
fn menu_button(app: &mut SolveApp, ui: &mut egui::Ui, r: Rect, right: f32, target: Target, text: &str, label: &str, tip: &str) -> Rect {
    let handle = if target == Target::Units { "status:units" } else { "status:navigation" };
    let t = Tokens::get();
    let painter = ui.painter().clone();
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(t.font_body), t.text);
    let chevron = t.space_10;
    let width = t.space_6 + galley.size().x + t.space_4 + chevron + t.space_6;
    let button = Rect::from_min_max(pos2(right - width, r.top() + t.space_3), pos2(right, r.bottom() - t.space_3));
    let response = ui.interact(button, egui::Id::unique(("sc_status_menu", handle)), Sense::click());
    let open = app.viewport.context_menu.is_some() && app.menu.target == target;
    if response.hovered() || open {
        painter.rect_filled(button, t.control_radius, t.hover);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let text_at = pos2(button.left() + t.space_6, button.center().y - galley.size().y / 2.0);
    painter.galley(text_at, galley, t.text);
    let chevron_rect = Rect::from_center_size(pos2(button.right() - t.space_6 - chevron / 2.0, button.center().y), vec2(chevron, chevron));
    crate::ui_kit::dropdown_indicator(&painter, chevron_rect, t.text_dim);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    crate::scenario::publish_target(handle, button);
    if response.backing_on_hover_text(tip).clicked() {
        crate::context_menu::toggle_for(app, button, button.right_top(), target);
    }
    button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sketch_states_take_their_texts_and_the_window_themes_sketch_colours() {
        crate::i18n::install();
        let t = Tokens::light();
        assert_eq!(SketchState::Full.text(), "Fully constrained");
        assert_eq!(SketchState::Conflict.text(), "Constraints conflict");
        assert_eq!(SketchState::Empty.text(), "No geometry yet");
        assert_eq!(SketchState::Under(1).text(), "Under constrained (1 degree of freedom)");
        assert_eq!(SketchState::Under(4).text(), "Under constrained (4 degrees of freedom)");
        assert_eq!(SketchState::Under(4).colour(&t), t.sketch);
        assert_eq!(SketchState::Full.colour(&t), t.sketch_fixed);
        assert_eq!(SketchState::Conflict.colour(&t), t.error);
        // Each state's text reads on the bar in both themes.
        for t in [Tokens::light(), Tokens::dark()] {
            for state in [SketchState::Under(2), SketchState::Full, SketchState::Conflict, SketchState::Empty] {
                let ratio = torno_theme::contrast_ratio(state.colour(&t), t.toolbar);
                assert!(ratio >= 3.0, "{state:?} on the bar: contrast {ratio:.2}");
            }
        }
    }
}
