// SPDX-License-Identifier: MIT OR Apache-2.0
//! Recovery banner and recoverable-document review strips with 3-tier responsive button layout.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use torno_theme::{Tokens, ndl};
use torno_ui_registry::{publish_handle, publish_rect};

use super::{Banner, Kit, Label, Reviews};
use crate::{icons, type_face};

const RADIUS: f32 = 14.0;
const PAD: f32 = 14.0;
const BUTTON: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
const BADGE: f32 = 36.0;
const WORDS: f32 = 240.0;

struct StripAction<'a, A> {
    id: String,
    label: Label<'a>,
    chosen: A,
}

struct Planned {
    height: f32,
    text_width: f32,
    line_height: f32,
    buttons: Vec<Rect>,
}

fn plan(width: f32, lead: f32, words_min: f32, button_widths: &[f32], measure: impl FnOnce(f32) -> f32) -> Planned {
    let row_width: f32 = button_widths.iter().sum::<f32>() + BUTTON_GAP * button_widths.len().saturating_sub(1) as f32;
    let beside = width >= lead + words_min + PAD + row_width;

    if beside {
        let text_width = (width - lead - PAD - row_width).max(1.0);
        let text_h = measure(text_width);
        let tall = if lead > 0.0 { text_h.max(BADGE) } else { text_h };
        let line = tall.max(BUTTON);
        let mut x = width - row_width;
        let y = (line - BUTTON) / 2.0;
        let buttons = button_widths
            .iter()
            .map(|&w| {
                let rect = Rect::from_min_size(pos2(x, y), vec2(w, BUTTON));
                x += w + BUTTON_GAP;
                rect
            })
            .collect();
        return Planned { height: line, text_width, line_height: line, buttons };
    }

    let text_width = (width - lead).max(1.0);
    let text_h = measure(text_width);
    let line = if lead > 0.0 { text_h.max(BADGE) } else { text_h };
    let top = line + PAD;

    if row_width <= width {
        let mut x = 0.0;
        let buttons = button_widths
            .iter()
            .map(|&w| {
                let rect = Rect::from_min_size(pos2(x, top), vec2(w, BUTTON));
                x += w + BUTTON_GAP;
                rect
            })
            .collect();
        Planned { height: top + BUTTON, text_width, line_height: line, buttons }
    } else {
        let mut y = top;
        let buttons: Vec<Rect> = button_widths
            .iter()
            .map(|_| {
                let rect = Rect::from_min_size(pos2(0.0, y), vec2(width, BUTTON));
                y += BUTTON + BUTTON_GAP;
                rect
            })
            .collect();
        let total = if buttons.is_empty() { line } else { y - BUTTON_GAP };
        Planned { height: total, text_width, line_height: line, buttons }
    }
}

fn strip<A>(ui: &mut Ui, mut job: LayoutJob, background: Color32, badge: Option<Color32>, actions: Vec<StripAction<'_, A>>) -> Option<A> {
    let t = Tokens::get();
    let face = type_face::semibold(t.font_button);
    let button_widths: Vec<f32> = actions
        .iter()
        .map(|act| ui.painter().layout_no_wrap(act.label.as_ref().to_owned(), face.clone(), Color32::PLACEHOLDER).size().x + 28.0)
        .collect();

    let width = (ui.available_width() - 2.0 * PAD).max(1.0);
    let lead = if badge.is_some() { BADGE + PAD } else { 0.0 };

    let mut galley_holder = None;
    let layout = plan(width, lead, WORDS, &button_widths, |text_w| {
        job.wrap.max_width = text_w;
        let g = ui.painter().layout_job(job.clone());
        let h = g.size().y;
        galley_holder = Some(g);
        h
    });

    let galley = galley_holder.unwrap_or_else(|| {
        job.wrap.max_width = layout.text_width;
        ui.painter().layout_job(job)
    });

    let (outer, _) = ui.allocate_exact_size(vec2(width, layout.height) + Vec2::splat(2.0 * PAD), Sense::hover());
    ui.painter().rect_filled(outer, RADIUS, background);

    let origin = outer.min + Vec2::splat(PAD);
    if let Some(ink) = badge {
        let badge_rect = Rect::from_min_size(pos2(origin.x, origin.y + (layout.line_height - BADGE) / 2.0), Vec2::splat(BADGE));
        ui.painter().rect_filled(badge_rect, 10.0, ink.gamma_multiply(0.16));
        icons::paint_ink(ui.painter(), badge_rect.shrink(9.0), "status_recovery", ink);
    }

    let text_pos = pos2(origin.x + lead, origin.y + (layout.line_height - galley.size().y) / 2.0);
    ui.painter().galley(text_pos, galley, Color32::PLACEHOLDER);

    let mut picked = None;
    for (index, (act, rect)) in actions.into_iter().zip(layout.buttons).enumerate() {
        let placed = rect.translate(origin.to_vec2());
        let style = if index == 0 { crate::Button::Primary } else { crate::Button::Normal };
        let response = crate::actions::button_at(ui, &act.id, placed, RichText::new(act.label.as_ref()).font(face.clone()), style);
        publish_handle(&act.id, response.rect.center());
        publish_rect(&act.id, response.rect);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if picked.is_none() && response.clicked() {
            picked = Some(act.chosen);
        }
    }

    picked
}

pub(super) fn banner<A>(ui: &mut Ui, kit: &Kit<'_>, banner: Banner<'_, A>) -> Option<A> {
    let t = Tokens::get();
    let p = &kit.look.palette;
    let primary = ndl::c(p.text_primary);
    let mut job = LayoutJob::default();
    job.append(&banner.title, 0.0, TextFormat { font_id: type_face::semibold(t.font_button), color: primary, ..Default::default() });
    job.append(&banner.before_filename, 0.0, TextFormat { font_id: FontId::proportional(t.font_button), color: primary, ..Default::default() });
    job.append(&banner.filename, 0.0, TextFormat { font_id: FontId::monospace(t.font_label), color: primary, ..Default::default() });
    job.append(&banner.after_filename, 0.0, TextFormat { font_id: FontId::proportional(t.font_button), color: primary, ..Default::default() });

    let mut actions = vec![StripAction { id: format!("{}:recovery:recover", kit.id), label: banner.recover.0, chosen: banner.recover.1 }];
    if let Some((label, chosen)) = banner.discard {
        actions.push(StripAction { id: format!("{}:recovery:discard", kit.id), label, chosen });
    }

    strip(ui, job, ndl::c(p.status_warning_bg), Some(ndl::c(p.status_warning_fg)), actions)
}

pub(super) fn reviews<A>(ui: &mut Ui, kit: &Kit<'_>, reviews: Reviews<'_, A>) -> Option<A> {
    if reviews.items.is_empty() {
        crate::text(ui, &reviews.empty, crate::Text::Hint(&format!("{}_empty", kit.id)));
        return None;
    }

    let t = Tokens::get();
    let p = &kit.look.palette;
    let mut picked = None;
    for (index, review) in reviews.items.into_iter().enumerate() {
        let mut job = LayoutJob::default();
        job.append(
            &review.title,
            0.0,
            TextFormat { font_id: type_face::semibold(t.font_button), color: ndl::c(p.text_primary), ..Default::default() },
        );
        job.append(
            &format!("\n{}", review.detail.trim()),
            0.0,
            TextFormat { font_id: FontId::proportional(t.font_body), color: ndl::c(p.text_secondary), ..Default::default() },
        );
        let actions = vec![
            StripAction { id: format!("{}:recovery:{index}:recover", kit.id), label: review.recover.0, chosen: review.recover.1 },
            StripAction { id: format!("{}:recovery:{index}:discard", kit.id), label: review.discard.0, chosen: review.discard.1 },
        ];
        let chosen = strip(ui, job, ndl::c(p.surface_raised), None, actions);
        if picked.is_none() {
            picked = chosen;
        }
        ui.add_space(BUTTON_GAP);
    }

    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strips_buttons_move_below_the_words_and_then_one_to_a_line_as_it_narrows() {
        let widths = [90.0, 90.0];

        let wide = plan(600.0, BADGE + PAD, WORDS, &widths, |_| 36.0);
        assert_eq!(wide.buttons.len(), 2);
        let a = wide.buttons.first().expect("btn 0");
        let b = wide.buttons.get(1).expect("btn 1");
        assert_eq!(a.top(), b.top());
        assert!(a.right() < b.left());
        assert!(a.left() >= BADGE + PAD + WORDS);

        let medium = plan(300.0, BADGE + PAD, WORDS, &widths, |_| 40.0);
        let a = medium.buttons.first().expect("btn 0");
        let b = medium.buttons.get(1).expect("btn 1");
        assert_eq!(a.top(), b.top());
        assert!(a.top() >= 40.0 + PAD);
        assert!(a.right() < b.left());
        assert!(b.right() <= 300.0);

        let narrow = plan(120.0, BADGE + PAD, WORDS, &widths, |_| 60.0);
        let a = narrow.buttons.first().expect("btn 0");
        let b = narrow.buttons.get(1).expect("btn 1");
        assert!(b.top() > a.bottom());
        assert_eq!(a.width(), 120.0);
        assert_eq!(b.width(), 120.0);
        assert!(b.bottom() <= narrow.height + 0.01);
    }
}
