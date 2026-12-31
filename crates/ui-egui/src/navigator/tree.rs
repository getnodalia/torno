// SPDX-License-Identifier: MIT OR Apache-2.0
//! Virtualizable tree row primitive, eye-drag state key, and scene/tree header band.

use std::ops::Range;
use std::sync::OnceLock;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Color32, FontId, Id, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use nodalia_theme::engineering::{layout, size};
use torno_theme::TabAccent;
use torno_ui_kit::BackingTooltipExt as _;
use torno_ui_kit::icons::{self, glyphs};
use torno_ui_kit::{Segments, StatusTip, disclosure, quiet_icon_button_at, segmented, text, type_face};
use torno_ui_text::{tr, tr_label};

use super::TREE_ROW_HEIGHT;
use crate::ink::Ink;

const COMPACT_ROW_HEIGHT: f32 = 28.0;
const SUBTITLE_EXTRA_HEIGHT: f32 = 4.0;
const EDGE_INSET: f32 = 4.0;
const SELECTED_EDGE: f32 = 3.0;
const SELECTED_INSET: f32 = 5.0;
const FOLD_COL: f32 = 16.0;
const FOLD_HIT_WIDTH: f32 = 20.0;
const EYE_COL: f32 = 20.0;
const EYE_ICON_SIDE: f32 = 15.0;
const RADIO_COL: f32 = 12.0;
const RADIO_HIT_WIDTH: f32 = 16.0;
const RADIO_STEP: f32 = 24.0;
const ICON_SIDE: f32 = 16.0;
const ICON_STEP: f32 = 22.0;
const SWATCH_RADIUS: f32 = 7.0;
const SWATCH_STEP: f32 = 20.0;
const BADGE_STEP: f32 = 15.0;
const BADGE_SIDE: f32 = 12.0;
const STATUS_SIDE: f32 = 14.0;
const NAME_ACTION_WIDTH: f32 = 20.0;
const NAME_ACTION_GAP: f32 = 8.0;
const NAME_ACTION_ICON: f32 = 14.0;
const ACTION_HEIGHT: f32 = 24.0;
const ACTION_WIDTH_COMPACT: f32 = 18.0;
const ACTION_WIDTH_REGULAR: f32 = 24.0;
const AUTO_SCROLL_MARGIN: f32 = 24.0;
const AUTO_SCROLL_STEP: f32 = 6.0;

static ROW_NAMES: OnceLock<RowNames> = OnceLock::new();

/// A trailing icon action rendered on a tree row.
pub struct TreeAction<'a> {
    pub icon: &'a str,
    pub hover_only: bool,
    pub label: &'a str,
    pub reason: Option<&'a str>,
    pub target: &'a str,
}

/// Visual and interactive specification for a single tree row.
#[derive(Default)]
pub struct Row<'a> {
    pub depth: usize,
    pub compact: bool,
    pub fold: Option<bool>,
    pub eye: Option<bool>,
    pub eye_left: bool,
    pub icon: &'a str,
    pub label: &'a str,
    pub handle: Option<&'a str>,
    pub name: bool,
    pub rename: bool,
    pub selected: bool,
    pub dim: bool,
    pub cut: bool,
    pub color: Option<Color32>,
    pub icon_ink: Option<Color32>,
    pub tip: Option<&'a str>,
    pub radio: Option<bool>,
    pub badges: &'a [&'a str],
    pub action: Option<(&'a str, &'a str)>,
    pub kind_tip: Option<&'a str>,
    pub mark: Mark,
    pub status: Option<Status>,
    pub status_tip: Option<&'a StatusTip>,
    pub swatch: Option<Color32>,
    pub secondary: &'a str,
    pub count: &'a str,
    pub modified: bool,
    pub subtitle: &'a str,
    pub actions: &'a [TreeAction<'a>],
    pub radio_hint: &'a str,
    pub emphasis: Option<Range<usize>>,
}

/// Optional row accent mark indicating hover/branch context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    Branch,
    Here,
}

/// Diagnostic status severity displayed on a tree row (`Warning < Error`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Warning,
    Error,
}

impl Status {
    /// Icon identifier representing this status level.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Output geometry and interaction flags returned by [`tree_row`].
#[derive(Default)]
pub struct RowResp {
    pub rect: Option<Rect>,
    pub label_rect: Option<Rect>,
    pub row_id: Option<Id>,
    pub clicked: bool,
    pub double: bool,
    pub slow_rename: bool,
    pub secondary: Option<Pos2>,
    pub fold: bool,
    pub eye: bool,
    pub eye_rect: Option<Rect>,
    pub radio: bool,
    pub action: bool,
    pub hovered: bool,
    pub resp: Option<Response>,
    pub on_control: bool,
    pub fold_at: Option<Pos2>,
    pub eye_at: Option<Pos2>,
    pub radio_at: Option<Pos2>,
    pub label_left: Option<f32>,
    pub actions: Vec<Response>,
}

/// Callback that translates or formats a row label given its `name` flag.
pub type RowNames = fn(label: &str, name: bool) -> String;

/// Registers the process-wide row-name resolver. Subsequent calls are ignored.
pub fn install_row_names(names: RowNames) {
    if ROW_NAMES.set(names).is_err() {
        log::debug!("tree::install_row_names called after already initialized");
    }
}

/// Temporary-data identifier tracking the active eye-drag target visibility state.
pub fn eye_drag_id() -> Id {
    Id::unique("sc_tree_eye_drag")
}

fn resolve_row_text(label: &str, name: bool) -> String {
    if let Some(resolver) = ROW_NAMES.get() {
        resolver(label, name)
    } else if name {
        label.to_owned()
    } else {
        tr_label(label).to_string()
    }
}

fn first_line_height(row: &Row<'_>) -> f32 {
    if row.compact { COMPACT_ROW_HEIGHT } else { TREE_ROW_HEIGHT }
}

fn subtitle_height(row: &Row<'_>) -> f32 {
    if row.compact || row.subtitle.is_empty() { 0.0 } else { size::CAPTION + SUBTITLE_EXTRA_HEIGHT }
}

/// Computes the exact layout rectangle that [`tree_row`] will allocate at `ui`'s current cursor.
pub fn tree_row_rect(ui: &Ui, row: &Row<'_>) -> Rect {
    let height = first_line_height(row) + subtitle_height(row);
    Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SlotPart {
    Actions,
    Fold,
    Eye,
    Radio,
    NameAction,
    Body,
}

struct RowSlots {
    line_height: f32,
    cy: f32,
    action_width: f32,
    actions_x: f32,
    start_x: f32,
    fold_rect: Rect,
    eye_rect: Rect,
    radio_rect: Rect,
    content_x: f32,
    end_x: f32,
}

impl RowSlots {
    fn compute(ui: &Ui, rect: Rect, row: &Row<'_>) -> Self {
        let line_height = first_line_height(row);
        let cy = rect.top() + line_height * 0.5;
        let action_width = if row.compact { ACTION_WIDTH_COMPACT } else { ACTION_WIDTH_REGULAR };
        let actions_x = (rect.right() - EDGE_INSET - action_width * row.actions.len() as f32).max(rect.left());
        let start_x = rect.left() + EDGE_INSET + row.depth as f32 * layout::TREE_INDENT;
        let fold_rect = Rect::from_center_size(pos2(start_x + FOLD_COL * 0.5, cy), vec2(FOLD_HIT_WIDTH, line_height));

        let mut x = start_x + FOLD_COL;
        let beside_eye = row.eye_left && !row.compact;
        let eye_rect = if beside_eye {
            x += EYE_COL;
            Rect::from_center_size(pos2(x - EYE_COL * 0.5, cy), vec2(EYE_COL, line_height))
        } else {
            let scroll = &ui.spacing().scroll;
            let bar = if scroll.floating { (scroll.bar_width + scroll.bar_outer_margin - scroll.floating_allocated_width).max(0.0) } else { 0.0 };
            let eye_cx = actions_x.min(rect.right() - bar) - EYE_COL * 0.5;
            Rect::from_center_size(pos2(eye_cx, cy), vec2(EYE_COL, line_height))
        };

        if !row.compact {
            x += EDGE_INSET;
        }

        let radio_rect = Rect::from_center_size(pos2(x + RADIO_COL, cy), vec2(RADIO_HIT_WIDTH, line_height));
        if row.radio.is_some() {
            x += RADIO_STEP;
        }

        let content_x = x;
        let end_x = if row.eye.is_some() && !beside_eye { eye_rect.left() - EDGE_INSET } else { actions_x };

        Self { line_height, cy, action_width, actions_x, start_x, fold_rect, eye_rect, radio_rect, content_x, end_x }
    }

    fn classify(&self, row: &Row<'_>, name_action: Option<Rect>, point: Option<Pos2>) -> SlotPart {
        let Some(p) = point else {
            return SlotPart::Body;
        };
        if !row.actions.is_empty() && p.x >= self.actions_x {
            SlotPart::Actions
        } else if row.fold.is_some() && self.fold_rect.x_range().contains(p.x) {
            SlotPart::Fold
        } else if row.eye.is_some() && self.eye_rect.x_range().contains(p.x) {
            SlotPart::Eye
        } else if row.radio.is_some() && self.radio_rect.x_range().contains(p.x) {
            SlotPart::Radio
        } else if name_action.is_some_and(|r| r.contains(p)) {
            SlotPart::NameAction
        } else {
            SlotPart::Body
        }
    }
}

fn single_line_job(text: &str, font: FontId, color: Color32, max_width: f32) -> LayoutJob {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font, color, ..Default::default() });
    job.wrap = TextWrapping { max_width: max_width.max(0.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    job
}

fn build_label_job(shown: &str, raw_label: &str, emphasis: Option<Range<usize>>, selected: bool, color: Color32, max_width: f32) -> LayoutJob {
    let strong = type_face::semibold(size::BODY);
    let plain = if selected { strong.clone() } else { FontId::proportional(size::BODY) };
    let mut job = LayoutJob {
        wrap: TextWrapping { max_width: max_width.max(0.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') },
        ..Default::default()
    };

    let valid_range = emphasis.filter(|range| {
        shown == raw_label
            && range.start <= range.end
            && range.end <= shown.len()
            && shown.is_char_boundary(range.start)
            && shown.is_char_boundary(range.end)
    });

    if let Some(range) = valid_range {
        if let Some(prefix) = shown.get(..range.start)
            && !prefix.is_empty()
        {
            job.append(prefix, 0.0, TextFormat { font_id: plain.clone(), color, ..Default::default() });
        }
        if let Some(mid) = shown.get(range.start..range.end)
            && !mid.is_empty()
        {
            job.append(mid, 0.0, TextFormat { font_id: strong, color, ..Default::default() });
        }
        if let Some(suffix) = shown.get(range.end..)
            && !suffix.is_empty()
        {
            job.append(suffix, 0.0, TextFormat { font_id: plain, color, ..Default::default() });
        }
    } else {
        job.append(shown, 0.0, TextFormat { font_id: plain, color, ..Default::default() });
    }
    job
}

fn paint_cut_frame(painter: &Painter, rect: Rect, color: Color32) {
    let inset = rect.shrink(2.0);
    let outline = [inset.left_top(), inset.right_top(), inset.right_bottom(), inset.left_bottom(), inset.left_top()];
    painter.extend(Shape::dashed_line(&outline, Stroke::new(1.0, color), 4.0, 3.0));
}

fn paint_depth_lines(painter: &Painter, rect: Rect, depth: usize, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    for level in 0..depth {
        let x = (rect.left() + EDGE_INSET + level as f32 * layout::TREE_INDENT + FOLD_COL * 0.5).round() + 0.5;
        if x >= rect.left() && x <= rect.right() {
            painter.vline(x, rect.y_range(), stroke);
        }
    }
}

/// Renders a single virtualizable tree row and returns its layout geometry and interaction signals.
pub fn tree_row(ui: &mut Ui, id: Id, row: &Row) -> RowResp {
    let r = tree_row_rect(ui, row);
    if !ui.is_rect_visible(r) {
        ui.allocate_space(r.size());
        return RowResp { rect: Some(r), ..Default::default() };
    }

    let _ = ui.allocate_exact_size(r.size(), Sense::hover());
    let mut resp = ui.interact(r, id, Sense::click_and_drag());

    let (hover_pos, press_origin, primary_down) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.press_origin(), i.pointer.primary_down()));
    let carried_over = egui::DragAndDrop::has_any_payload(ui.ctx()) && hover_pos.is_some_and(|p| r.contains(p));
    let hovered = resp.hovered() || carried_over;

    let slots = RowSlots::compute(ui, r, row);
    let ink = Ink::get();
    let accent = TabAccent::current(ui.ctx());
    let row_clip = ui.clip_rect().intersect(r);
    let painter = ui.painter().with_clip_rect(row_clip);

    let bg = if row.selected {
        Some(accent.soft)
    } else if resp.hovered() || row.mark == Mark::Here {
        Some(ink.hover)
    } else if row.mark == Mark::Branch && !row.compact {
        Some(ink.hover.gamma_multiply(0.45))
    } else {
        None
    };
    if let Some(fill) = bg {
        painter.rect_filled(r.shrink2(vec2(0.0, 0.5)), layout::ROW_RADIUS, fill);
        if row.selected {
            // The mark the app's sidebars and Preferences put on what is chosen.
            let edge = Rect::from_min_max(pos2(r.left(), r.top() + SELECTED_INSET), pos2(r.left() + SELECTED_EDGE, r.bottom() - SELECTED_INSET));
            painter.rect_filled(edge, SELECTED_EDGE / 2.0, accent.ink);
        }
    }

    if !row.compact {
        paint_depth_lines(&painter, r, row.depth, ink.border);
    }

    let lit = row.selected || hover_pos.is_some_and(|p| r.contains(p));
    let mut action_responses = Vec::with_capacity(row.actions.len());
    for (index, action) in row.actions.iter().enumerate() {
        let center = pos2(slots.actions_x + (index as f32 + 0.5) * slots.action_width, slots.cy);
        let at = Rect::from_center_size(center, vec2(slots.action_width, ACTION_HEIGHT));
        let mut child = ui.new_child(UiBuilder::new().max_rect(at).id_salt((id, action.target)));
        if action.reason.is_some() {
            child.disable();
        }
        let show_button = lit || !action.hover_only;
        let mut action_resp = if show_button {
            quiet_icon_button_at(&mut child, at, action.icon, action.label)
        } else {
            child.interact(at, child.scope_id().with(action.target), Sense::hover())
        };
        let enabled = action.reason.is_none();
        let label = action.label;
        action_resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
        action_resp = if let Some(reason) = action.reason {
            action_resp.backing_on_disabled_hover_text(format!("{label}\n{reason}"))
        } else {
            action_resp.backing_on_hover_text(label)
        };
        torno_ui_registry::publish_rect(action.target, at);
        if enabled {
            torno_ui_registry::publish_target(action.target, at);
        }
        action_responses.push(action_resp);
    }

    let mut x = slots.content_x;
    if !row.icon.is_empty() && !(row.compact && row.swatch.is_some()) {
        let icon_rect = Rect::from_center_size(pos2(x + ICON_SIDE * 0.5, slots.cy), vec2(ICON_SIDE, ICON_SIDE));
        let opacity = if row.dim { 0.4 } else { 1.0 };
        if let Some(tint) = row.icon_ink {
            icons::paint_ink(&painter, icon_rect, row.icon, tint.gamma_multiply(opacity));
        } else {
            icons::paint_icon(&painter, icon_rect, row.icon, opacity);
        }
        x += ICON_STEP;
    }

    if let Some(swatch_color) = row.swatch {
        painter.circle(pos2(x + SWATCH_RADIUS, slots.cy), SWATCH_RADIUS, swatch_color, Stroke::new(1.0, ink.control_border));
        x += SWATCH_STEP;
    }

    let mut right = slots.end_x - row.badges.len() as f32 * BADGE_STEP;
    let handle = row.handle.unwrap_or(row.label);

    if let Some(status) = row.status {
        let status_rect = Rect::from_center_size(pos2(right - 8.0, slots.cy), vec2(STATUS_SIDE, STATUS_SIDE));
        icons::paint_icon(&painter, status_rect, status.icon(), 1.0);
        torno_ui_registry::publish_handle(&format!("status:{}:{handle}", status.icon()), status_rect.center());
        right = status_rect.left() - 5.0;
    }

    let compact_subtitle = if row.compact { row.subtitle } else { "" };
    let caption_share = if row.compact { 0.65 } else { 0.45 };
    for caption in [row.count, row.secondary, compact_subtitle] {
        if caption.is_empty() {
            continue;
        }
        let max_w = ((right - x) * caption_share).max(0.0);
        let galley = painter.layout_job(single_line_job(caption, FontId::proportional(size::CAPTION), ink.text_dim, max_w));
        right -= galley.size().x;
        let pos = pos2(right, slots.cy - galley.size().y * 0.5);
        painter.galley(pos, galley, ink.text_dim);
        right -= 6.0;
    }

    if row.modified {
        painter.circle_filled(pos2(right - 5.0, slots.cy), 2.5, ink.accent);
        right -= 10.0;
    }

    if !row.compact && !row.subtitle.is_empty() {
        let sub_room = (right - x).max(0.0);
        let sub_galley = painter.layout_job(single_line_job(row.subtitle, FontId::proportional(size::CAPTION), ink.text_dim, sub_room));
        painter.galley(pos2(x, r.top() + slots.line_height), sub_galley, ink.text_dim);
    }

    let action_reserve = if row.action.is_some() { NAME_ACTION_WIDTH + NAME_ACTION_GAP } else { 0.0 };
    let room = (right - x - action_reserve).max(0.0);
    let label_rect = Rect::from_min_max(pos2(x, r.top() + 1.0), pos2(x + room, r.top() + slots.line_height - 1.0));
    let label_color = if row.selected {
        accent.ink
    } else if let Some(c) = row.color {
        c
    } else if row.dim {
        ink.text_dim
    } else {
        ink.text
    };

    let shown = resolve_row_text(row.label, row.name);
    let label_galley = painter.layout_job(build_label_job(&shown, row.label, row.emphasis.clone(), row.selected, label_color, room));
    let label_elided = label_galley.elided;
    let name_rect = Rect::from_min_size(pos2(x, slots.cy - label_galley.size().y * 0.5), label_galley.size());
    painter.galley(name_rect.min, label_galley, label_color);

    let name_action =
        row.action.map(|_| Rect::from_min_size(pos2(name_rect.right() + NAME_ACTION_GAP, r.top()), vec2(NAME_ACTION_WIDTH, r.height())));

    let pressed_on = slots.classify(row, name_action, press_origin);
    let hovered_on = slots.classify(row, name_action, resp.hover_pos());

    if let (Some((action_icon, _)), Some(na_rect)) = (row.action, name_action) {
        let hot = hovered_on == SlotPart::NameAction;
        if hot {
            painter.rect_filled(na_rect.shrink2(vec2(0.0, 3.0)), 5, ink.nav_press);
        }
        let icon_rect = Rect::from_center_size(na_rect.center(), vec2(NAME_ACTION_ICON, NAME_ACTION_ICON));
        icons::paint_icon(&painter, icon_rect, action_icon, if hot { 1.0 } else { 0.6 });
        torno_ui_registry::publish_handle(&format!("action:{handle}"), na_rect.center());
    }

    let mut badge_x = name_action.map_or(name_rect.right(), |rect| rect.right()) + 6.0;
    for badge_name in row.badges {
        badge_x = badge_x.min(slots.end_x - BADGE_STEP);
        let badge_rect = Rect::from_center_size(pos2(badge_x + 6.0, slots.cy), vec2(BADGE_SIDE, BADGE_SIDE));
        glyphs::badge(&painter, badge_rect, badge_name, ink.text_dim);
        badge_x += BADGE_STEP;
    }

    if row.cut {
        paint_cut_frame(&painter, r, ink.text_dim);
    }

    if let Some(open) = row.fold {
        let fold_ink = if hovered_on == SlotPart::Fold { ink.text } else { ink.text_dim };
        disclosure(&painter, slots.fold_rect.center(), open, fold_ink);
        torno_ui_registry::publish_handle(&format!("fold:{handle}"), slots.fold_rect.center());
    }

    let eye_drag_target = ui.ctx().data(|d| d.get_temp::<bool>(eye_drag_id()));
    let eye_dragging = eye_drag_target.is_some();

    if let Some(shown_eye) = row.eye {
        let quiet = shown_eye && !(hovered || row.selected || eye_dragging);
        let opacity = if quiet {
            0.0
        } else if hovered_on == SlotPart::Eye {
            1.0
        } else if shown_eye {
            0.75
        } else {
            0.55
        };
        if opacity > 0.0 {
            let icon_rect = Rect::from_center_size(slots.eye_rect.center(), vec2(EYE_ICON_SIDE, EYE_ICON_SIDE));
            icons::paint_icon(&painter, icon_rect, if shown_eye { "eye" } else { "suppress" }, opacity);
        }
        torno_ui_registry::publish_handle(&format!("eye:{handle}"), slots.eye_rect.center());
    }

    if let Some(active) = row.radio {
        let center = slots.radio_rect.center();
        if active {
            painter.circle_filled(center, 6.0, ink.accent.gamma_multiply(0.25));
            painter.circle_filled(center, 3.0, ink.accent);
        } else {
            let ring_color = if hovered_on == SlotPart::Radio { ink.text } else { ink.nav_dim };
            painter.circle_stroke(center, 5.0, Stroke::new(1.0, ring_color));
        }
        torno_ui_registry::publish_handle(&format!("radio:{handle}"), center);
    }

    torno_ui_registry::publish_handle(&format!("indent:{handle}"), pos2(slots.start_x, slots.cy));
    torno_ui_registry::publish_rect(&format!("row_label:{handle}"), name_rect);
    torno_ui_registry::publish_handle(&format!("row:{handle}"), r.center());

    let click_part = slots.classify(row, name_action, resp.interact_pointer_pos());
    let was_clicked = resp.clicked();
    let clicked_part = |target: SlotPart| was_clicked && click_part == target;

    let mut eye_triggered = clicked_part(SlotPart::Eye);
    if let Some(shown_eye) = row.eye {
        if resp.drag_started() && pressed_on == SlotPart::Eye {
            let next_visible = !shown_eye;
            ui.ctx().data_mut(|d| {
                d.insert_temp(eye_drag_id(), next_visible);
            });
            eye_triggered = true;
        } else if let Some(target_visible) = eye_drag_target
            && primary_down
            && let Some(p) = hover_pos
            && slots.classify(row, name_action, Some(p)) == SlotPart::Eye
            && ui.rect_contains_pointer(slots.eye_rect)
        {
            let clip = ui.clip_rect();
            if p.y < clip.top() + AUTO_SCROLL_MARGIN {
                ui.scroll_to_rect(Rect::from_min_size(pos2(r.left(), clip.top() - AUTO_SCROLL_STEP), vec2(1.0, 1.0)), None);
            } else if p.y > clip.bottom() - AUTO_SCROLL_MARGIN {
                ui.scroll_to_rect(Rect::from_min_size(pos2(r.left(), clip.bottom() + AUTO_SCROLL_STEP), vec2(1.0, 1.0)), None);
            }
            ui.ctx().request_repaint();
            if target_visible != shown_eye {
                eye_triggered = true;
            }
        }
    }

    match hovered_on {
        SlotPart::Fold => {
            if let Some(open) = row.fold {
                let tip_key = if open { "ui.collapse" } else { "ui.expand" };
                resp = resp.backing_on_hover_text(tr(tip_key));
            }
        }
        SlotPart::Eye => {
            if let Some(shown_eye) = row.eye {
                let tip_key = if shown_eye { "ui.hide" } else { "ui.show" };
                if !row.compact && !row.eye_left {
                    let mut eye_anchor = resp.clone();
                    eye_anchor.rect = slots.eye_rect;
                    eye_anchor.interact_rect = slots.eye_rect;
                    let _ = eye_anchor.backing_on_hover_text(tr(tip_key));
                } else {
                    resp = resp.backing_on_hover_text(tr(tip_key));
                }
            }
        }
        SlotPart::Radio => {
            if let Some(active) = row.radio {
                let tip = if !row.radio_hint.is_empty() {
                    row.radio_hint.to_owned()
                } else if active {
                    tr("ui.active_component").to_owned()
                } else {
                    tr("ui.activate").to_owned()
                };
                resp = resp.backing_on_hover_text(tip);
            }
        }
        SlotPart::NameAction => {
            if let Some((_, tip)) = row.action {
                resp = resp.backing_on_hover_text(tr_label(tip));
            }
        }
        SlotPart::Actions | SlotPart::Body => {
            if let Some(status_tip) = row.status_tip {
                resp = resp.backing_on_hover_status(status_tip);
            } else {
                let state_tip = row.kind_tip.map(tr).or(row.tip);
                let mut lines: Vec<&str> = Vec::new();
                if let Some(state) = state_tip {
                    if label_elided {
                        lines.push(&shown);
                    }
                    lines.push(state);
                } else {
                    if !row.secondary.is_empty() {
                        lines.push(row.secondary);
                    }
                    if !row.count.is_empty() {
                        lines.push(row.count);
                    }
                    if label_elided || !lines.is_empty() {
                        lines.insert(0, &shown);
                    }
                }
                if !lines.is_empty() {
                    resp = resp.backing_on_hover_text(lines.join("\n"));
                }
            }
        }
    }

    let secondary = if resp.secondary_clicked() { resp.interact_pointer_pos().or(Some(r.left_bottom())) } else { None };
    let body_clicked = resp.clicked() && click_part == SlotPart::Body;
    let body_double = resp.double_clicked() && click_part == SlotPart::Body;

    RowResp {
        rect: Some(r),
        label_rect: Some(label_rect),
        row_id: Some(id),
        clicked: body_clicked,
        double: body_double,
        slow_rename: false,
        secondary,
        fold: clicked_part(SlotPart::Fold),
        eye: eye_triggered,
        eye_rect: row.eye.map(|_| slots.eye_rect.intersect(ui.clip_rect())),
        radio: clicked_part(SlotPart::Radio),
        action: clicked_part(SlotPart::NameAction),
        hovered,
        resp: Some(resp),
        on_control: pressed_on != SlotPart::Body,
        fold_at: row.fold.map(|_| slots.fold_rect.center()),
        eye_at: row.eye.map(|_| slots.eye_rect.center()),
        radio_at: row.radio.map(|_| slots.radio_rect.center()),
        label_left: Some(x),
        actions: action_responses,
    }
}

/// Renders the header band of a lens-switched tree (title, segmented lens switch, and search button).
/// Returns `true` when the search button was clicked.
pub fn tree_header(ui: &mut Ui, title: &str, lens: &mut usize, labels: &[&str], search_label: &str) -> bool {
    let t = Ink::get();
    let (band, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.form_header_height), Sense::hover());

    let search_rect = Rect::from_center_size(pos2(band.right() - t.space_8 - t.space_12, band.center().y), vec2(t.space_24, t.space_24));
    let search_clicked = quiet_icon_button_at(ui, search_rect, "ndl:search", search_label).clicked();
    torno_ui_registry::publish_target("render:tree:search", search_rect);

    let lens_font = type_face::semibold(t.font_small);
    let lens_width: f32 = labels
        .iter()
        .map(|label| ui.painter().layout_no_wrap((*label).to_owned(), lens_font.clone(), t.text).size().x + t.space_16 + t.space_4)
        .sum();
    let lens_right = search_rect.left() - t.space_8;
    let lens_left = (lens_right - lens_width).max(band.left() + t.space_24 * 2.0);
    let lens_top = band.center().y - (t.control_height - t.space_4) * 0.5;
    let lens_rect = Rect::from_min_max(pos2(lens_left, lens_top), pos2(lens_right.max(lens_left), band.bottom()));

    let mut lens_ui = ui.new_child(UiBuilder::new().max_rect(lens_rect).id_salt("tree_header_lens"));
    segmented(
        &mut lens_ui,
        lens,
        labels,
        Segments {
            small: true,
            compact: true,
            workspace_accent: true,
            proportional: true,
            targets: &["render:tree:by-object", "render:tree:by-look"],
            ..Default::default()
        },
    );

    let title_left = band.left() + t.space_12;
    let title_right = (lens_rect.left() - t.space_8).max(title_left);
    let title_rect = Rect::from_min_max(pos2(title_left, band.top()), pos2(title_right, band.bottom()));
    text::paint_text(ui, title_rect, title, type_face::semibold(t.font_heading), t.text, false);

    let band_painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(band));
    t.secondary_hline(&band_painter, band.x_range(), band.bottom(), t.dialog_rule);

    search_clicked
}
