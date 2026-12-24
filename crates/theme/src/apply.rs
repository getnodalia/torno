// SPDX-License-Identifier: MIT OR Apache-2.0
//! Installing the tokens into egui's style.

use egui::{CornerRadius, Stroke, Visuals, vec2};
use nodalia_theme::{border_width, engineering, for_egui};

use crate::{Tokens, is_dark, vision};

fn visuals(t: &Tokens, dark: bool) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    let square = t.radius_sm == 0;
    let surface_radius = CornerRadius::same(if square { 0 } else { t.radius_md });
    let widget_radius = CornerRadius::same(t.radius_sm);
    let ink = Stroke::new(border_width::THIN, t.text);
    let line = t.borders.control;

    v.dark_mode = dark;
    v.panel_fill = t.panel;
    v.window_fill = t.panel;
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.panel_header;
    v.code_bg_color = t.field;
    v.override_text_color = Some(t.text);
    v.hyperlink_color = t.accent;
    v.warn_fg_color = t.warning;
    v.error_fg_color = t.error;
    v.window_stroke = t.primary_border(t.border);
    v.window_corner_radius = surface_radius;
    v.menu_corner_radius = surface_radius;
    v.window_shadow = t.shell_shadow();
    v.popup_shadow = t.shell_shadow();
    v.selection.bg_fill = t.accent_soft;
    v.selection.stroke = Stroke::new(border_width::THIN, t.accent);

    let w = &mut v.widgets;
    for (widget, fill) in [
        (&mut w.noninteractive, t.panel),
        (&mut w.inactive, t.panel_header),
        (&mut w.hovered, t.hover),
        (&mut w.active, t.accent_soft),
        (&mut w.open, t.panel_header),
    ] {
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.fg_stroke = ink;
        widget.bg_stroke = line.unwrap_or(Stroke::NONE);
        widget.corner_radius = widget_radius;
    }
    w.noninteractive.bg_stroke = t.tertiary_border(t.border);
    if line.is_none() {
        engineering::flat_controls(&mut v);
    }
    v
}

/// Makes egui draw with the palette of the current darkness and colour vision mode.
pub fn apply(ctx: &egui::Context) {
    let dark = is_dark();
    let t = Tokens::themed(dark, vision());
    let theme = if dark { egui::Theme::Dark } else { egui::Theme::Light };
    ctx.set_theme(theme);
    let mut style = egui::Style::clone(&ctx.style_of(theme));
    style.visuals = visuals(&t, dark);
    style.spacing.item_spacing = vec2(t.space_8, t.space_4);
    style.spacing.button_padding = vec2(t.space_8, t.space_4);
    let kinetic = style.spacing.scroll.kinetic;
    style.spacing.scroll = for_egui::scroll_style();
    style.spacing.scroll.kinetic = kinetic;
    ctx.set_style_of(theme, style);
    ctx.request_repaint();
}
