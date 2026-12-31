// SPDX-License-Identifier: MIT OR Apache-2.0
//! The colour picker: a saturation and value square, a hue strip, numbers and recent colours.

use std::ops::RangeInclusive;

use egui::{
    Align2, Color32, Context, DragValue, FontId, Id, Key, Mesh, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, ecolor, pos2, style::NumericColorSpace, vec2,
};
use torno_theme::Tokens;
use torno_ui_registry::{publish_handle, publish_rect};

use super::Rgb;
use crate::recent_colors::{MAX_RECENT_COLORS, recent_colors, remember_color};
use crate::{BackingTooltipExt as _, disclosure, fields, icons, style, type_face, widget};

/// The square is this many controls tall.
const SQUARE_ROWS: f32 = 6.0;
/// Columns and rows of the gradient meshes.
const MESH_STEPS: usize = 16;
/// How long a spin button is held before it repeats, and how often it then does.
const REPEAT_AFTER: f64 = 0.4;
const REPEAT_EVERY: f64 = 0.05;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Format {
    #[default]
    U8,
    Linear,
    Hex,
}

/// What an open picker keeps.
#[derive(Clone, Default)]
struct Memory {
    /// The colour the numbers below stand for.
    rgb: Option<Rgb>,
    /// Hue, saturation and value, each 0 to 1.
    hsv: [f32; 3],
    code: String,
    code_of: (Rgb, u8),
    /// The recent colour recorded by this picker, which its next pick replaces.
    recorded: Option<Rgb>,
    /// A pick to record when the pointer is let go.
    due: bool,
}

fn format_id() -> Id {
    Id::unique("torno-kit/color-format")
}

pub(super) fn forget(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.remove::<Memory>(id));
}

fn hsv_of([r, g, b]: Rgb) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|c| f32::from(c) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let spread = max - min;
    let hue = if spread <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / spread).rem_euclid(6.0)
    } else if max == g {
        (b - r) / spread + 2.0
    } else {
        (r - g) / spread + 4.0
    };
    [hue / 6.0, if max > 0.0 { spread / max } else { 0.0 }, max]
}

fn rgb_of([h, s, v]: [f32; 3]) -> Rgb {
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let channel = |n: f32| {
        let k = (n + h.clamp(0.0, 1.0) * 6.0).rem_euclid(6.0);
        let value = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
        (value * 255.0).round() as u8
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

fn alpha_of(opacity: Option<&f64>) -> u8 {
    opacity.filter(|o| o.is_finite()).map_or(255, |o| (o.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn hex_of([r, g, b]: Rgb, alpha: u8) -> String {
    if alpha == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{alpha:02x}") }
}

/// The colour and, for eight digits, the opacity of `#rrggbb` or `#rrggbbaa`.
fn parse_hex(text: &str) -> Option<(Rgb, Option<u8>)> {
    let digits = text.trim().strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    let rgb = [byte(0)?, byte(2)?, byte(4)?];
    Some((rgb, if digits.len() == 8 { Some(byte(6)?) } else { None }))
}

fn publish_both(ui: &Ui, name: &str, rect: Rect) {
    if ui.is_visible() {
        publish_rect(name, rect);
        publish_handle(name, rect.center());
    }
}

/// Fills a rounded rect with `color` of the position in it, each 0 to 1. The corners stay clear.
fn gradient(ui: &Ui, rect: Rect, radius: f32, color: impl Fn(f32, f32) -> Color32) {
    if !ui.is_rect_visible(rect) || !(rect.width() > 0.0) || !(rect.height() > 0.0) {
        return;
    }
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    // Rows are closer together where the corners curve.
    let curve = (0..=4u8).map(|i| radius * f32::from(i) / 4.0);
    let mut heights: Vec<f32> = (0..=MESH_STEPS).map(|i| rect.height() * i as f32 / MESH_STEPS as f32).collect();
    heights.extend(curve.clone().chain(curve.map(|y| rect.height() - y)));
    heights.sort_by(f32::total_cmp);
    heights.dedup();
    let mut mesh = Mesh::default();
    let per_row = MESH_STEPS + 1;
    for y in &heights {
        let edge = y.min(rect.height() - y);
        let inset = if edge < radius { radius - (radius * radius - (radius - edge).powi(2)).max(0.0).sqrt() } else { 0.0 };
        for i in 0..per_row {
            let x = inset + (rect.width() - 2.0 * inset) * i as f32 / MESH_STEPS as f32;
            mesh.colored_vertex(pos2(rect.left() + x, rect.top() + y), color(x / rect.width(), y / rect.height()));
        }
    }
    for row in 0..heights.len().saturating_sub(1) {
        for i in 0..MESH_STEPS {
            let a = (row * per_row + i) as u32;
            let b = a + per_row as u32;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(a + 1, b + 1, b);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// The ring that marks the current point.
fn ring(ui: &Ui, at: Pos2) {
    let t = Tokens::get();
    ui.painter().circle_stroke(at, t.space_6, Stroke::new(style::RING, t.figure_white));
    ui.painter().circle_stroke(at, t.space_6 + style::RING, Stroke::new(style::LINE, t.figure_black));
}

/// Where the pointer is in a surface it holds or clicked, each 0 to 1.
fn pointed(response: &Response, rect: Rect) -> Option<(f32, f32)> {
    if !(response.is_pointer_button_down_on() || response.clicked()) {
        return None;
    }
    let at = response.interact_pointer_pos()?;
    let x = (at.x - rect.left()) / rect.width().max(1.0);
    let y = (at.y - rect.top()) / rect.height().max(1.0);
    (x.is_finite() && y.is_finite()).then(|| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
}

fn square(ui: &mut Ui, hsv: &mut [f32; 3]) -> bool {
    let t = Tokens::get();
    let size = vec2(widget::available(ui), SQUARE_ROWS * t.control_height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let mut changed = false;
    if let Some((x, y)) = pointed(&response, rect) {
        let next = [hsv[0], x, 1.0 - y];
        changed = next != *hsv;
        *hsv = next;
    }
    let hue = hsv[0];
    gradient(ui, rect, f32::from(t.control_radius), |x, y| {
        let [r, g, b] = rgb_of([hue, x, 1.0 - y]);
        Color32::from_rgb(r, g, b)
    });
    ring(ui, pos2(rect.left() + hsv[1] * rect.width(), rect.top() + (1.0 - hsv[2]) * rect.height()));
    let name = torno_ui_text::tr("color.saturation_value");
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Unknown, enabled, name));
    publish_both(ui, "color:sv", rect);
    changed
}

fn hue_strip(ui: &mut Ui, hsv: &mut [f32; 3]) -> bool {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(vec2(widget::available(ui), t.space_14), Sense::click_and_drag());
    let mut changed = false;
    if let Some((x, _)) = pointed(&response, rect) {
        changed = x != hsv[0];
        hsv[0] = x;
    }
    if response.has_focus() {
        let step = ui.input(|i| i.num_presses(Key::ArrowRight) as f32 - i.num_presses(Key::ArrowLeft) as f32);
        if step != 0.0 {
            hsv[0] = (hsv[0] + step / 360.0).clamp(0.0, 1.0);
            changed = true;
        }
        ui.memory_mut(|m| {
            let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
            m.set_focus_lock_filter(response.id, filter);
        });
    }
    gradient(ui, rect, rect.height() / 2.0, |x, _| {
        let [r, g, b] = rgb_of([x, 1.0, 1.0]);
        Color32::from_rgb(r, g, b)
    });
    widget::focus_ring(ui.painter(), rect, style::pill(rect.height()), &response, &t);
    ring(ui, pos2(rect.left() + hsv[0] * rect.width(), rect.center().y));
    let (enabled, degrees) = (response.enabled(), f64::from(hsv[0]) * 360.0);
    response.widget_info(|| WidgetInfo::slider(enabled, degrees.round(), "H"));
    publish_both(ui, "color:hue", rect);
    changed
}

fn button(ui: &mut Ui, id: Id, rect: Rect, words: &str, selected: bool) -> Response {
    let t = Tokens::get();
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    if ui.is_rect_visible(rect) {
        let radius = style::control_radius(&t);
        let (fill, ink) = if selected {
            (t.selected_bg, crate::selection_ink(&t))
        } else if response.hovered() {
            (t.hover, t.form_ink)
        } else {
            (style::surface(&t), t.form_ink)
        };
        ui.painter().rect_filled(rect, radius, fill);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, words, type_face::medium(t.font_small), ink);
    }
    response
}

/// The sample, the format choice and the copy button.
fn format_line(ui: &mut Ui, id: Id, rgb: Rgb, alpha: u8, code: &str, format: &mut Format) {
    let t = Tokens::get();
    let (line, _) = ui.allocate_exact_size(vec2(widget::available(ui), t.control_height), Sense::hover());
    let sample = Rect::from_min_size(line.min, vec2(t.control_height, t.control_height));
    let copy = Rect::from_min_size(pos2(line.right() - t.control_height, line.top()), sample.size());
    let edge = Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::SWATCH_EDGE));
    ui.painter().rect(sample, style::control_radius(&t), Color32::from_rgb(rgb[0], rgb[1], rgb[2]), edge, StrokeKind::Inside);
    publish_both(ui, "color:current", sample);
    let segment = crate::dimension((copy.left() - sample.right() - 2.0 * t.space_8) / 3.0);
    let choices = [(Format::U8, "U8", "color.gamma"), (Format::Linear, "F", "color.linear"), (Format::Hex, "Hex", "color.hex_help")];
    for (i, (choice, word, tip)) in choices.into_iter().enumerate() {
        let left = sample.right() + t.space_8 + segment * i as f32;
        let rect = Rect::from_min_size(pos2(left, line.top()), vec2(segment, t.control_height));
        let chosen = *format == choice;
        let response = button(ui, id.with(("format", i)), rect, word, chosen);
        let enabled = response.enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, chosen, word));
        publish_both(ui, &format!("color:format:{word}"), rect);
        if response.clicked() {
            *format = choice;
        }
        response.on_backed_text(torno_ui_text::tr(tip));
    }
    let response = button(ui, id.with("copy"), copy, "", false);
    let icon = Rect::from_center_size(copy.center(), vec2(style::ICON, style::ICON));
    icons::paint_ink(ui.painter(), icon, "ndl:copy", t.form_ink);
    let words = torno_ui_text::tr_label("Copy");
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, words));
    publish_both(ui, "color:copy", copy);
    if response.clicked() {
        // A code that stands for this colour is copied as it was typed.
        let typed = *format == Format::Hex && parse_hex(code).is_some_and(|(typed, _)| typed == rgb);
        ui.ctx().copy_text(if typed { code.trim().to_owned() } else { copied(rgb, alpha, *format) });
    }
    response.on_backed_text(words);
}

/// What the copy button writes.
fn copied([r, g, b]: Rgb, alpha: u8, format: Format) -> String {
    match format {
        Format::Hex => hex_of([r, g, b], alpha),
        Format::U8 => format!("{r}, {g}, {b}"),
        Format::Linear => {
            let [r, g, b] = [r, g, b].map(ecolor::linear_f32_from_gamma_u8);
            format!("{r:.3}, {g:.3}, {b:.3}")
        }
    }
}

/// How a number of the picker is edited.
struct Channel {
    letter: &'static str,
    range: RangeInclusive<f64>,
    step: f64,
    decimals: usize,
}

/// A spin button: one step on a press, then more while it is held. Returns the steps of this frame.
fn spin(ui: &mut Ui, rect: Rect, letter: &str, up: bool) -> bool {
    let t = Tokens::get();
    let direction = if up { "up" } else { "down" };
    let id = ui.scope_id().with(("spin", letter, direction));
    let response = widget::hand(ui.interact(rect, id, Sense::click()));
    if ui.is_rect_visible(rect) {
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 0, t.hover);
        }
        if up {
            disclosure::disclosure_up(ui.painter(), rect.center(), t.form_dim);
        } else {
            disclosure::disclosure(ui.painter(), rect.center(), true, t.form_dim);
        }
    }
    let words = torno_ui_text::tr(if up { "color.step_up" } else { "color.step_down" });
    let enabled = response.enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, words));
    publish_both(ui, &format!("color:spin:{letter}:{direction}"), rect);
    let (now, pressed, clicking) = ui.input(|i| (i.time, i.pointer.primary_pressed(), i.pointer.any_click()));
    if response.is_pointer_button_down_on() {
        let next: Option<f64> = ui.data(|d| d.get_temp(id));
        let step = pressed || next.is_some_and(|next| now >= next);
        if step {
            let wait = if pressed { REPEAT_AFTER } else { REPEAT_EVERY };
            ui.data_mut(|d| d.insert_temp(id, now + wait));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(REPEAT_EVERY));
        step
    } else {
        ui.data_mut(|d| d.remove::<f64>(id));
        // A press from the keyboard or an assistive tool.
        response.clicked() && !clicking
    }
}

/// Three numbers side by side. Returns the changed values.
fn channels(ui: &mut Ui, values: &mut [f64; 3], channels: [Channel; 3]) -> bool {
    let t = Tokens::get();
    let head = t.font_small + t.space_4;
    let (row, _) = ui.allocate_exact_size(vec2(widget::available(ui), head + t.control_height), Sense::hover());
    let column = crate::dimension((row.width() - 2.0 * t.space_8) / 3.0);
    let mut changed = false;
    for (i, (value, channel)) in values.iter_mut().zip(channels).enumerate() {
        let left = row.left() + (column + t.space_8) * i as f32;
        let field = Rect::from_min_size(pos2(left, row.top() + head), vec2(crate::dimension(column - t.space_14), t.control_height));
        let top = pos2(left + column / 2.0, row.top());
        ui.painter().text(top, Align2::CENTER_TOP, channel.letter, FontId::proportional(t.font_small), t.form_dim);
        let builder = UiBuilder::new().id_salt(("channel", channel.letter)).max_rect(field);
        let mut child = ui.new_child(builder);
        let mut edited = *value;
        let drag = DragValue::new(&mut edited)
            .range(channel.range.clone())
            .speed(channel.step)
            .max_decimals(channel.decimals)
            .min_decimals(channel.decimals)
            .custom_parser(fields::parse_number);
        let response = fields::drag_box(&mut child, field.width(), drag);
        publish_both(ui, &format!("color:channel:{}", channel.letter), field);
        if response.changed() && edited.is_finite() {
            changed = true;
            *value = edited;
        }
        let half = t.control_height / 2.0;
        let up = Rect::from_min_size(pos2(field.right(), field.top()), vec2(t.space_14, half));
        let down = up.translate(vec2(0.0, half));
        for (rect, sign) in [(up, 1.0), (down, -1.0)] {
            if spin(ui, rect, channel.letter, sign > 0.0) {
                let next = (*value + sign * channel.step).clamp(*channel.range.start(), *channel.range.end());
                changed |= next != *value;
                *value = next;
            }
        }
    }
    changed
}

/// The recent colours in one line; returns the one picked.
fn recent(ui: &mut Ui, id: Id) -> Option<Rgb> {
    let t = Tokens::get();
    let colors = recent_colors(ui.ctx());
    let (row, response) = ui.allocate_exact_size(vec2(widget::available(ui), t.control_height), Sense::hover());
    publish_both(ui, "color:recent", row);
    if colors.is_empty() {
        response.on_backed_text(torno_ui_text::tr("color.recent_help"));
        return None;
    }
    let gaps = (MAX_RECENT_COLORS - 1) as f32 * t.space_4;
    let side = crate::dimension((row.width() - gaps) / MAX_RECENT_COLORS as f32).min(t.control_height);
    let mut picked = None;
    for (i, color) in colors.iter().take(MAX_RECENT_COLORS).enumerate() {
        let left = row.left() + (side + t.space_4) * i as f32;
        let rect = Rect::from_min_size(pos2(left, row.center().y - side / 2.0), vec2(side, side));
        let response = widget::hand(ui.interact(rect, id.with(("recent", i)), Sense::click()));
        let radius = style::control_radius(&t);
        let edge = Stroke::new(style::LINE, t.form_ink.gamma_multiply(style::SWATCH_EDGE));
        ui.painter().rect(rect, radius, Color32::from_rgb(color[0], color[1], color[2]), edge, StrokeKind::Inside);
        widget::focus_ring(ui.painter(), rect, radius, &response, &t);
        let code = hex_of(*color, 255);
        let enabled = response.enabled();
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &code));
        publish_both(ui, &format!("color:recent:{i}"), rect);
        if response.clicked() {
            picked = Some(*color);
        }
        response.on_backed_text(code);
    }
    picked
}

/// The picker. Returns whether the person changed something.
pub(super) fn picker(ui: &mut Ui, id: Id, rgb: &mut Rgb, mut opacity: Option<&mut f64>, mixed: bool) -> bool {
    let t = Tokens::get();
    let mut memory: Memory = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let shared: Format = ui.data(|d| d.get_temp(format_id())).unwrap_or_default();
    let mut format = shared;
    if memory.rgb != Some(*rgb) {
        memory.hsv = hsv_of(*rgb);
        memory.rgb = Some(*rgb);
    }
    let alpha = alpha_of(opacity.as_deref());
    if memory.code.is_empty() || memory.code_of != (*rgb, alpha) {
        memory.code = hex_of(*rgb, alpha);
        memory.code_of = (*rgb, alpha);
    }

    let mut changed = false;
    let mut from_recent = false;
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = t.space_10;
        let mut hsv = memory.hsv;
        let mut turned = square(ui, &mut hsv);
        turned |= hue_strip(ui, &mut hsv);
        format_line(ui, id, *rgb, alpha, &memory.code, &mut format);

        match format {
            Format::Hex => {
                ui.label(egui::RichText::new("Hex").size(t.font_small).color(t.form_dim));
                let code_id = id.with("code");
                let response = fields::cell_editor(ui, code_id, &mut memory.code, "", false);
                publish_both(ui, "color:hex", response.rect);
                if response.changed()
                    && let Some((typed, typed_alpha)) = parse_hex(&memory.code)
                    && (opacity.is_some() || typed_alpha.is_none_or(|a| a == 255))
                {
                    let new_alpha = typed_alpha.unwrap_or(alpha);
                    changed |= mixed || typed != *rgb || new_alpha != alpha;
                    if let (Some(opacity), Some(a)) = (&mut opacity, typed_alpha)
                        && a != alpha
                    {
                        **opacity = f64::from(a) / 255.0;
                    }
                    if typed != *rgb {
                        *rgb = typed;
                        hsv = hsv_of(typed);
                        memory.rgb = Some(typed);
                    }
                    // What was typed stays as typed.
                    memory.code_of = (typed, new_alpha);
                    memory.due = true;
                }
            }
            Format::U8 => {
                let mut values = rgb.map(f64::from);
                let channel = |letter| Channel { letter, range: 0.0..=255.0, step: 1.0, decimals: 0 };
                if channels(ui, &mut values, [channel("R"), channel("G"), channel("B")]) {
                    let next = values.map(|v| v.round().clamp(0.0, 255.0) as u8);
                    if next != *rgb {
                        *rgb = next;
                        hsv = hsv_of(next);
                        memory.rgb = Some(next);
                        changed = true;
                        memory.due = true;
                    }
                }
            }
            Format::Linear => {
                let shown = rgb.map(|c| f64::from(ecolor::linear_f32_from_gamma_u8(c)));
                let mut values = shown;
                let channel = |letter| Channel { letter, range: 0.0..=1.0, step: 0.01, decimals: 3 };
                if channels(ui, &mut values, [channel("R"), channel("G"), channel("B")]) {
                    // Only the channels that were edited are converted back.
                    let mut next = *rgb;
                    for ((byte, value), was) in next.iter_mut().zip(values).zip(shown) {
                        if value != was {
                            *byte = ecolor::gamma_u8_from_linear_f32(value.clamp(0.0, 1.0) as f32);
                        }
                    }
                    if next != *rgb {
                        *rgb = next;
                        hsv = hsv_of(next);
                        memory.rgb = Some(next);
                        changed = true;
                        memory.due = true;
                    }
                }
            }
        }

        let scale = [360.0, 100.0, 100.0];
        let mut values = [0.0; 3];
        for ((value, part), scale) in values.iter_mut().zip(hsv).zip(scale) {
            *value = (f64::from(part) * scale).round();
        }
        let was = values;
        let channel = |letter, most| Channel { letter, range: 0.0..=most, step: 1.0, decimals: 0 };
        if channels(ui, &mut values, [channel("H", 360.0), channel("S", 100.0), channel("V", 100.0)]) {
            for (((part, value), was), scale) in hsv.iter_mut().zip(values).zip(was).zip(scale) {
                if value != was {
                    *part = (value / scale) as f32;
                    turned = true;
                }
            }
        }

        if turned {
            memory.hsv = hsv;
            *rgb = rgb_of(hsv);
            memory.rgb = Some(*rgb);
            changed = true;
            memory.due = true;
        } else {
            memory.hsv = hsv;
        }

        if let Some(picked) = recent(ui, id) {
            changed |= mixed || picked != *rgb;
            if picked != *rgb {
                *rgb = picked;
                memory.hsv = hsv_of(picked);
                memory.rgb = Some(picked);
            }
            from_recent = true;
        }
    });
    if ui.is_visible() {
        publish_rect("color:popover", inner.response.rect);
    }

    if from_recent {
        remember_color(ui.ctx(), *rgb, memory.recorded.filter(|recorded| recorded != rgb));
        memory.recorded = None;
        memory.due = false;
    } else if memory.due && !ui.input(|i| i.pointer.primary_down()) {
        remember_color(ui.ctx(), *rgb, memory.recorded);
        memory.recorded = Some(*rgb);
        memory.due = false;
    }
    if format != shared {
        ui.data_mut(|d| d.insert_temp(format_id(), format));
        let space = match format {
            Format::U8 => Some(NumericColorSpace::GammaByte),
            Format::Linear => Some(NumericColorSpace::Linear),
            Format::Hex => None,
        };
        if let Some(space) = space {
            ui.ctx().all_styles_mut(|style| style.visuals.numeric_color_space = space);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, memory));
    changed
}

/// The picker drawn in place. Returns whether the colour changed.
pub fn color_popover(ui: &mut Ui, rgb: &mut Rgb) -> bool {
    let id = ui.make_persistent_id("color-popover");
    picker(ui, id, rgb, None, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_colour_survives_hsv() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    assert_eq!(rgb_of(hsv_of([r, g, b])), [r, g, b]);
                }
            }
        }
    }

    #[test]
    fn codes() {
        assert_eq!(parse_hex("#0aF0ff"), Some(([10, 240, 255], None)));
        assert_eq!(parse_hex("#00000080"), Some(([0, 0, 0], Some(128))));
        for bad in ["", "#", "0af0ff", "#0af0f", "#0af0ff0", "#gggggg", "#+1+1+1", "#ñññ", "#ffffffffff"] {
            assert_eq!(parse_hex(bad), None, "{bad}");
        }
        assert_eq!(copied([255, 0, 128], 255, Format::U8), "255, 0, 128");
        assert_eq!(copied([255, 0, 0], 128, Format::Hex), "#ff000080");
        assert_eq!(copied([255, 0, 0], 255, Format::Linear), "1.000, 0.000, 0.000");
    }
}
