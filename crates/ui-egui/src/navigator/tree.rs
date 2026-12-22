// SPDX-License-Identifier: MIT OR Apache-2.0
//! The rows of Torno's trees, drawn to NDL Engineering's tree row: a fold arrow, an optional
//! active mark, an icon and a name on the left, the eye and the row's own buttons in columns on the
//! right, a rounded tint for the selection, and hairlines that join a branch to what is in it.
//! Hosts give the content ([`Row`]) and act on what comes back ([`RowResp`]).
use crate::ink::Ink;
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, pos2, vec2};
use nodalia_theme::engineering::{layout, size};
use torno_ui_kit::BackingTooltipExt as _;
use torno_ui_kit::icons;
use torno_ui_kit::icons::glyphs::badge;

/// The height of a compact row.
const COMPACT_ROW: f32 = 28.0;
/// The space between a row's edge and what is in it.
const EDGE: f32 = 4.0;
/// The widths of the columns: fold arrow, eye, active mark, icon, colour, badge.
const FOLD: f32 = 16.0;
const EYE: f32 = 20.0;
const RADIO: f32 = 12.0;
const ICON: f32 = 16.0;
const SWATCH: f32 = 14.0;
const BADGE: f32 = 15.0;
/// The button after a name, and the gap that keeps clicks on the name off it.
const NAME_ACTION: f32 = 20.0;
const NAME_ACTION_GAP: f32 = 8.0;
/// The icon of a hidden or faded row.
const FADED: f32 = 0.4;
/// A drag over the eyes scrolls the rows when the pointer is this near their top or bottom edge,
/// by this many points a frame.
const DRAG_EDGE: f32 = 24.0;
const DRAG_SCROLL: f32 = 6.0;

/// Trailing tree action; disabled actions retain their reason and a scenario rectangle.
pub struct TreeAction<'a> {
    pub icon: &'a str,
    pub hover_only: bool,
    pub label: &'a str,
    pub reason: Option<&'a str>,
    pub target: &'a str,
}

#[derive(Default)]
pub struct Row<'a> {
    pub depth: usize,
    /// Compact single-line scene rows, with inset content and a trailing eye.
    pub compact: bool,
    /// Some(open) for rows that fold.
    pub fold: Option<bool>,
    /// Some(visible) for rows with an eye.
    pub eye: Option<bool>,
    /// The eye between the fold arrow and the radio, as before #8718, instead of at the row's end.
    pub eye_left: bool,
    pub icon: &'a str,
    pub label: &'a str,
    /// A stable automation identity when several rows have the same visible label.
    pub handle: Option<&'a str>,
    /// The label is a name someone gave (a body, sketch, component, …): it is shown as typed,
    /// not translated when it happens to match a UI label.
    pub name: bool,
    /// A slower second click on the label renames the row (the caller handles
    /// [`RowResp::slow_rename`]); the click is held back for the double-click delay.
    pub rename: bool,
    pub selected: bool,
    pub dim: bool,
    /// What Cut has marked, until Paste moves it: the row has a dashed outline.
    pub cut: bool,
    pub color: Option<Color32>,
    /// Draw the icon in this one colour instead of its artwork (a sketch's solve state, #7245).
    pub icon_ink: Option<Color32>,
    /// The row's tooltip (a sketch's solve state), after its full name when that is cut short.
    pub tip: Option<&'a str>,
    /// Component rows: is it the active one?
    pub radio: Option<bool>,
    /// Trailing badges: "lock", "pin".
    pub badges: &'a [&'a str],
    /// A button right after the name: (icon, tooltip label), e.g. a feature's profile sketch.
    pub action: Option<(&'a str, &'a str)>,
    /// A message id the row's tooltip names it by (a body row: mesh, surface or solid body).
    pub kind_tip: Option<&'a str>,
    /// Lit by the selection or the 3D view's pointer: the item's own row, or a row leading to it.
    pub mark: Mark,
    /// A feature that failed or built with a warning, or a folded row holding one: its mark at
    /// the row's end, the message in [`Row::status_tip`].
    pub status: Option<Status>,
    /// What [`Row::status`] says: the row's tooltip, in place of [`Row::tip`] (#8834).
    pub status_tip: Option<&'a torno_ui_kit::StatusTip>,
    /// Optional document appearance and shared trailing text slots.
    pub swatch: Option<Color32>,
    pub secondary: &'a str,
    pub count: &'a str,
    pub modified: bool,
    pub subtitle: &'a str,
    pub actions: &'a [TreeAction<'a>],
    pub radio_hint: &'a str,
    /// Bytes of the label to draw strong: the part a search matched. Kept only while the label is
    /// shown exactly as given (a name not reordered for right-to-left text).
    pub emphasis: Option<std::ops::Range<usize>>,
}

/// How a row relates to what the selection and the 3D view's pointer light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    /// A row a lit item is inside (its component, placement, folder or group): a faint bar.
    Branch,
    /// A lit item's own row: a solid bar, and the hover colour unless it is selected.
    Here,
}

/// A feature's build state as its row marks it; the worse one sorts last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Warning,
    Error,
}

impl Status {
    /// The icon and the scenario handle's word.
    pub fn icon(self) -> &'static str {
        match self {
            Status::Warning => "warning",
            Status::Error => "error",
        }
    }
}

/// What happened on a row.
#[derive(Default)]
pub struct RowResp {
    pub rect: Option<Rect>,
    /// Where the name is drawn, for editing it in place.
    pub label_rect: Option<Rect>,
    pub row_id: Option<egui::Id>,
    pub clicked: bool,
    pub double: bool,
    /// A slower second click on the row's name: rename it.
    pub slow_rename: bool,
    pub secondary: Option<Pos2>,
    pub fold: bool,
    /// The eye was clicked, or a drag over the eyes sets it (#9680, see [`eye_drag_id`]).
    pub eye: bool,
    pub eye_rect: Option<Rect>,
    pub radio: bool,
    /// The row's [`Row::action`] button was clicked.
    pub action: bool,
    pub hovered: bool,
    /// The row's response (drag and drop).
    pub resp: Option<egui::Response>,
    /// The press began on the fold arrow, eye or radio (not a drag of the row).
    pub on_control: bool,
    /// Centres of the fold arrow, eye and radio, for rows that publish them under other handles.
    pub fold_at: Option<Pos2>,
    pub eye_at: Option<Pos2>,
    pub radio_at: Option<Pos2>,
    /// Where the label starts.
    pub label_left: Option<f32>,
    pub actions: Vec<egui::Response>,
}

/// How a host shows a row's label: `name` when the label is a name someone gave (shown as typed,
/// with the host's own default names translated), otherwise a label the host may translate.
pub type RowNames = fn(label: &str, name: bool) -> String;

static ROW_NAMES: std::sync::OnceLock<RowNames> = std::sync::OnceLock::new();

/// Install the host's row-label translator, once per process, before the first frame. Calling
/// it again does nothing. Without one, a given name is shown as typed (in display order) and any
/// other label through the installed catalogs.
pub fn install_row_names(names: RowNames) {
    if ROW_NAMES.set(names).is_err() {
        log::debug!("a row-label translator is already installed");
    }
}

/// The text a row shows for `label`.
fn row_text(label: &str, name: bool) -> String {
    match ROW_NAMES.get() {
        Some(names) => names(label, name),
        None if name => torno_ui_text::bidi::visual(label).into_owned(),
        None => torno_ui_text::tr_label(label).to_string(),
    }
}

/// The state a drag over the eyes sets them to: the first eye's new state, while the button is
/// down (egui temporary data). Absent when no eye drag is under way.
pub fn eye_drag_id() -> egui::Id {
    egui::Id::unique("sc_tree_eye_drag")
}

/// Where the next row of this kind is laid out: what the Browser culls by and [`tree_row`] draws in.
pub fn tree_row_rect(ui: &egui::Ui, row: &Row<'_>) -> Rect {
    let second_line = if row.compact || row.subtitle.is_empty() { 0.0 } else { size::CAPTION + 4.0 };
    Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), line_height(row) + second_line))
}

/// The height of a row's first line, which holds its controls and its name.
fn line_height(row: &Row<'_>) -> f32 {
    if row.compact { COMPACT_ROW } else { super::TREE_ROW_HEIGHT }
}

/// The parts of a row a click can land on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The row itself: select, open, drag.
    Body,
    Fold,
    Eye,
    Radio,
    /// The buttons at the row's end, which are widgets of their own.
    Actions,
    /// The button after the name.
    NameAction,
}

/// A row's controls, placed once from its rectangle: the same areas are drawn, hit and published.
struct Slots {
    /// Where the depth puts the row's first control.
    start: f32,
    /// The middle of the row's first line.
    middle: f32,
    fold: Rect,
    eye: Rect,
    radio: Rect,
    /// Where the icon, the colour or the name starts.
    content: f32,
    /// Where the name and what trails it must end.
    end: f32,
    actions: f32,
    action_width: f32,
}

impl Slots {
    fn new(ui: &egui::Ui, r: Rect, row: &Row<'_>) -> Slots {
        let middle = r.top() + line_height(row) / 2.0;
        let column = |center: f32, width: f32| Rect::from_center_size(pos2(center, middle), vec2(width, line_height(row)));
        let action_width = if row.compact { 18.0 } else { 24.0 };
        let actions = (r.right() - EDGE - action_width * row.actions.len() as f32).max(r.left());
        let start = r.left() + EDGE + row.depth as f32 * layout::TREE_INDENT;
        let fold = column(start + FOLD / 2.0, FOLD + 4.0);
        let mut x = start + FOLD;
        // The eyes stand in one column at the row's end, clear of a scroll bar floating over them,
        // or beside the fold arrow for a host that asks for it.
        let beside = row.eye_left && !row.compact;
        let eye = if beside {
            x += EYE;
            column(x - EYE / 2.0, EYE)
        } else {
            let scroll = &ui.spacing().scroll;
            let bar = if scroll.floating { (scroll.bar_width + scroll.bar_outer_margin - scroll.floating_allocated_width).max(0.0) } else { 0.0 };
            column(actions.min(r.right() - bar) - EYE / 2.0, EYE)
        };
        x += if row.compact { 0.0 } else { 4.0 };
        let radio = column(x + 6.0 + RADIO / 2.0, RADIO + 4.0);
        if row.radio.is_some() {
            x += RADIO + 12.0;
        }
        let end = if row.eye.is_some() && !beside { eye.left() - 4.0 } else { actions };
        Slots { start, middle, fold, eye, radio, content: x, end, actions, action_width }
    }

    fn part_at(&self, row: &Row<'_>, name_action: Option<Rect>, p: Pos2) -> Part {
        if !row.actions.is_empty() && p.x >= self.actions {
            Part::Actions
        } else if row.fold.is_some() && self.fold.x_range().contains(p.x) {
            Part::Fold
        } else if row.eye.is_some() && self.eye.x_range().contains(p.x) {
            Part::Eye
        } else if row.radio.is_some() && self.radio.x_range().contains(p.x) {
            Part::Radio
        } else if name_action.is_some_and(|r| r.contains(p)) {
            Part::NameAction
        } else {
            Part::Body
        }
    }
}

/// One line of `text` that ends in an ellipsis past `room`.
fn one_line(painter: &egui::Painter, mut job: egui::text::LayoutJob, room: f32) -> std::sync::Arc<egui::Galley> {
    job.wrap = egui::text::TextWrapping { max_width: room.max(0.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    painter.layout_job(job)
}

fn caption_line(painter: &egui::Painter, text: &str, color: Color32, room: f32) -> std::sync::Arc<egui::Galley> {
    one_line(painter, egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(size::CAPTION), color), room)
}

/// The row's name as laid out, the part a search matched in the strong face.
fn name_job(row: &Row<'_>, shown: &str, color: Color32) -> egui::text::LayoutJob {
    let strong = torno_ui_kit::type_face::semibold(size::BODY);
    let plain = if row.selected { strong.clone() } else { FontId::proportional(size::BODY) };
    // The match is in the label as given: it says nothing about a translated or reordered one.
    let matched = row.emphasis.clone().filter(|_| shown == row.label);
    let parts = matched.and_then(|m| Some((shown.get(..m.start)?, shown.get(m.clone())?, shown.get(m.end..)?)));
    let (before, hit, after) = parts.unwrap_or((shown, "", ""));
    let mut job = egui::text::LayoutJob::default();
    for (text, font) in [(before, &plain), (hit, &strong), (after, &plain)] {
        if !text.is_empty() {
            job.append(text, 0.0, egui::TextFormat::simple(font.clone(), color));
        }
    }
    job
}

/// Draw one row and tell what happened on it. The row is one widget with a stable `id`, so a press
/// and its release stay on the same row while others open or close, and where a click lands says
/// what it does: a click on the arrow or the eye never also selects the row or starts its drag.
pub fn tree_row(ui: &mut egui::Ui, id: egui::Id, row: &Row) -> RowResp {
    let r = tree_row_rect(ui, row);
    if !ui.is_rect_visible(r) {
        ui.allocate_space(r.size());
        return RowResp { rect: Some(r), ..Default::default() };
    }
    let ink = Ink::get();
    let handle = row.handle.unwrap_or(row.label);
    let publish = |what: &str, at: Pos2| torno_ui_registry::publish_handle(&format!("{what}:{handle}"), at);
    let (r, _) = ui.allocate_exact_size(r.size(), Sense::hover());
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let pointer = ui.input(|i| i.pointer.hover_pos());
    // egui reports no hover while something is dragged; the row under it is where it would land.
    let carried_over = egui::DragAndDrop::has_any_payload(ui.ctx()) && pointer.is_some_and(|p| r.contains(p));
    let mut out = RowResp { rect: Some(r), row_id: Some(id), hovered: resp.hovered() || carried_over, ..Default::default() };
    let slots = Slots::new(ui, r, row);
    let cy = slots.middle;

    row_ground(ui, r, row, resp.hovered(), &ink);
    if !row.compact {
        depth_guides(ui, r, row.depth, &ink);
    }
    publish("indent", pos2(slots.start, cy));
    out.actions = row_actions(ui, r, row, &slots, pointer);

    // The name comes before the rest is hit-tested: the button after it sits where the name ends.
    let mut x = slots.content;
    if !row.icon.is_empty() && !(row.compact && row.swatch.is_some()) {
        let at = Rect::from_center_size(pos2(x + ICON / 2.0, cy), vec2(ICON, ICON));
        let opacity = if row.dim { FADED } else { 1.0 };
        match row.icon_ink {
            Some(one) => icons::paint_ink(ui.painter(), at, row.icon, one.gamma_multiply(opacity)),
            None => icons::paint_icon(ui.painter(), at, row.icon, opacity),
        }
        x += ICON + 6.0;
    }
    if let Some(color) = row.swatch {
        ui.painter().circle(pos2(x + SWATCH / 2.0, cy), SWATCH / 2.0, color, Stroke::new(1.0, ink.control_border));
        x += SWATCH + 6.0;
    }
    let badges = row.badges.len() as f32 * BADGE;
    let right = trailing(ui, r, row, handle, &slots, x, slots.end - badges, &ink);
    if !row.compact && !row.subtitle.is_empty() {
        let line = caption_line(ui.painter(), row.subtitle, ink.text_dim, right - x);
        ui.painter().galley(pos2(x, r.top() + line_height(row)), line, ink.text_dim);
    }
    let room = (right - x - if row.action.is_some() { NAME_ACTION_GAP + NAME_ACTION } else { 0.0 }).max(0.0);
    out.label_left = Some(x);
    out.label_rect = Some(Rect::from_min_max(pos2(x, r.top() + 1.0), pos2(x + room, r.top() + line_height(row) - 1.0)));
    let color = match (row.selected, row.color, row.dim) {
        (true, ..) => torno_theme::TabAccent::current(ui.ctx()).ink,
        (false, Some(color), _) => color,
        (false, None, true) => ink.text_dim,
        (false, None, false) => ink.text,
    };
    let shown = row_text(row.label, row.name);
    let name = one_line(ui.painter(), name_job(row, &shown, color), room);
    let elided = name.elided;
    let name_rect = Rect::from_min_size(pos2(x, cy - name.size().y / 2.0), name.size());
    torno_ui_registry::publish_rect(&format!("row_label:{handle}"), name_rect);
    ui.painter().galley(name_rect.min, name, color);
    // The gap before the button is the row's, and wider than a click's slop (6 points): a click
    // just past the name selects the row and never presses the button.
    let name_action = row.action.map(|_| Rect::from_min_size(pos2(name_rect.right() + NAME_ACTION_GAP, r.top()), vec2(NAME_ACTION, r.height())));
    let mut badge_x = name_action.map_or(name_rect.right(), |r| r.right()) + 6.0;
    for name in row.badges {
        badge_x = badge_x.min(slots.end - BADGE);
        badge(ui.painter(), Rect::from_center_size(pos2(badge_x + 6.0, cy), vec2(12.0, 12.0)), name, ink.text_dim);
        badge_x += BADGE;
    }
    if row.cut {
        let edge = r.shrink(2.0);
        let corners = [edge.left_top(), edge.right_top(), edge.right_bottom(), edge.left_bottom(), edge.left_top()];
        ui.painter().add(egui::Shape::dashed_line(&corners, Stroke::new(1.0, ink.text_dim), 4.0, 3.0));
    }

    let part = |p: Option<Pos2>| p.map_or(Part::Body, |p| slots.part_at(row, name_action, p));
    let pressed_on = part(ui.input(|i| i.pointer.press_origin()));
    let hovered_on = part(resp.hover_pos());
    let clicked = |on: Part| resp.clicked() && part(resp.interact_pointer_pos()) == on;

    if let Some(open) = row.fold {
        let color = if hovered_on == Part::Fold { ink.text } else { ink.text_dim };
        torno_ui_kit::disclosure(ui.painter(), slots.fold.center(), open, color);
        out.fold = clicked(Part::Fold);
        out.fold_at = Some(slots.fold.center());
        publish("fold", slots.fold.center());
    }
    if let Some(shown) = row.eye {
        out.eye = clicked(Part::Eye);
        out.eye |=
            eye_drag(ui, r, shown, resp.drag_started() && pressed_on == Part::Eye, pointer.is_some_and(|p| part(Some(p)) == Part::Eye), slots.eye);
        out.eye_rect = Some(slots.eye.intersect(ui.clip_rect()));
        out.eye_at = Some(slots.eye.center());
        // A quiet column: what is shown needs no mark until the pointer is on its row, so the
        // crossed eyes of what is hidden are what stands out.
        let quiet = shown && !(out.hovered || row.selected || eye_dragging(ui));
        let opacity = match (quiet, hovered_on == Part::Eye, shown) {
            (true, ..) => 0.0,
            (_, true, _) => 1.0,
            (_, _, true) => 0.75,
            (_, _, false) => 0.55,
        };
        if opacity > 0.0 {
            let at = Rect::from_center_size(slots.eye.center(), vec2(15.0, 15.0));
            icons::paint_icon(ui.painter(), at, if shown { "eye" } else { "suppress" }, opacity);
        }
        publish("eye", slots.eye.center());
    }
    if let Some(active) = row.radio {
        let at = slots.radio.center();
        if active {
            ui.painter().circle_filled(at, RADIO / 2.0, ink.accent.gamma_multiply(0.25));
            ui.painter().circle_filled(at, 3.0, ink.accent);
        } else {
            let color = if hovered_on == Part::Radio { ink.text } else { ink.nav_dim };
            ui.painter().circle_stroke(at, RADIO / 2.0 - 1.0, Stroke::new(1.0, color));
        }
        out.radio = clicked(Part::Radio);
        out.radio_at = Some(at);
        publish("radio", at);
    }
    if let (Some((icon, _)), Some(at)) = (row.action, name_action) {
        let hot = hovered_on == Part::NameAction;
        if hot {
            ui.painter().rect_filled(at.shrink2(vec2(0.0, 3.0)), 5, ink.nav_press);
        }
        icons::paint_icon(ui.painter(), Rect::from_center_size(at.center(), vec2(14.0, 14.0)), icon, if hot { 1.0 } else { 0.6 });
        out.action = clicked(Part::NameAction);
        publish("action", at.center());
    }
    publish("row", r.center());

    let resp = row_tip(resp, row, hovered_on, &shown, elided, &slots);
    out.on_control = pressed_on != Part::Body;
    let on_body = part(resp.interact_pointer_pos()) == Part::Body;
    out.clicked = resp.clicked() && on_body;
    out.double = resp.double_clicked() && on_body;
    if resp.secondary_clicked() {
        out.secondary = resp.interact_pointer_pos().or(Some(r.left_bottom()));
    }
    out.resp = Some(resp);
    out
}

/// What lies under a row: the selection's tint, or a lighter one for the row under the pointer,
/// what the 3D view's pointer is on, and the rows that lead to it.
fn row_ground(ui: &egui::Ui, r: Rect, row: &Row<'_>, hovered: bool, ink: &Ink) {
    let fill = if row.selected {
        torno_theme::TabAccent::current(ui.ctx()).soft
    } else if hovered || row.mark == Mark::Here {
        ink.hover
    } else if row.mark == Mark::Branch && !row.compact {
        ink.hover.gamma_multiply(0.45)
    } else {
        return;
    };
    // A hair apart, so neighbouring rows read as separate pills.
    ui.painter().rect_filled(r.shrink2(vec2(0.0, 0.5)), layout::ROW_RADIUS, fill);
}

/// A hairline under each open branch's arrow, down the rows inside it.
fn depth_guides(ui: &egui::Ui, r: Rect, depth: usize, ink: &Ink) {
    for level in 0..depth {
        let x = r.left() + EDGE + level as f32 * layout::TREE_INDENT + FOLD / 2.0;
        ui.painter().vline(x.round() + 0.5, r.y_range(), Stroke::new(1.0, ink.border));
    }
}

/// The buttons at a row's end. One that shows only under the pointer keeps its place and its
/// tooltip, so nothing moves when the pointer comes.
fn row_actions(ui: &mut egui::Ui, r: Rect, row: &Row<'_>, slots: &Slots, pointer: Option<Pos2>) -> Vec<egui::Response> {
    let lit = row.selected || pointer.is_some_and(|p| r.contains(p));
    let mut responses = Vec::with_capacity(row.actions.len());
    for (index, action) in row.actions.iter().enumerate() {
        let center = pos2(slots.actions + (index as f32 + 0.5) * slots.action_width, slots.middle);
        let at = Rect::from_center_size(center, vec2(slots.action_width, 24.0));
        let mut button = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(action.target));
        if action.reason.is_some() {
            button.disable();
        }
        let response = if lit || !action.hover_only {
            torno_ui_kit::quiet_icon_button_at(&mut button, at, action.icon, action.label)
        } else {
            let id = button.scope_id().with(action.target);
            button.interact(at, id, Sense::hover())
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, action.reason.is_none(), action.label));
        torno_ui_registry::publish_rect(action.target, at);
        responses.push(match action.reason {
            Some(reason) => response.backing_on_disabled_hover_text(format!("{}\n{reason}", action.label)),
            None => {
                torno_ui_registry::publish_target(action.target, at);
                response.backing_on_hover_text(action.label)
            }
        });
    }
    responses
}

/// What stands between the name and the row's end, laid from the right: the build state, the
/// count and secondary texts, the mark of an unsaved change. Returns where the name must stop.
#[expect(clippy::too_many_arguments, reason = "one row's layout, read once")]
fn trailing(ui: &egui::Ui, r: Rect, row: &Row<'_>, handle: &str, slots: &Slots, left: f32, end: f32, ink: &Ink) -> f32 {
    let mut right = end;
    if let Some(status) = row.status {
        let at = Rect::from_center_size(pos2(right - 8.0, slots.middle), vec2(14.0, 14.0));
        icons::paint_icon(ui.painter(), at, status.icon(), 1.0);
        torno_ui_registry::publish_handle(&format!("status:{}:{handle}", status.icon()), at.center());
        right = at.left() - 5.0;
    }
    let share = if row.compact { 0.65 } else { 0.45 };
    let inline_subtitle = if row.compact { row.subtitle } else { "" };
    for text in [row.count, row.secondary, inline_subtitle].into_iter().filter(|text| !text.is_empty()) {
        let line = caption_line(ui.painter(), text, ink.text_dim, (right - left) * share);
        right -= line.size().x;
        ui.painter().with_clip_rect(ui.clip_rect().intersect(r)).galley(pos2(right, slots.middle - line.size().y / 2.0), line, ink.text_dim);
        right -= 6.0;
    }
    if row.modified {
        ui.painter().circle_filled(pos2(right - 5.0, slots.middle), 2.5, ink.accent);
        right -= 10.0;
    }
    right
}

fn eye_dragging(ui: &egui::Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(eye_drag_id())).is_some()
}

/// A press on an eye that becomes a drag sets the other state on it and on every eye the pointer
/// then passes over (#9680). Whether this row's eye is to change.
fn eye_drag(ui: &egui::Ui, r: Rect, shown: bool, started: bool, over: bool, eye: Rect) -> bool {
    if started {
        ui.data_mut(|d| d.insert_temp(eye_drag_id(), !shown));
        return true;
    }
    let Some(target) = ui.data(|d| d.get_temp::<bool>(eye_drag_id())) else { return false };
    let held = ui.input(|i| i.pointer.primary_down().then(|| i.pointer.hover_pos()).flatten());
    let Some(p) = held.filter(|_| over && ui.rect_contains_pointer(eye)) else { return false };
    let clip = ui.clip_rect();
    let beyond = if p.y < clip.top() + DRAG_EDGE {
        Some(clip.top() - DRAG_SCROLL)
    } else if p.y > clip.bottom() - DRAG_EDGE {
        Some(clip.bottom() + DRAG_SCROLL)
    } else {
        None
    };
    if let Some(y) = beyond {
        ui.scroll_to_rect(Rect::from_min_size(pos2(r.left(), y), vec2(1.0, 1.0)), None);
    }
    ui.ctx().request_repaint();
    target != shown
}

/// The row's tooltip: what the control under the pointer does, else what the row has to say (its
/// build state, its kind or state, its trailing texts), with the full name when it is cut short.
fn row_tip(resp: egui::Response, row: &Row<'_>, on: Part, shown: &str, elided: bool, slots: &Slots) -> egui::Response {
    use torno_ui_text::tr;
    let control = match on {
        Part::Fold => Some(tr(if row.fold == Some(true) { "ui.collapse" } else { "ui.expand" })),
        Part::Eye => Some(tr(if row.eye == Some(true) { "ui.hide" } else { "ui.show" })),
        Part::Radio if !row.radio_hint.is_empty() => Some(row.radio_hint),
        Part::Radio => Some(tr(if row.radio == Some(true) { "ui.active_component" } else { "ui.activate" })),
        Part::NameAction => row.action.map(|(_, tip)| torno_ui_text::tr_label(tip)),
        Part::Body | Part::Actions => None,
    };
    if let Some(tip) = control {
        if on == Part::Eye && !row.compact && !row.eye_left {
            // Beside the eye, not under the name at the other end of the row.
            let mut eye = resp.clone();
            (eye.rect, eye.interact_rect) = (slots.eye, slots.eye);
            eye.backing_on_hover_text(tip);
            return resp;
        }
        return resp.backing_on_hover_text(tip);
    }
    if let Some(status) = row.status_tip {
        return resp.backing_on_hover_status(status);
    }
    let mut lines: Vec<&str> = Vec::new();
    match row.kind_tip.map(tr).or(row.tip) {
        Some(state) => {
            if elided {
                lines.push(shown);
            }
            lines.push(state);
        }
        None => {
            lines.extend([row.secondary, row.count].into_iter().filter(|text| !text.is_empty()));
            if elided || !lines.is_empty() {
                lines.insert(0, shown);
            }
        }
    }
    if lines.is_empty() { resp } else { resp.backing_on_hover_text(lines.join("\n")) }
}

/// Tree-card title band with compact lens controls and a quiet search action.
pub fn tree_header(ui: &mut egui::Ui, title: &str, lens: &mut usize, labels: &[&str], search_label: &str) -> bool {
    let t = Ink::get();
    let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.form_header_height), Sense::hover());
    let search = Rect::from_center_size(pos2(band.right() - t.space_8 - t.space_12, band.center().y), vec2(t.space_24, t.space_24));
    let response = torno_ui_kit::quiet_icon_button_at(ui, search, "zoom", search_label);
    torno_ui_registry::publish_target("render:tree:search", search);
    let lens_width = labels
        .iter()
        .map(|label| {
            ui.painter().layout_no_wrap((*label).into(), torno_ui_kit::type_face::semibold(t.font_small), t.text).size().x + t.space_16 + t.space_4
        })
        .sum::<f32>();
    let lens_rect = Rect::from_min_max(
        pos2((search.left() - t.space_8 - lens_width).max(band.left() + t.space_24 * 2.0), band.center().y - (t.control_height - t.space_4) / 2.0),
        pos2(search.left() - t.space_8, band.bottom()),
    );
    // The header band already owns this space. A scoped layout would advance the
    // parent's cursor to the shorter lens control and pull the first row into the header.
    let mut lens_ui = ui.new_child(egui::UiBuilder::new().max_rect(lens_rect).id_salt("tree_header_lens"));
    torno_ui_kit::segmented(
        &mut lens_ui,
        lens,
        labels,
        torno_ui_kit::Segments {
            small: true,
            compact: true,
            workspace_accent: true,
            proportional: true,
            targets: &["render:tree:by-object", "render:tree:by-look"],
            ..Default::default()
        },
    );
    let title_rect =
        Rect::from_min_max(band.min + vec2(t.space_12, 0.0), pos2((lens_rect.left() - t.space_8).max(band.left() + t.space_12), band.bottom()));
    torno_ui_kit::text::paint_text(ui, title_rect, title, torno_ui_kit::type_face::semibold(t.font_heading), t.text, false);
    t.secondary_hline(ui.painter(), band.x_range(), band.bottom(), t.dialog_rule);
    response.clicked()
}
