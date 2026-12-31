// SPDX-License-Identifier: MIT OR Apache-2.0
//! Ribbon panel row, responsive fitting, button label layout, group dropdown lists & icon grids,
//! drag-and-drop reordering, and deferred persistent command painting.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use egui::layers::ShapeIdx;
use egui::style::ScrollAnimation;
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, Context, CornerRadius, DragAndDrop, FocusDirection, FontId, Galley, Id, Key, Label, LayerId, Order, Painter, Pos2, Rect,
    Response, RichText, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use nodalia_theme::engineering::{layout, ribbon_fit, size};
use nodalia_theme::for_egui::color as ndl_color;
use torno_theme::TabAccent;
use torno_ui_kit::BackingTooltipExt as _;
use torno_ui_kit::icons::{self, glyphs};
use torno_ui_kit::{
    Container, Menu, MenuItem, ReorderPayload, Surface, command_menu_button, insertion_marker, native_button_focus, persistent_button_shape,
    type_face,
};
use torno_ui_registry::{publish_count, publish_handle, publish_rect, publish_target};

pub use torno_ui_kit::ribbon_paint::{dropdown_arrow, galley_at, text};

pub const COLLAPSED_WIDTH: f32 = 72.0;
pub const PANEL_GAP: f32 = 1.0;
pub const GROUP_HEIGHT: f32 = 95.0;
pub const BUTTON_HEIGHT: f32 = 66.0;
pub const ICON_BUTTON_HEIGHT: f32 = 36.0;
pub const ICON_GROUP_HEIGHT: f32 = 66.0;

pub const BUTTON_GAP: f32 = 6.0;
pub const BUTTON_MIN_WIDTH: f32 = 54.0;
pub const BUTTON_MAX_WIDTH: f32 = 81.0;
/// Where a label breaks into two lines; only a single word that is longer widens its button past it.
pub const BUTTON_WRAP_WIDTH: f32 = 76.0;
pub const BUTTON_LABEL_PADDING: f32 = 8.0;
/// What a family's button takes beside its label, for the arrow of its menu.
pub const SPLIT_ROOM: f32 = 12.0;
pub const BUTTON_LABEL_TOP: f32 = 35.0;
pub const BUTTON_LABEL_BOTTOM: f32 = 2.0;
/// The room between the tab row and the buttons.
pub const BUTTON_TOP: f32 = 5.0;
pub const SECTION_HEIGHT: f32 = 20.0;
pub const MORE_ROOM: f32 = 40.0;

pub const GALLERY_WIDTH: f32 = 82.0;
pub const CARD_INSET: f32 = 4.0;

pub const ROW_H: f32 = 30.0;

pub const GRID_CELL: f32 = 48.0;
pub const GRID_COLUMNS: usize = 5;
pub const GRID_ROWS: usize = 3;
pub const GRID_HEADING: f32 = 24.0;
pub const GROUP_COLUMNS: usize = 2;
pub const PIN_DELAY: f64 = 2.0;

const LABEL_SIZE: f32 = 12.0;
const GRID_ICON_SIDE: f32 = 32.0;
const MIN_MENU_WIDTH: f32 = 200.0;
const GALLERY_CELL_STRIDE: f32 = 27.0;
const GALLERY_CELL_W: f32 = 24.0;
const GALLERY_CELL_H: f32 = 20.0;
const GALLERY_ROW_STRIDE: f32 = 23.0;
const GALLERY_ICON_SIDE: f32 = 15.0;
const EXIT_MIN_WIDTH: f32 = 80.0;
const EXIT_GAP: f32 = 4.0;
const MORE_BUTTON_WIDTH: f32 = 38.0;
const MENU_TIP_GAP: f32 = 6.0;
const MENU_PIN_RESERVE: f32 = 26.0;
const HELP_TIP_MAX_WIDTH: f32 = 300.0;
const THIN_STROKE: f32 = 1.0;

struct Palette {
    text: Color32,
    text_dim: Color32,
    hover: Color32,
    border: Color32,
    /// Between groups: quieter than a control's outline.
    divider: Color32,
    panel: Color32,
    toolbar: Color32,
    accent: Color32,
    accent_soft: Color32,
    selected_ink: Color32,
    error: Color32,
    radius_sm: u8,
    font_micro: f32,
    font_small: f32,
    font_caption: f32,
    font_body: f32,
    font_button: f32,
}

impl Palette {
    fn current() -> Self {
        let p = torno_theme::ndl::palette(torno_theme::is_dark());
        Self {
            text: ndl_color(p.text_primary),
            text_dim: ndl_color(p.text_secondary),
            hover: ndl_color(p.control_bg_hover),
            border: ndl_color(p.border_default),
            divider: ndl_color(p.border_subtle),
            panel: ndl_color(p.surface_panel),
            toolbar: ndl_color(p.surface_raised),
            accent: ndl_color(p.accent_default),
            accent_soft: ndl_color(p.accent_subtle),
            selected_ink: ndl_color(p.accent_text),
            error: ndl_color(p.status_danger_fg),
            radius_sm: layout::ROW_RADIUS as u8,
            font_micro: size::CAPTION - 1.0,
            font_small: size::CAPTION,
            font_caption: size::CAPTION,
            font_body: LABEL_SIZE,
            font_button: LABEL_SIZE,
        }
    }
}

/// How a ribbon group is represented after responsive fitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Buttons,
    Collapsed,
    More,
}

/// Desired and minimum horizontal width of one item in a ribbon panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ButtonSize {
    pub width: f32,
    pub min_width: f32,
}

/// Width requirements for every button/block in a ribbon panel.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelSize {
    pub buttons: Vec<ButtonSize>,
}

/// Responsive layout decision for one ribbon panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub fit: Fit,
    pub shown: usize,
    pub widths: Vec<f32>,
}

impl Plan {
    /// Builds an uncollapsed, untrimmed plan displaying every button at full width.
    pub fn full(panel: &PanelSize) -> Self {
        Self { fit: Fit::Buttons, shown: panel.buttons.len(), widths: panel.buttons.iter().map(|b| b.width).collect() }
    }

    /// Occupied horizontal width of this panel on the ribbon row.
    pub fn width(&self) -> f32 {
        match self.fit {
            Fit::More => 0.0,
            Fit::Collapsed => COLLAPSED_WIDTH,
            Fit::Buttons => panel_width(self.widths.get(..self.shown).unwrap_or_default()),
        }
    }
}

/// Registry handle prefixes published while rendering a ribbon [`Row`].
#[derive(Clone, Copy, Debug)]
pub struct Handles<'a> {
    pub button: &'a [&'a str],
    pub button_rect: &'a str,
    pub split: &'a str,
    pub cell: &'a [&'a str],
    pub collapsed: &'a str,
    pub section: &'a str,
    pub section_target: &'a str,
    pub group: &'a str,
    pub running: &'a str,
    pub reveal: &'a str,
    pub more: &'a str,
    pub more_row: &'a str,
    pub collapsed_count: &'a str,
    pub more_count: &'a str,
    pub trimmed_count: &'a str,
    pub drag: &'a str,
    pub drag_remove: &'a str,
}

/// Input data for a complete ribbon panel row.
pub struct Row<'a> {
    pub groups: Vec<Group<'a>>,
    pub labels: bool,
    pub accent: TabAccent,
    pub exit: bool,
    pub reveal: Option<Reveal<'a>>,
    pub more_tip: &'a str,
    pub handles: Handles<'a>,
}

/// Command-search reveal highlight targeting one command id.
#[derive(Clone, Copy, Debug)]
pub struct Reveal<'a> {
    pub id: &'a str,
    pub preview: bool,
    pub strength: f32,
}

/// One ribbon group (promoted buttons, optional gallery cells, overflow commands, and section footer).
pub struct Group<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub label: &'a str,
    pub tip: &'a str,
    pub buttons: Vec<Button<'a>>,
    pub cells: Vec<Button<'a>>,
    pub commands: Vec<&'a str>,
    pub icon: Option<&'a str>,
    pub enabled: bool,
    pub open: bool,
    pub running: Option<&'a str>,
    pub more: Vec<MoreRow<'a>>,
}

/// One promoted button or gallery cell within a ribbon [`Group`].
pub struct Button<'a> {
    pub id: &'a str,
    pub run: &'a str,
    pub label: &'a str,
    pub name: &'a str,
    pub icon: &'a str,
    pub size: ButtonSize,
    pub enabled: bool,
    pub planned: bool,
    pub pressed: bool,
    pub exit: bool,
    pub split: Option<Split<'a>>,
    pub app_paints: bool,
    pub covers: &'a [&'a str],
}

/// Lower/trailing split dropdown metadata for a family button.
#[derive(Clone, Copy, Debug)]
pub struct Split<'a> {
    pub key: &'a str,
    pub title: &'a str,
    pub name: &'a str,
}

/// Command entry rendered inside the overflow `»` menu when a group moves to [`Fit::More`].
pub struct MoreRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub shortcut: &'a str,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub hint: Option<&'a str>,
}

/// Surface from which a ribbon [`Action::Run`] originated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Button,
    Cell,
    More,
}

/// User action produced during [`show`].
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Run { id: String, rect: Rect, place: Place },
    Menu { id: String, at: Pos2 },
    Section { group: usize },
    Open { group: usize },
    Drop { id: String, group: usize, before: Option<String> },
}

/// Drawn geometry and responses for one button or gallery cell.
pub struct Drawn {
    pub group: usize,
    pub index: usize,
    pub cell: bool,
    pub whole: Rect,
    pub rect: Rect,
    pub response: Response,
    pub split: Option<Response>,
    pub deferred: Option<Deferred>,
}

/// Drawn layout summary for one visible ribbon group.
pub struct GroupOut {
    pub group: usize,
    pub rect: Rect,
    pub label: Rect,
    pub label_response: Response,
    pub collapsed: bool,
    pub trimmed: bool,
    pub buttons: usize,
    pub cells: bool,
    pub slots: Vec<Rect>,
    pub hot: bool,
    pub previewed: bool,
}

/// Aggregate result returned by [`show`].
pub struct Out {
    pub actions: Vec<Action>,
    pub groups: Vec<GroupOut>,
    pub buttons: Vec<Drawn>,
}

/// User action returned by a ribbon list or grid menu item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAction {
    Run(Rect),
    Menu(Pos2),
    TogglePin,
}

/// Hover tooltip content for a [`MenuEntry`].
#[derive(Clone, Copy, Debug)]
pub enum RowTip<'a> {
    Plain(&'a str),
    Help { text: &'a str, help: Option<&'a str> },
}

/// One command row or grid cell inside a ribbon group menu.
#[derive(Clone, Copy, Debug)]
pub struct MenuEntry<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub icon: &'a str,
    pub shortcut: &'a str,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub pinned: bool,
    pub tip: Option<RowTip<'a>>,
    pub app_paints: bool,
}

/// Shared styling, focus namespace, and registry handle prefixes for group menus.
#[derive(Clone, Copy, Debug)]
pub struct MenuStyle<'a> {
    pub pin_tip: &'a str,
    pub unpin_tip: &'a str,
    pub accent: TabAccent,
    pub focus: Id,
    pub entry: &'a [&'a str],
    pub pin: &'a str,
    pub hot: &'a str,
    pub reveal: &'a str,
}

impl MenuStyle<'_> {
    /// Stable widget/focus id for command `id` within this menu.
    pub fn focus_id(&self, id: &str) -> Id {
        self.focus.with(id)
    }
}

/// Computed 2D layout for an icon-grid group menu.
#[derive(Debug)]
pub struct GridLayout<'a> {
    pub cells: Vec<(Rect, (usize, usize))>,
    pub headings: Vec<(Pos2, f32, &'a str)>,
    pub separators: Vec<f32>,
    pub size: Vec2,
}

/// Directional navigation step in an icon-grid group menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GridKey {
    Left,
    Right,
    Up,
    Down,
}

/// Drawn geometry and optional deferred paint handle for one grid cell.
pub struct GridCell {
    pub index: usize,
    pub rect: Rect,
    pub response: Response,
    pub deferred: Option<Deferred>,
}

/// Aggregate result returned by [`grid`].
pub struct GridOut {
    pub action: Option<(usize, MenuAction)>,
    pub cells: Vec<GridCell>,
}

/// Reserved paint slots allowing the host to finish persistent command state after layout.
pub struct Deferred {
    pub response: Response,
    pub painter: Painter,
    pub rect: Rect,
    pub background: ShapeIdx,
    pub label_slot: ShapeIdx,
    pub neutral: Shape,
}

/// Host-supplied visual state applied by [`paint_deferred`].
#[derive(Clone, Debug)]
pub struct DeferredLook {
    pub id: String,
    pub selected: bool,
    pub running: bool,
    pub focus_ring: bool,
    pub label: Option<String>,
    pub enabled: bool,
    pub name: String,
    pub checkable: bool,
    pub accent: TabAccent,
}

/// Width of a panel displaying buttons with the given widths.
pub fn panel_width(buttons: &[f32]) -> f32 {
    let total: f32 = buttons.iter().sum();
    let gaps = buttons.len().saturating_sub(1) as f32 * BUTTON_GAP;
    (total + gaps + 8.0).max(COLLAPSED_WIDTH)
}

/// Fits a sequence of ribbon panels into horizontal `room` using the Nodalia Design ribbon algorithm.
pub fn fit(panels: &[PanelSize], room: f32) -> Vec<Plan> {
    let groups: Vec<ribbon_fit::Group> = panels
        .iter()
        .map(|panel| ribbon_fit::Group {
            buttons: panel.buttons.iter().map(|b| ribbon_fit::Button { width: b.width, min_width: b.min_width }).collect(),
            pinned: false,
        })
        .collect();
    ribbon_fit::fit(&groups, room)
        .into_iter()
        .map(|fitted| {
            let mode = match fitted.form {
                ribbon_fit::Form::Buttons => Fit::Buttons,
                ribbon_fit::Form::Folded => Fit::Collapsed,
                ribbon_fit::Form::Menu => Fit::More,
            };
            Plan { fit: mode, shown: fitted.shown, widths: fitted.widths }
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn used(plans: &[Plan]) -> f32 {
    plans.iter().filter(|p| p.fit != Fit::More).map(|p| p.width() + PANEL_GAP).sum()
}

/// Column count for an inline gallery block of `cells` compact icon tiles.
pub fn gallery_columns(labels: bool, cells: usize) -> usize {
    if labels { cells.div_ceil(2).max(3) } else { cells.max(6) }
}

/// Measures single-line width of `text` in the ribbon button font.
pub fn label_width(painter: &Painter, text: &str) -> f32 {
    let palette = Palette::current();
    let mut job = LayoutJob::simple(text.to_owned(), FontId::proportional(palette.font_body), palette.text, f32::INFINITY);
    job.halign = Align::Center;
    painter.layout_job(job).size().x
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CjkScript {
    Hiragana,
    Katakana,
    Han,
    Other,
}

fn classify_cjk(ch: char) -> CjkScript {
    match ch {
        '\u{3040}'..='\u{309F}' => CjkScript::Hiragana,
        '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF65}'..='\u{FF9F}' => CjkScript::Katakana,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' => CjkScript::Han,
        _ => CjkScript::Other,
    }
}

/// Reports whether UTF-8 byte offset `end` is a natural word boundary inside a spaceless CJK label.
pub fn cjk_word_break(label: &str, end: usize) -> bool {
    let Some(before) = label.get(..end) else {
        return false;
    };
    let Some(after) = label.get(end..) else {
        return false;
    };
    let (Some(prev), Some(next)) = (before.chars().next_back(), after.chars().next()) else {
        return false;
    };
    match (classify_cjk(prev), classify_cjk(next)) {
        (CjkScript::Katakana, CjkScript::Katakana) => before.ends_with("サーフェス") || before.ends_with("フラット"),
        (CjkScript::Han, CjkScript::Katakana)
        | (CjkScript::Katakana, CjkScript::Han | CjkScript::Hiragana)
        | (CjkScript::Hiragana, CjkScript::Han | CjkScript::Katakana) => true,
        (CjkScript::Han, CjkScript::Hiragana) => next == 'を',
        (CjkScript::Other, CjkScript::Katakana | CjkScript::Hiragana) => prev.is_ascii_alphabetic(),
        (CjkScript::Katakana | CjkScript::Hiragana, CjkScript::Other) => next.is_ascii_alphabetic(),
        _ => false,
    }
}

/// Wraps `label` into at most two lines at word boundaries within `width`.
pub fn label_lines(painter: &Painter, label: &str, width: f32) -> Vec<String> {
    if let Some((top, bottom)) = label.split_once('\n') {
        let first = top.trim();
        let second = bottom.trim();
        if !first.is_empty() && !second.is_empty() {
            return vec![first.to_owned(), second.to_owned()];
        }
    }

    let normalized: String = label.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return vec![String::new()];
    }

    let has_delimiters = normalized.chars().any(|c| c.is_whitespace() || c == '/');
    let len = normalized.len();
    let mut split_at = 0usize;

    for (at, ch) in normalized.char_indices() {
        let next = at + ch.len_utf8();
        let is_break = next == len || ch.is_whitespace() || ch == '/' || (!has_delimiters && cjk_word_break(&normalized, next));
        if !is_break {
            continue;
        }
        let candidate = normalized.get(..next).map_or("", str::trim);
        if split_at == 0 || label_width(painter, candidate) <= width {
            split_at = next;
        } else {
            break;
        }
    }

    let first = normalized.get(..split_at).map_or("", str::trim);
    let rest = normalized.get(split_at..).map_or("", str::trim);
    let mut lines = vec![first.to_owned()];
    if !rest.is_empty() {
        lines.push(rest.to_owned());
    }
    lines
}

/// Wraps `label` into 1–2 lines and ellipsizes any line still exceeding `width`.
pub fn button_lines(painter: &Painter, label: &str, width: f32) -> Vec<String> {
    let mut lines = label_lines(painter, label, width);
    for line in &mut lines {
        if label_width(painter, line) <= width {
            continue;
        }
        let mut trimmed = line.clone();
        while !trimmed.is_empty() {
            trimmed.pop();
            let candidate = format!("{}\u{2026}", trimmed.trim_end());
            if label_width(painter, &candidate) <= width || trimmed.is_empty() {
                *line = candidate;
                break;
            }
        }
    }
    lines
}

/// Computes the preferred ribbon button width for `label`, clamped to `[BUTTON_MIN_WIDTH, BUTTON_MAX_WIDTH]`.
/// The text's width counts as whole points: two centred lines can come out a fraction wider together
/// than each one alone.
pub fn button_width(painter: &Painter, label: &str) -> f32 {
    let wrap = BUTTON_WRAP_WIDTH - BUTTON_LABEL_PADDING;
    let widest = label_lines(painter, label, wrap).iter().map(|line| label_width(painter, line)).fold(0.0_f32, f32::max);
    (widest.ceil() + BUTTON_LABEL_PADDING).clamp(BUTTON_MIN_WIDTH, BUTTON_MAX_WIDTH)
}

/// A labelled button's size: as wide as its label, which a crowded ribbon never cuts. The groups
/// at the end fold into their menus instead.
pub fn labelled(painter: &Painter, label: &str) -> ButtonSize {
    let width = button_width(painter, label);
    ButtonSize { width, min_width: width }
}

/// [`labelled`] with the arrow of a family's menu beside the label.
pub fn labelled_split(painter: &Painter, label: &str) -> ButtonSize {
    let width = (label_width(painter, label).ceil() + BUTTON_LABEL_PADDING).max(BUTTON_MIN_WIDTH - SPLIT_ROOM) + SPLIT_ROOM;
    ButtonSize { width, min_width: width }
}

/// Lays out a centered 1–2 line button caption in regular weight.
pub fn button_galley(painter: &Painter, label: &str, width: f32, color: Color32) -> Arc<Galley> {
    button_galley_weight(painter, label, width, color, false)
}

/// Lays out a centered 1–2 line button caption in regular or semibold weight.
pub fn button_galley_weight(painter: &Painter, label: &str, width: f32, color: Color32, selected: bool) -> Arc<Galley> {
    let palette = Palette::current();
    let lines = button_lines(painter, label, width);
    let joined = lines.join("\n");
    let font_size = palette.font_body;
    let font = if selected { type_face::semibold(font_size) } else { FontId::proportional(font_size) };
    let mut job = LayoutJob::simple(joined, font, color, f32::INFINITY);
    job.halign = Align::Center;
    if lines.len() > 1
        && let Some(section) = job.sections.first_mut()
    {
        section.format.line_height = Some(font_size + 2.0);
    }
    painter.layout_job(job)
}

/// Vertical top coordinate for a button label of `height` inside button bounds `whole`.
pub fn label_top(whole: Rect, height: f32) -> f32 {
    (whole.top() + BUTTON_LABEL_TOP).min(whole.bottom() - BUTTON_LABEL_BOTTOM - height)
}

/// The command in use: the accent's wash with the accent along the bottom edge, following the
/// button's corners.
pub fn running_shape(rect: Rect, accent: &TabAccent) -> Shape {
    let t = Palette::current();
    let corner = CornerRadius::same(t.radius_sm + 2);
    let face = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 2.0));
    Shape::Vec(vec![Shape::rect_filled(rect, corner, accent.color), Shape::rect_filled(face, corner, t.toolbar.blend(accent.soft))])
}

/// Paints a command-search reveal ring (and optional soft fill) around `rect`.
pub fn paint_reveal(painter: &Painter, rect: Rect, accent: &TabAccent, strength: f32, fill: bool) {
    if strength <= 0.0 {
        return;
    }
    let palette = Palette::current();
    let bg = if fill { accent.soft.gamma_multiply(strength) } else { Color32::TRANSPARENT };
    let stroke = Stroke::new(2.0, accent.color.gamma_multiply(strength));
    painter.rect(rect, palette.radius_sm, bg, stroke, StrokeKind::Inside);
}

fn gallery_block_width(labels: bool, cells: usize) -> f32 {
    if labels {
        GALLERY_WIDTH + gallery_columns(true, cells).saturating_sub(3) as f32 * GALLERY_CELL_STRIDE
    } else {
        gallery_columns(false, cells) as f32 * GALLERY_CELL_STRIDE
    }
}

fn gallery_cell_coords(labels: bool, index: usize) -> (usize, usize) {
    if !labels {
        (index, 0)
    } else if index < 6 {
        (index % 3, index / 3)
    } else {
        (3 + (index - 6) / 2, (index - 6) % 2)
    }
}

fn build_panel_sizes(row: &Row<'_>) -> Vec<PanelSize> {
    row.groups
        .iter()
        .map(|group| {
            let mut buttons: Vec<ButtonSize> = group.buttons.iter().map(|b| b.size).collect();
            if !group.cells.is_empty() {
                let gw = gallery_block_width(row.labels, group.cells.len());
                buttons.push(ButtonSize { width: gw, min_width: gw });
            }
            PanelSize { buttons }
        })
        .collect()
}

fn compute_row_plans(row: &Row<'_>, rect: Rect) -> (Vec<PanelSize>, Vec<Plan>, f32, bool) {
    let sizes = build_panel_sizes(row);
    let (normal_len, exit_plan, exit_width, exit_gap) = if row.exit
        && let Some(last) = sizes.last()
    {
        let plan = Plan::full(last);
        let width = plan.width().max(EXIT_MIN_WIDTH);
        (sizes.len() - 1, Some(plan), width, EXIT_GAP)
    } else {
        (sizes.len(), None, 0.0, 0.0)
    };

    let available = rect.right() - 4.0 - rect.left() - exit_width - exit_gap;
    let mut plans = fit(sizes.get(..normal_len).unwrap_or_default(), available);
    let exit_right = plans.iter().any(|p| p.fit == Fit::More);
    if let Some(plan) = exit_plan {
        plans.push(plan);
    }

    let h = &row.handles;
    let collapsed_count = plans.iter().filter(|p| p.fit == Fit::Collapsed).count();
    let more_count = plans.iter().filter(|p| p.fit == Fit::More).count();
    let trimmed_count = plans.iter().zip(sizes.iter()).filter(|(p, s)| p.fit == Fit::Buttons && p.shown < s.buttons.len()).count();
    publish_count(h.collapsed_count, collapsed_count as f64);
    publish_count(h.more_count, more_count as f64);
    publish_count(h.trimmed_count, trimmed_count as f64);

    (sizes, plans, exit_width, exit_right)
}

fn handle_item_dnd(resp: &Response, painter: &Painter, item_id: &str, group_idx: usize, marker: Option<(f32, f32, f32)>, actions: &mut Vec<Action>) {
    if resp.drag_started() {
        resp.dnd_set_drag_payload(ReorderPayload { id: item_id.to_owned(), from_menu: false });
    }
    if let Some((mx, top, bottom)) = marker
        && let Some(dragged) = resp.dnd_hover_payload::<ReorderPayload<String>>()
        && dragged.id != item_id
    {
        let _ = insertion_marker(painter, mx, top, bottom);
    }
    if let Some(dragged) = resp.dnd_release_payload::<ReorderPayload<String>>()
        && dragged.id != item_id
    {
        actions.push(Action::Drop { id: dragged.id.clone(), group: group_idx, before: Some(item_id.to_owned()) });
    }
}

/// Renders one ribbon panel row (including responsive collapse, gallery cells, section labels,
/// drag-and-drop targets, and overflow `»` menu).
pub fn show(ui: &mut Ui, row: &Row, rect: Rect, more_rows: &mut dyn FnMut(&mut Ui, usize) -> bool) -> Out {
    let t = Palette::current();
    let h = &row.handles;
    let button_height = if row.labels { BUTTON_HEIGHT } else { ICON_BUTTON_HEIGHT };
    let group_height = if row.labels { GROUP_HEIGHT } else { ICON_GROUP_HEIGHT };
    let (_, plans, exit_width, exit_right) = compute_row_plans(row, rect);

    let mut actions = Vec::new();
    let mut group_outs = Vec::new();
    let mut buttons_out = Vec::new();
    let mut overflow = Vec::new();

    let mut px = rect.left();
    let top = rect.top();
    let painter = ui.painter().clone();
    let group_count = row.groups.len();

    for (gi, (group, plan)) in row.groups.iter().zip(plans.iter()).enumerate() {
        if plan.fit == Fit::More {
            overflow.push(gi);
            continue;
        }

        let collapsed = plan.fit == Fit::Collapsed || (group.buttons.is_empty() && group.cells.is_empty() && !group.commands.is_empty());
        let trimmed = plan.shown < plan.widths.len();
        let is_exit = row.exit && gi + 1 == group_count;
        let width = if is_exit { exit_width } else { plan.width() };

        if is_exit && exit_right {
            px = rect.right() - exit_width;
            painter.vline(px, top..=rect.bottom(), Stroke::new(THIN_STROKE, t.divider));
        }

        let drawn = if collapsed { 0 } else { plan.shown.min(plan.widths.len()) };
        let show_cells = !collapsed && drawn > group.buttons.len();
        let drawn_widths = plan.widths.get(..drawn).unwrap_or_default();
        let buttons_width: f32 = drawn_widths.iter().sum::<f32>() + drawn.saturating_sub(1) as f32 * BUTTON_GAP;
        let inset = if drawn == 0 { 0.0 } else { ((width - 8.0 - buttons_width) * 0.5).max(0.0).floor() };
        let bx = px + 4.0 + inset;

        let free_x = bx + buttons_width + BUTTON_GAP;
        let free = Rect::from_min_size(pos2(free_x, top + BUTTON_TOP), vec2((px + width - 4.0 - free_x).max(0.0), button_height));
        let fresp = ui.interact(free, ui.scope_id().with(("panel_free", group.key)), if collapsed { Sense::click() } else { Sense::hover() });
        let collapsed_hovered = collapsed && fresp.hovered();

        let mut slots = Vec::with_capacity(drawn);
        let mut slot_x = bx;
        for &w in drawn_widths {
            slots.push(Rect::from_min_size(pos2(slot_x, top + BUTTON_TOP), vec2(w, button_height)));
            slot_x += w + BUTTON_GAP;
        }

        if collapsed {
            let br = Rect::from_center_size(free.center(), vec2((width - 8.0).max(0.0), button_height));
            publish_handle(&format!("{}{}", h.collapsed, group.key), br.center());
            if fresp.hovered() && group.enabled {
                painter.rect_filled(br, t.radius_sm, t.hover);
            }
            if let Some(icon) = group.icon {
                let icon_rect = Rect::from_center_size(br.center() - vec2(0.0, 3.0), vec2(26.0, 26.0));
                icons::paint_icon(&painter, icon_rect, icon, 1.0);
            }
            dropdown_arrow(&painter, pos2(br.center().x, br.bottom() - 3.0), t.text_dim);
            let fresp = fresp.backing_on_hover_text(group.tip);
            if fresp.clicked() && group.enabled {
                actions.push(Action::Open { group: gi });
            }
        }

        let mut button_x = bx;
        let visible_buttons = drawn.min(group.buttons.len());
        for (bi, (b, &button_w)) in group.buttons.iter().zip(drawn_widths.iter()).take(visible_buttons).enumerate() {
            let whole = Rect::from_min_size(pos2(button_x, top + BUTTON_TOP), vec2(button_w, button_height));
            button_x += button_w + BUTTON_GAP;

            let mut br = whole;
            if b.split.is_some() {
                if row.labels {
                    br.max.y = whole.top() + 34.0;
                } else {
                    br.max.x -= 14.0;
                }
            }

            let resp = ui.interact(br, ui.scope_id().with(("cmd", b.id)), Sense::click_and_drag());
            for prefix in h.button {
                publish_handle(&format!("{prefix}{}", b.id), br.center());
            }
            publish_rect(&format!("{}{}", h.button_rect, b.id), whole);
            if b.run != b.id {
                publish_handle(&format!("{}{}", h.button_rect, b.run), br.center());
            }

            if resp.secondary_clicked() {
                actions.push(Action::Menu { id: b.id.to_owned(), at: resp.interact_pointer_pos().unwrap_or_else(|| br.left_bottom()) });
            }

            let background = painter.add(Shape::Noop);
            let split_id = b.split.map(|s| ui.scope_id().with(("family", s.key)));
            let split_open = split_id.is_some_and(|id| egui::Popup::is_id_open(ui.ctx(), id.with("popup")));

            let neutral = if !b.exit && b.pressed {
                running_shape(whole, &row.accent)
            } else if !b.exit && (resp.is_pointer_button_down_on() || split_open) {
                Shape::rect_filled(whole, CornerRadius::same(t.radius_sm), row.accent.soft)
            } else if resp.hovered() && b.enabled {
                Shape::rect_filled(whole, CornerRadius::same(t.radius_sm), t.hover)
            } else {
                Shape::Noop
            };
            if !b.app_paints {
                painter.set(background, neutral.clone());
            }

            if let Some(reveal) = row.reveal
                && (reveal.id == b.id || reveal.id == b.run || (b.split.is_some() && b.covers.contains(&reveal.id)))
            {
                paint_reveal(&painter, whole, &row.accent, reveal.strength, true);
                publish_rect(h.reveal, whole);
            }

            let side = if is_exit { 30.0 } else { 28.0 };
            let icon_y = whole.top() + if row.labels { 17.0 } else { button_height * 0.5 };
            let icon_rect = Rect::from_center_size(pos2(br.center().x, icon_y), vec2(side, side));
            let icon_opacity = if b.enabled && !b.planned { 1.0 } else { 0.35 };
            icons::paint_icon(&painter, icon_rect, b.icon, icon_opacity);

            if !b.app_paints {
                let enabled = ui.is_enabled() && b.enabled;
                let name = b.name;
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
            }

            if resp.clicked() && b.enabled {
                actions.push(Action::Run { id: b.run.to_owned(), rect: whole, place: Place::Button });
            }

            let mut split_resp = None;
            let mut deferred = None;

            if b.app_paints {
                let label_slot = painter.add(Shape::Noop);
                deferred = Some(Deferred { response: resp.clone(), painter: painter.clone(), rect: whole, background, label_slot, neutral });
            } else if let (Some(split), Some(sid)) = (b.split, split_id) {
                let ar = if row.labels {
                    Rect::from_min_max(pos2(whole.left(), whole.top() + 33.0), pos2(whole.right(), whole.top() + 52.0))
                } else {
                    Rect::from_min_max(pos2(br.right(), whole.top()), whole.right_bottom())
                };
                let arrow = ui.interact(ar, sid, Sense::click());
                publish_handle(&format!("{}{}", h.split, split.key), ar.center());
                if arrow.hovered() {
                    painter.rect_filled(ar, t.radius_sm, t.hover);
                }
                if row.labels {
                    let title_y = whole.top() + 42.0;
                    let galley = button_galley(&painter, split.title, ar.width() - 16.0, t.text);
                    painter.galley(pos2(ar.center().x - 4.0, title_y - galley.size().y * 0.5), galley, t.text);
                    dropdown_arrow(&painter, pos2(ar.right() - 6.0, title_y + 0.5), t.text_dim);
                } else {
                    dropdown_arrow(&painter, ar.center(), t.text_dim);
                }
                let sname = split.name;
                arrow.widget_info(|| WidgetInfo::labeled(Role::Button, true, sname));
                split_resp = Some(arrow);
            } else if row.labels {
                let ink = if b.enabled && !b.planned { t.text } else { t.text_dim };
                let galley = button_galley(&painter, b.label, whole.width() - BUTTON_LABEL_PADDING, ink);
                let y = label_top(whole, galley.size().y);
                painter.galley(pos2(whole.center().x, y), galley, ink);
            }

            handle_item_dnd(&resp, &painter, b.id, gi, Some((br.left() - 1.0, br.top() + 2.0, br.bottom() - 2.0)), &mut actions);

            buttons_out.push(Drawn { group: gi, index: bi, cell: false, whole, rect: br, response: resp, split: split_resp, deferred });
        }

        if show_cells {
            let divider_ink = t.toolbar.lerp_to_gamma(t.border, 0.5);
            painter.vline(button_x - 1.5, (top + 10.0)..=(top + button_height.min(52.0)), Stroke::new(THIN_STROKE, divider_ink));

            let dark = torno_theme::is_dark();
            let vision = torno_theme::vision();
            for (ci, c) in group.cells.iter().enumerate() {
                let (column, line) = gallery_cell_coords(row.labels, ci);
                let cell = Rect::from_min_size(
                    pos2(button_x + column as f32 * GALLERY_CELL_STRIDE, top + 9.0 + line as f32 * GALLERY_ROW_STRIDE),
                    vec2(GALLERY_CELL_W, GALLERY_CELL_H),
                );
                let resp = ui.interact(cell, ui.scope_id().with(("cmd", c.id)), Sense::click_and_drag());
                let (fill, stroke_color) = if c.pressed {
                    if row.accent.color == t.accent {
                        let ic = icons::primary(c.icon, dark, vision);
                        (t.panel.lerp_to_gamma(ic, 0.18), ic)
                    } else {
                        (row.accent.soft, row.accent.color)
                    }
                } else if resp.hovered() && c.enabled {
                    (t.hover, t.border)
                } else {
                    (t.panel, t.border)
                };
                painter.rect(cell, t.radius_sm, fill, Stroke::new(THIN_STROKE, stroke_color), StrokeKind::Inside);

                if let Some(reveal) = row.reveal
                    && reveal.id == c.id
                {
                    paint_reveal(&painter, cell, &row.accent, reveal.strength, true);
                    publish_rect(h.reveal, cell);
                }

                let icon_rect = Rect::from_center_size(cell.center(), vec2(GALLERY_ICON_SIDE, GALLERY_ICON_SIDE));
                icons::paint_icon(&painter, icon_rect, c.icon, if c.enabled { 1.0 } else { 0.35 });

                for prefix in h.cell {
                    publish_target(&format!("{prefix}{}", c.id), cell);
                }
                let enabled = c.enabled;
                let cname = c.name;
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, cname));

                if resp.secondary_clicked() {
                    actions.push(Action::Menu { id: c.id.to_owned(), at: resp.interact_pointer_pos().unwrap_or_else(|| cell.left_bottom()) });
                }
                if resp.clicked() && c.enabled {
                    actions.push(Action::Run { id: c.id.to_owned(), rect: cell, place: Place::Cell });
                }
                handle_item_dnd(&resp, &painter, c.id, gi, None, &mut actions);

                buttons_out.push(Drawn { group: gi, index: ci, cell: true, whole: cell, rect: cell, response: resp, split: None, deferred: None });
            }
        }

        let lr = Rect::from_min_size(
            pos2(px + CARD_INSET, top + group_height - SECTION_HEIGHT - (CARD_INSET - 1.0)),
            vec2((width - 2.0 * CARD_INSET).max(0.0), SECTION_HEIGHT),
        );
        let lresp = ui.interact(lr, ui.scope_id().with(("panel", group.key)), Sense::click());
        publish_handle(&format!("{}{}", h.section, group.key), lr.center());
        publish_target(&format!("{}{}", h.section_target, group.key), lr);

        let mut drawn_ids: HashSet<&str> = HashSet::new();
        for b in group.buttons.iter().take(visible_buttons) {
            if b.covers.is_empty() {
                drawn_ids.insert(b.id);
            } else {
                for &covered in b.covers {
                    drawn_ids.insert(covered);
                }
            }
        }
        if show_cells {
            for c in &group.cells {
                drawn_ids.insert(c.id);
            }
        }
        let is_hidden = |cmd_id: &str| group.commands.contains(&cmd_id) && !drawn_ids.contains(cmd_id);
        let hidden_running = group.running.is_some_and(is_hidden);
        let hidden_reveal = row.reveal.filter(|r| is_hidden(r.id));
        let hot = lresp.hovered() && group.enabled;

        if hidden_running && !group.open {
            painter.rect_filled(lr, t.radius_sm, row.accent.soft);
            publish_rect(&format!("{}{}", h.running, group.key), lr);
        } else if group.open || hot {
            painter.rect_filled(lr, t.radius_sm, if group.open { row.accent.soft } else { t.hover });
        }

        if let Some(reveal) = hidden_reveal
            && !reveal.preview
        {
            paint_reveal(&painter, lr, &row.accent, reveal.strength, true);
            publish_rect(h.reveal, lr);
        }

        let open_lit = group.open || hidden_running;
        let bold = open_lit || hot;
        let label_font = if bold { type_face::semibold(t.font_caption) } else { FontId::proportional(t.font_caption) };
        let ink = if open_lit { row.accent.ink } else { t.text_dim };
        let label_w = painter.layout_no_wrap(group.label.to_owned(), label_font, ink).size().x;
        let text_offset = if is_exit { 0.0 } else { 6.0 };
        text(ui, lr.center() - vec2(text_offset, 0.0), group.label, t.font_caption, ink, bold);
        if !is_exit {
            dropdown_arrow(&painter, pos2(lr.center().x + label_w * 0.5 + 1.0, lr.center().y + 0.5), ink);
        }

        if lresp.clicked() && group.enabled {
            actions.push(Action::Section { group: gi });
        }

        let group_rect = Rect::from_min_max(pos2(px, top + 2.0), pos2(px + width, rect.bottom()));
        publish_rect(&format!("{}{}", h.group, group.key), group_rect);

        let pointer_in_slot =
            ui.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.latest_pos())).is_some_and(|p| slots.iter().any(|s| s.contains(p)));
        if !pointer_in_slot && ui.rect_contains_pointer(group_rect) && DragAndDrop::payload::<ReorderPayload<String>>(ui.ctx()).is_some() {
            let _ = insertion_marker(&painter, group_rect.right() - 4.0, top + 4.0, top + 38.0);
            if ui.input(|i| i.pointer.any_released())
                && let Some(dragged) = DragAndDrop::take_payload::<ReorderPayload<String>>(ui.ctx())
            {
                actions.push(Action::Drop { id: dragged.id.clone(), group: gi, before: None });
            }
        }

        group_outs.push(GroupOut {
            group: gi,
            rect: group_rect,
            label: lr,
            label_response: lresp,
            collapsed,
            trimmed,
            buttons: visible_buttons,
            cells: show_cells,
            slots,
            hot: group.enabled && !is_exit && (hot || collapsed_hovered),
            previewed: hidden_reveal.is_some_and(|r| r.preview),
        });

        px += width;
        // Between groups only: the last one ends at the island's own edge, and an exit group held
        // at the right draws its own line.
        if gi + 1 < group_count && !(exit_right && gi + 2 == group_count) {
            painter.vline(px, top..=(top + group_height), Stroke::new(THIN_STROKE, t.divider));
        }
        px += PANEL_GAP;
    }

    if !overflow.is_empty() {
        let more_x = px.min(rect.right() - exit_width - MORE_ROOM);
        let at = Rect::from_min_size(pos2(more_x, top + BUTTON_TOP), vec2(MORE_BUTTON_WIDTH, button_height));
        let _ = ui.scope_builder(UiBuilder::new().max_rect(at), |more_ui| {
            let resp = Menu::button(more_ui, "\u{00BB}", |menu_ui| {
                for &gi in &overflow {
                    let Some(group) = row.groups.get(gi) else {
                        continue;
                    };
                    let _ = Menu::button(menu_ui, group.name, |sub_ui| {
                        if more_rows(sub_ui, gi) {
                            return;
                        }
                        for entry in &group.more {
                            let mut item_resp = if entry.checked.is_some() {
                                let mut item = MenuItem::new(entry.id, entry.label, entry.icon);
                                item.shortcut = entry.shortcut;
                                item.enabled = entry.enabled;
                                item.checked = entry.checked;
                                item.show(sub_ui)
                            } else {
                                command_menu_button(sub_ui, entry.id, entry.label, entry.icon, entry.shortcut, entry.enabled)
                            };
                            if let Some(hint) = entry.hint {
                                item_resp = item_resp.backing_on_hover_text(hint);
                            }
                            publish_handle(&format!("{}{}", h.more_row, entry.id), item_resp.rect.center());
                            if item_resp.clicked() {
                                actions.push(Action::Run { id: entry.id.to_owned(), rect: item_resp.rect, place: Place::More });
                                sub_ui.close();
                            }
                        }
                    });
                }
            });
            publish_target(h.more, resp.response.rect);
            let _ = resp.response.backing_on_hover_text(row.more_tip);
        });
    }

    Out { actions, groups: group_outs, buttons: buttons_out }
}

/// Small semibold section-heading font used in ribbon dropdowns and grids.
pub fn heading_font() -> FontId {
    let t = Palette::current();
    type_face::semibold(t.font_micro)
}

/// Renders a muted section heading row inside a ribbon dropdown menu.
pub fn section_heading(ui: &mut Ui, label: &str, width: f32) {
    let t = Palette::current();
    let (rect, _) = ui.allocate_exact_size(vec2(width, GRID_HEADING), Sense::hover());
    ui.painter().text(rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, label, heading_font(), t.text_dim);
}

/// Renders a separated explanatory footer note at the bottom of a ribbon dropdown menu.
pub fn section_footer(ui: &mut Ui, message: &str) {
    let t = Palette::current();
    ui.separator();
    ui.add_space(4.0);
    ui.add(Label::new(RichText::new(message).size(t.font_small).color(t.text_dim)).wrap());
    ui.add_space(4.0);
}

/// Computes the required width for a ribbon dropdown list from `(label, shortcut, icon, checkable)` entries.
pub fn menu_width<'a>(ui: &Ui, entries: impl IntoIterator<Item = (&'a str, &'a str, &'a str, bool)>) -> f32 {
    let t = Palette::current();
    let label_font = FontId::proportional(t.font_button);
    let key_font = FontId::monospace(t.font_button);
    let painter = ui.painter();

    let mut widest = MIN_MENU_WIDTH;
    for (label, shortcut, icon, checkable) in entries {
        let label_w = painter.layout_no_wrap(label.to_owned(), label_font.clone(), t.text).size().x;
        let key_w = if shortcut.is_empty() { 0.0 } else { painter.layout_no_wrap(shortcut.to_owned(), key_font.clone(), t.text_dim).size().x + 24.0 };
        let check_w = MenuItem::trailing_check_width(icon.into(), checkable);
        let row_w = 6.0 + 20.0 + 8.0 + label_w + key_w + 30.0 + check_w;
        widest = widest.max(row_w);
    }
    widest
}

/// Displays a delayed tooltip popup anchored beside `menu` for hovered `resp`, returning its rect when visible.
pub fn menu_tip(ui: &Ui, menu: Rect, resp: &Response, add: impl FnOnce(&mut Ui)) -> Option<Rect> {
    let ctx = ui.ctx();
    let key = resp.id.with("sc_dropdown_tip");
    if !resp.hovered() {
        ctx.data_mut(|d| {
            d.remove_temp::<(f64, u64)>(key);
        });
        return None;
    }

    let now = ui.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let began = ctx.data_mut(|d| {
        let entry = d.get_temp::<(f64, u64)>(key);
        let start = match entry {
            Some((started, last_pass)) if last_pass + 1 >= pass => started,
            _ => now,
        };
        d.insert_temp(key, (start, pass));
        start
    });

    let delay = f64::from(ui.style().interaction.tooltip_delay);
    let elapsed = now - began;
    if elapsed < delay {
        ctx.request_repaint_after_secs((delay - elapsed).max(0.0) as f32);
        return None;
    }

    let tip_id = resp.id.with("sc_dropdown_tip_area");
    let size = ctx.read_response(tip_id).map_or(Vec2::ZERO, |r| r.rect.size());
    let screen = ctx.content_rect();
    let x = if menu.right() + MENU_TIP_GAP + size.x <= screen.right() {
        menu.right() + MENU_TIP_GAP
    } else {
        (menu.left() - MENU_TIP_GAP - size.x).max(screen.left())
    };
    let y = resp.rect.top().min((screen.bottom() - size.y).max(screen.top()));

    let area = Container::new(ctx, Surface::Popup)
        .area(tip_id)
        .order(Order::Tooltip)
        .interactable(false)
        .fixed_pos(pos2(x, y))
        .show(ctx, |tip_ui| Container::new(ctx, Surface::Popup).show_frame(tip_ui, Container::menu_frame(), tip_ui.max_rect(), add));

    Some(area.inner.response.rect)
}

/// Renders one command row inside a ribbon dropdown list, including pin button, reveal highlight,
/// drag start, and side-placed tooltip.
pub fn menu_row(ui: &mut Ui, entry: &MenuEntry, width: f32, revealed: Option<f32>, style: &MenuStyle) -> (Option<MenuAction>, Response) {
    let t = Palette::current();
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::hover());
    let sense = if entry.enabled { Sense::click_and_drag() } else { Sense::drag() };
    let resp = ui.interact(rect, style.focus_id(entry.id), sense);

    if resp.has_focus() && !ui.clip_rect().contains_rect(rect) {
        resp.scroll_to_me_animation(None, ScrollAnimation::none());
    }
    if resp.drag_started() {
        resp.dnd_set_drag_payload(ReorderPayload { id: entry.id.to_owned(), from_menu: true });
    }

    let pin_rect = Rect::from_center_size(pos2(rect.right() - 13.0, rect.center().y), vec2(20.0, 20.0));
    let pin = ui.interact(pin_rect, ui.scope_id().with(("dropdown_pin", entry.id)), Sense::click());
    let pointer_on = (resp.hovered() || pin.hovered()) && !DragAndDrop::has_any_payload(ui.ctx());

    let row_enabled = ui.is_enabled() && entry.enabled;
    let label = entry.label;
    match entry.checked {
        Some(on) => resp.widget_info(|| WidgetInfo::selected(Role::Button, row_enabled, on, label)),
        None => resp.widget_info(|| WidgetInfo::labeled(Role::Button, row_enabled, label)),
    }

    for prefix in style.entry {
        publish_handle(&format!("{prefix}{}", entry.id), rect.center());
    }

    let hot = entry.enabled && (pointer_on || resp.has_focus());
    let mut item = MenuItem::new(entry.id, entry.label, entry.icon);
    item.enabled = entry.enabled;
    item.checked = entry.checked;
    item.highlighted = hot || revealed.is_some();
    item.shortcut = entry.shortcut;
    item.paint(ui, rect, &resp, MENU_PIN_RESERVE);

    if let Some(strength) = revealed {
        paint_reveal(ui.painter(), rect, &style.accent, strength, false);
        publish_rect(style.reveal, rect);
        if !ui.clip_rect().contains_rect(rect) {
            ui.scroll_to_rect(rect, None);
        }
    }
    if hot {
        publish_handle(&format!("{}{}", style.hot, entry.id), rect.center());
    }
    if pointer_on || resp.has_focus() {
        if pin.hovered() {
            ui.painter().rect_filled(pin_rect, t.radius_sm.saturating_sub(1), t.border.gamma_multiply(0.6));
        }
        let pin_color = if entry.pinned { t.accent } else { t.text_dim };
        glyphs::pin_icon(ui.painter(), pin_rect, entry.pinned, pin_color);
        publish_handle(&format!("{}{}", style.pin, entry.id), pin_rect.center());
    }

    let menu = egui::containers::AreaState::load(ui.ctx(), ui.layer_id().id).map_or(rect, |s| s.rect());
    if pin.clicked() {
        return (Some(MenuAction::TogglePin), resp);
    }

    let pin_tip = if entry.pinned { style.unpin_tip } else { style.pin_tip };
    let _ = menu_tip(ui, menu, &pin, |tip_ui| {
        tip_ui.label(pin_tip);
    });

    if let Some(tip) = entry.tip {
        let _ = menu_tip(ui, menu, &resp, |tip_ui| match tip {
            RowTip::Plain(text_str) => {
                tip_ui.label(text_str);
            }
            RowTip::Help { text: body, help } => {
                tip_ui.set_max_width(HELP_TIP_MAX_WIDTH);
                tip_ui.label(body);
                if let Some(help_text) = help {
                    tip_ui.add_space(2.0);
                    tip_ui.label(RichText::new(help_text).weak());
                }
            }
        });
    }

    if resp.secondary_clicked() {
        let at = resp.interact_pointer_pos().unwrap_or_else(|| rect.left_bottom());
        return (Some(MenuAction::Menu(at)), resp);
    }
    if resp.clicked() && entry.enabled {
        return (Some(MenuAction::Run(rect)), resp);
    }
    (None, resp)
}

/// Handles `ArrowUp`/`ArrowDown` keyboard focus wrapping across enabled list menu items.
pub fn list_keys(ui: &Ui, enabled: &[&str], style: &MenuStyle) {
    let (down, up) = ui.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp)));
    if !down && !up {
        return;
    }
    let ctx = ui.ctx();
    let pass = ctx.cumulative_pass_nr();
    let key = style.focus.with("key_pass");
    let already_ran = ctx.data_mut(|d| {
        let seen = d.get_temp::<u64>(key) == Some(pass);
        if !seen {
            d.insert_temp(key, pass);
        }
        seen
    });
    if already_ran || enabled.is_empty() {
        return;
    }

    let current = ctx.memory(|m| enabled.iter().position(|id| m.has_focus(style.focus_id(id))));
    let n = enabled.len();
    let next = match (current, down) {
        (None, true) => 0,
        (None, false) => n - 1,
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
    };
    if let Some(&target) = enabled.get(next) {
        let focus_id = style.focus_id(target);
        ctx.memory_mut(|m| {
            m.request_focus(focus_id);
            m.move_focus(FocusDirection::None);
        });
    }
}

/// Computes side-by-side or stacked 2D cell coordinates for a ribbon icon-grid menu.
pub fn grid_layout<'a>(grouped: &[(Option<&'a str>, &str)], loose: &[&str], room: f32) -> GridLayout<'a> {
    let mut sections: Vec<(Option<&'a str>, Vec<usize>)> = Vec::new();
    for (index, &(heading, id)) in grouped.iter().enumerate() {
        let start_new = heading.is_some() || sections.is_empty() || (sections.last().is_some_and(|(h, _)| h.is_some()) && loose.contains(&id));
        if start_new {
            sections.push((heading, vec![index]));
        } else if let Some((_, items)) = sections.last_mut() {
            items.push(index);
        }
    }

    let headed_count = sections.iter().filter(|(h, _)| h.is_some()).count();
    let side_cols: Vec<usize> =
        sections.iter().map(|(h, items)| items.len().div_ceil(GRID_ROWS).max(if h.is_some() { GROUP_COLUMNS } else { 1 })).collect();
    let total_side_cols: usize = side_cols.iter().sum();

    let mut cells = vec![(Rect::NOTHING, (0usize, 0usize)); grouped.len()];
    let mut headings = Vec::new();
    let mut separators = Vec::new();

    if headed_count >= 2 && total_side_cols as f32 * GRID_CELL <= room {
        let mut first_col = 0usize;
        let mut max_rows = 0usize;
        for (g, ((heading, items), &cols)) in sections.iter().zip(side_cols.iter()).enumerate() {
            let x = first_col as f32 * GRID_CELL;
            if g > 0 {
                separators.push(x);
            }
            if let Some(title) = *heading {
                headings.push((pos2(x, 0.0), cols as f32 * GRID_CELL, title));
            }
            let rows = items.len().div_ceil(cols);
            max_rows = max_rows.max(rows);
            for (k, &orig_idx) in items.iter().enumerate() {
                let row = k / cols;
                let col = k % cols;
                let r = Rect::from_min_size(pos2(x + col as f32 * GRID_CELL, GRID_HEADING + row as f32 * GRID_CELL), vec2(GRID_CELL, GRID_CELL));
                if let Some(slot) = cells.get_mut(orig_idx) {
                    *slot = (r, (row, first_col + col));
                }
            }
            first_col += cols;
        }
        return GridLayout {
            cells,
            headings,
            separators,
            size: vec2(total_side_cols as f32 * GRID_CELL, GRID_HEADING + max_rows as f32 * GRID_CELL),
        };
    }

    let fit_cols = ((room / GRID_CELL).floor() as usize).max(1);
    let n = grouped.len();
    let cols = n.div_ceil(GRID_ROWS).max(n.min(GRID_COLUMNS)).min(fit_cols).max(1);

    let mut y = 0.0_f32;
    let mut first_row = 0usize;
    for (heading, items) in &sections {
        if let Some(title) = *heading {
            headings.push((pos2(0.0, y), cols as f32 * GRID_CELL, title));
            y += GRID_HEADING;
        }
        let rows = items.len().div_ceil(cols);
        for (k, &orig_idx) in items.iter().enumerate() {
            let row = k / cols;
            let col = k % cols;
            let r = Rect::from_min_size(pos2(col as f32 * GRID_CELL, y + row as f32 * GRID_CELL), vec2(GRID_CELL, GRID_CELL));
            if let Some(slot) = cells.get_mut(orig_idx) {
                *slot = (r, (first_row + row, col));
            }
        }
        y += rows as f32 * GRID_CELL;
        first_row += rows;
    }

    GridLayout { cells, headings, separators, size: vec2(cols as f32 * GRID_CELL, y) }
}

/// Computes the next enabled index when navigating an icon grid by `key`.
pub fn grid_step(cells: &[(usize, usize)], enabled: &[usize], at: Option<usize>, key: GridKey) -> Option<usize> {
    let n = enabled.len();
    if n == 0 {
        return None;
    }
    let Some(curr) = at.filter(|&i| i < n) else {
        return match key {
            GridKey::Right | GridKey::Down => Some(0),
            GridKey::Left | GridKey::Up => Some(n - 1),
        };
    };

    match key {
        GridKey::Right => Some((curr + 1) % n),
        GridKey::Left => Some((curr + n - 1) % n),
        GridKey::Down | GridKey::Up => {
            let &enabled_cell_idx = enabled.get(curr)?;
            let &(row, col) = cells.get(enabled_cell_idx)?;
            let target_row = match key {
                GridKey::Down => enabled
                    .iter()
                    .filter_map(|&idx| cells.get(idx).map(|&(r, _)| r))
                    .filter(|&r| r > row)
                    .min()
                    .or_else(|| enabled.iter().filter_map(|&idx| cells.get(idx).map(|&(r, _)| r)).min())?,
                GridKey::Up => enabled
                    .iter()
                    .filter_map(|&idx| cells.get(idx).map(|&(r, _)| r))
                    .filter(|&r| r < row)
                    .max()
                    .or_else(|| enabled.iter().filter_map(|&idx| cells.get(idx).map(|&(r, _)| r)).max())?,
                GridKey::Left | GridKey::Right => return None,
            };
            (0..n)
                .filter(|&k| enabled.get(k).and_then(|&idx| cells.get(idx)).is_some_and(|&(r, _)| r == target_row))
                .min_by_key(|&k| enabled.get(k).and_then(|&idx| cells.get(idx)).map_or(usize::MAX, |&(_, c)| c.abs_diff(col)))
        }
    }
}

/// Renders an icon-grid ribbon group menu with headings, vertical dividers, keyboard navigation,
/// and delayed corner pins.
pub fn grid(ui: &mut Ui, entries: &[(Option<&str>, MenuEntry)], loose: &[&str], style: &MenuStyle) -> GridOut {
    let t = Palette::current();
    let grouped: Vec<(Option<&str>, &str)> = entries.iter().map(|(h, e)| (*h, e.id)).collect();
    let room = ui.ctx().content_rect().right() - ui.cursor().left() - 24.0;
    let layout = grid_layout(&grouped, loose, room);

    let width = layout.size.x.max(MIN_MENU_WIDTH);
    let inset = ((width - layout.size.x) * 0.5).max(0.0);
    ui.set_width(width);

    let nav_key = ui.input(|i| {
        if i.key_pressed(Key::ArrowLeft) {
            Some(GridKey::Left)
        } else if i.key_pressed(Key::ArrowRight) {
            Some(GridKey::Right)
        } else if i.key_pressed(Key::ArrowUp) {
            Some(GridKey::Up)
        } else if i.key_pressed(Key::ArrowDown) {
            Some(GridKey::Down)
        } else {
            None
        }
    });
    if let Some(key) = nav_key {
        let coords: Vec<(usize, usize)> = layout.cells.iter().map(|&(_, coord)| coord).collect();
        let enabled: Vec<usize> = entries.iter().enumerate().filter_map(|(i, (_, e))| e.enabled.then_some(i)).collect();
        let current = ui.ctx().memory(|m| enabled.iter().position(|&idx| entries.get(idx).is_some_and(|(_, e)| m.has_focus(style.focus_id(e.id)))));
        if let Some(next_pos) = grid_step(&coords, &enabled, current, key)
            && let Some(&entry_idx) = enabled.get(next_pos)
            && let Some((_, entry)) = entries.get(entry_idx)
        {
            let focus_id = style.focus_id(entry.id);
            ui.ctx().memory_mut(|m| {
                m.request_focus(focus_id);
                m.move_focus(FocusDirection::None);
            });
        }
    }

    let max_h = (ui.ctx().content_rect().bottom() - ui.cursor().top() - 64.0).max(GRID_CELL * 2.0);
    let mut out = GridOut { action: None, cells: Vec::with_capacity(entries.len()) };

    ScrollArea::vertical().id_salt("panel_menu_grid").max_height(max_h).min_scrolled_height(max_h).show(ui, |scroll_ui| {
        let (area, _) = scroll_ui.allocate_exact_size(vec2(width, layout.size.y), Sense::hover());
        let origin = area.left_top() + vec2(inset, 0.0);

        for &(at, w, title) in &layout.headings {
            let heading_rect = Rect::from_min_size(origin + at.to_vec2(), vec2(w, GRID_HEADING));
            let clip = scroll_ui.clip_rect().intersect(heading_rect);
            scroll_ui.painter().with_clip_rect(clip).text(heading_rect.center(), Align2::CENTER_CENTER, title, heading_font(), t.text_dim);
        }
        for &x in &layout.separators {
            scroll_ui.painter().vline(origin.x + x, (origin.y + 4.0)..=(origin.y + layout.size.y - 4.0), Stroke::new(THIN_STROKE, t.border));
        }

        for (index, ((_, entry), &(cell_rect, _))) in entries.iter().zip(layout.cells.iter()).enumerate() {
            let placed = cell_rect.translate(origin.to_vec2());
            let (action, mut cell) = grid_cell(scroll_ui, entry, placed, style);
            cell.index = index;
            if let Some(act) = action {
                out.action = Some((index, act));
            }
            out.cells.push(cell);
        }
    });

    out
}

/// Renders a single cell inside an icon-grid group menu with delayed corner pin and clipped deferred paint.
pub fn grid_cell(ui: &mut Ui, entry: &MenuEntry, rect: Rect, style: &MenuStyle) -> (Option<MenuAction>, GridCell) {
    let t = Palette::current();
    let sense = if entry.enabled { Sense::click_and_drag() } else { Sense::drag() };
    let resp = ui.interact(rect, style.focus_id(entry.id), sense);

    if resp.has_focus() && !ui.clip_rect().contains_rect(rect) {
        resp.scroll_to_me_animation(None, ScrollAnimation::none());
    }
    if resp.drag_started() {
        resp.dnd_set_drag_payload(ReorderPayload { id: entry.id.to_owned(), from_menu: true });
    }

    let dragging_now = DragAndDrop::has_any_payload(ui.ctx());
    let pin_rect = Rect::from_min_size(pos2(rect.right() - 15.0, rect.top()), vec2(15.0, 15.0));
    let timer_key = style.focus.with("grid_pin_hover");
    let now = ui.input(|i| i.time);
    let inside = ui.rect_contains_pointer(rect) && !dragging_now;

    let armed = if inside {
        let elapsed = ui.ctx().data_mut(|d| {
            let started = match d.get_temp::<(String, f64)>(timer_key) {
                Some((prev_id, started)) if prev_id == entry.id => started,
                _ => {
                    d.insert_temp(timer_key, (entry.id.to_owned(), now));
                    now
                }
            };
            now - started
        });
        if elapsed >= PIN_DELAY {
            true
        } else {
            ui.ctx().request_repaint_after(Duration::from_secs_f64((PIN_DELAY - elapsed).max(0.0)));
            false
        }
    } else {
        ui.ctx().data_mut(|d| {
            if d.get_temp::<(String, f64)>(timer_key).is_some_and(|(prev_id, _)| prev_id == entry.id) {
                d.remove_temp::<(String, f64)>(timer_key);
            }
        });
        false
    };

    let pin = if armed { Some(ui.interact(pin_rect, ui.scope_id().with(("dropdown_pin", entry.id)), Sense::click())) } else { None };
    let pin_hovered = pin.as_ref().is_some_and(Response::hovered);

    if !entry.app_paints {
        let enabled = ui.is_enabled() && entry.enabled;
        let label = entry.label;
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    }

    for prefix in style.entry {
        publish_handle(&format!("{prefix}{}", entry.id), rect.center());
    }

    let pointer_on = (resp.hovered() || pin_hovered) && !dragging_now;
    let hot = entry.enabled && (pointer_on || resp.has_focus());

    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    let cell = rect.shrink(2.0);
    let mut neutral_shapes = Vec::new();
    if hot {
        neutral_shapes.push(Shape::rect_filled(cell, CornerRadius::same(t.radius_sm), t.accent_soft));
        publish_handle(&format!("{}{}", style.hot, entry.id), rect.center());
    }
    if resp.has_focus() && !entry.app_paints {
        neutral_shapes.push(Shape::rect_stroke(cell, CornerRadius::same(t.radius_sm), Stroke::new(THIN_STROKE, t.accent), StrokeKind::Inside));
    }
    let neutral = Shape::Vec(neutral_shapes);

    let deferred = if entry.app_paints {
        let background = painter.add(Shape::Noop);
        let label_slot = painter.add(Shape::Noop);
        Some(Deferred { response: resp.clone(), painter: painter.clone(), rect: cell, background, label_slot, neutral })
    } else {
        painter.add(neutral);
        None
    };

    let icon_rect = Rect::from_center_size(rect.center(), vec2(GRID_ICON_SIDE, GRID_ICON_SIDE));
    icons::paint_icon(&painter, icon_rect, entry.icon, if entry.enabled { 1.0 } else { 0.4 });

    if entry.pinned || armed {
        if pin_hovered {
            painter.rect_filled(pin_rect, 3.0, t.border.gamma_multiply(0.6));
        }
        let pin_ink = if entry.pinned { t.accent } else { t.text_dim };
        glyphs::pin_icon(&painter, pin_rect.shrink(2.5), entry.pinned, pin_ink);
    }

    if let Some(pin_resp) = pin {
        publish_handle(&format!("{}{}", style.pin, entry.id), pin_rect.center());
        let tip = if entry.pinned { style.unpin_tip } else { style.pin_tip };
        let pin_resp = pin_resp.backing_on_hover_text(tip);
        if pin_resp.clicked() {
            return (Some(MenuAction::TogglePin), GridCell { index: 0, rect, response: resp, deferred });
        }
    }

    let action = if resp.secondary_clicked() {
        Some(MenuAction::Menu(resp.interact_pointer_pos().unwrap_or_else(|| rect.left_bottom())))
    } else if resp.clicked() && entry.enabled {
        Some(MenuAction::Run(rect))
    } else {
        None
    };

    (action, GridCell { index: 0, rect, response: resp, deferred })
}

/// Reports whether a ribbon command reorder drag is currently active.
pub fn dragging(ctx: &Context) -> bool {
    DragAndDrop::has_payload_of_type::<ReorderPayload<String>>(ctx)
}

/// Paints the floating drag ghost and resolves removal if a promoted ribbon button is dropped outside.
pub fn drag_end(
    ui: &Ui,
    ribbon: Rect,
    menu: Option<Rect>,
    dropped: bool,
    icon_of: &dyn Fn(&str) -> Option<String>,
    handles: &Handles,
) -> Option<String> {
    let pointer = ui.input(|i| i.pointer.latest_pos())?;
    let payload = DragAndDrop::payload::<ReorderPayload<String>>(ui.ctx())?;
    let leaves = !ribbon.contains(pointer) || menu.is_some_and(|m| m.contains(pointer));
    let removing = !payload.from_menu && leaves;

    if let Some(icon) = icon_of(&payload.id) {
        let t = Palette::current();
        let layer = LayerId::new(Order::Tooltip, ui.scope_id().with("ribbon_drag_ghost"));
        let ghost_painter = ui.ctx().layer_painter(layer);
        let box_rect = Rect::from_center_size(pointer + vec2(14.0, 16.0), vec2(30.0, 30.0));
        let border_color = if removing { t.error } else { t.accent };
        ghost_painter.rect(box_rect, t.radius_sm, t.toolbar.gamma_multiply(0.92), Stroke::new(THIN_STROKE, border_color), StrokeKind::Inside);
        icons::paint_icon(&ghost_painter, box_rect.shrink(5.0), &icon, 1.0);
        if removing {
            let corner = box_rect.right_top();
            ghost_painter.circle_filled(corner, 7.0, t.toolbar);
            glyphs::cross(&ghost_painter, Rect::from_center_size(corner, vec2(9.0, 9.0)), Stroke::new(2.0, t.error));
            publish_handle(handles.drag_remove, pointer);
        } else {
            publish_handle(handles.drag, pointer);
        }
    }

    if ui.input(|i| i.pointer.any_released()) && !dropped {
        DragAndDrop::clear_payload(ui.ctx());
        return removing.then(|| payload.id.clone());
    }
    None
}

/// Finishes deferred persistent command visuals, AccessKit metadata, and registry counts.
pub fn paint_deferred(ui: &Ui, items: Vec<(Deferred, DeferredLook)>, namespace: &str) {
    let t = Palette::current();
    let mut pressed_count = 0usize;

    for (paint, look) in items {
        let ink = if !look.enabled {
            t.text_dim
        } else if look.selected {
            t.selected_ink
        } else {
            t.text
        };

        let neutral = if look.running { running_shape(paint.rect, &look.accent) } else { paint.neutral };

        let background = if look.selected {
            pressed_count += 1;
            publish_target(&format!("{namespace}:pressed:{}", look.id), paint.rect);
            persistent_button_shape(ui, &paint.response, paint.rect)
        } else if paint.response.has_focus() && look.focus_ring {
            Shape::Vec(vec![neutral, native_button_focus(ui, &paint.response, paint.rect)])
        } else {
            neutral
        };
        paint.painter.set(paint.background, background);

        if paint.response.has_focus() {
            publish_target(&format!("{namespace}:focus:{}", look.id), paint.rect);
        }

        if let Some(label) = &look.label {
            let galley = button_galley_weight(&paint.painter, label, paint.rect.width() - BUTTON_LABEL_PADDING, ink, look.selected);
            let at = pos2(paint.rect.center().x, label_top(paint.rect, galley.size().y));
            paint.painter.set(paint.label_slot, Shape::galley(at, galley, ink));
        }

        let enabled = look.enabled;
        let selected = look.selected;
        let name = look.name.as_str();
        if look.checkable {
            paint.response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, name));
        } else {
            paint.response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        }
    }

    publish_count(&format!("{namespace}:pressed"), pressed_count as f64);
}

#[cfg(test)]
#[path = "ribbon_tests.rs"]
mod tests;
