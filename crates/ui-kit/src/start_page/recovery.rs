//! Designs a crash left behind: a banner for the latest, and the list of them all.
use super::{Banner, Kit, Label, Reviews};
use crate::actions::Button;
use egui::{Color32, FontId, Rect, Sense, Ui, Vec2, pos2, text::LayoutJob, vec2};
use torno_theme::Tokens;

const RADIUS: f32 = 14.0;
const PAD: f32 = 14.0;
const BUTTON: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
const BADGE: f32 = 36.0;
/// The words keep at least this width beside the buttons; with less the buttons go underneath.
const WORDS: f32 = 240.0;

/// One thing to do about a design. The first of a strip is the one it recommends.
struct Act<'a> {
    id: String,
    label: Label<'a>,
}

pub(super) fn banner<A>(ui: &mut Ui, kit: &Kit<'_>, banner: Banner<'_, A>) -> Option<A> {
    let id = format!("{}:recovery", kit.id);
    let ink = kit.ink(|p| p.text_primary);
    let mut words = LayoutJob::default();
    let plain = FontId::proportional(Tokens::get().font_button);
    for (text, font) in [
        (&banner.title, crate::type_face::semibold(Tokens::get().font_button)),
        (&banner.before_filename, plain.clone()),
        (&banner.filename, FontId::monospace(Tokens::get().font_label)),
        (&banner.after_filename, plain),
    ] {
        words.append(text, 0.0, egui::TextFormat::simple(font, ink));
    }
    let (recover, recovers) = banner.recover;
    let mut acts = vec![Act { id: format!("{id}:recover"), label: recover }];
    let mut picks = vec![recovers];
    if let Some((discard, discards)) = banner.discard {
        acts.push(Act { id: format!("{id}:discard"), label: discard });
        picks.push(discards);
    }
    let pressed = strip(ui, kit, words, Some(kit.ink(|p| p.status_warning_fg)), &acts)?;
    picks.into_iter().nth(pressed)
}

pub(super) fn reviews<A>(ui: &mut Ui, kit: &Kit<'_>, reviews: Reviews<'_, A>) -> Option<A> {
    if reviews.items.is_empty() {
        nodalia_theme::office::hint(ui, &kit.home, &reviews.empty);
    }
    let mut chosen = None;
    for (index, review) in reviews.items.into_iter().enumerate() {
        let id = format!("{}:recovery:{index}", kit.id);
        let mut words = LayoutJob::default();
        words.append(
            &review.title,
            0.0,
            egui::TextFormat::simple(crate::type_face::semibold(Tokens::get().font_button), kit.ink(|p| p.text_primary)),
        );
        let detail = format!("\n{}", review.detail.trim());
        words.append(&detail, 0.0, egui::TextFormat::simple(FontId::proportional(Tokens::get().font_body), kit.ink(|p| p.text_secondary)));
        let acts = [Act { id: format!("{id}:recover"), label: review.recover.0 }, Act { id: format!("{id}:discard"), label: review.discard.0 }];
        match strip(ui, kit, words, None, &acts) {
            Some(0) => chosen = Some(review.recover.1),
            Some(_) => chosen = Some(review.discard.1),
            None => {}
        }
        ui.add_space(BUTTON_GAP);
    }
    chosen
}

/// Where the parts of a strip go, from its inner top left.
struct Plan {
    height: f32,
    words: Vec2,
    buttons: Vec<Rect>,
}

/// Buttons at the right of the words, below them in a row, or below them one to a line: the first
/// that fits `width`. `lead` is what the badge takes before the words.
fn plan(width: f32, lead: f32, words: f32, buttons: &[f32], measure: impl Fn(f32) -> f32) -> Plan {
    let gaps = BUTTON_GAP * buttons.len().saturating_sub(1) as f32;
    let row = buttons.iter().sum::<f32>() + gaps;
    let beside = width >= lead + words + PAD + row;
    let tall = measure((width - lead - if beside { PAD + row } else { 0.0 }).max(1.0)).max(if lead > 0.0 { BADGE } else { 0.0 });
    let line = if beside { tall.max(BUTTON) } else { tall };
    let mut at = if beside { pos2(width - row, (line - BUTTON) / 2.0) } else { pos2(0.0, line + PAD) };
    let stacked = !beside && row > width;
    let mut placed = Vec::with_capacity(buttons.len());
    for wide in buttons {
        let rect = Rect::from_min_size(at, vec2(if stacked { width } else { *wide }, BUTTON));
        placed.push(rect);
        at = if stacked { pos2(0.0, rect.bottom() + BUTTON_GAP) } else { pos2(rect.right() + BUTTON_GAP, at.y) };
    }
    let foot = placed.last().map_or(line, |rect| rect.bottom().max(line));
    Plan { height: foot, words: vec2(lead, line), buttons: placed }
}

/// A strip with words and buttons. Returns which button was pressed.
fn strip(ui: &mut Ui, kit: &Kit<'_>, words: LayoutJob, badge: Option<Color32>, acts: &[Act<'_>]) -> Option<usize> {
    let face = crate::type_face::semibold(Tokens::get().font_button);
    let sizes: Vec<f32> =
        acts.iter().map(|act| ui.painter().layout_no_wrap(act.label.to_string(), face.clone(), Color32::PLACEHOLDER).size().x + 28.0).collect();
    let lay = |room: f32| {
        let mut job = words.clone();
        job.wrap.max_width = room;
        ui.ctx().fonts_mut(|fonts| fonts.layout_job(job))
    };
    let width = (ui.available_width() - 2.0 * PAD).max(1.0);
    let lead = if badge.is_some() { BADGE + PAD } else { 0.0 };
    let Plan { height, words: spot, buttons } = plan(width, lead, WORDS, &sizes, |room| lay(room).size().y);
    let beside = buttons.first().is_some_and(|rect| rect.top() < spot.y);
    let room = if beside { buttons.first().map_or(width, |rect| rect.left() - PAD) - lead } else { width - lead };
    let galley = lay(room.max(1.0));
    let (outer, _) = ui.allocate_exact_size(vec2(width, height) + Vec2::splat(2.0 * PAD), Sense::hover());
    let origin = outer.min + Vec2::splat(PAD);
    let ground = if badge.is_some() { kit.ink(|p| p.status_warning_bg) } else { kit.ink(|p| p.surface_raised) };
    ui.painter().rect_filled(outer, RADIUS, ground);
    if let Some(ink) = badge {
        let circle = Rect::from_min_size(origin + vec2(0.0, (spot.y - BADGE) / 2.0), Vec2::splat(BADGE));
        ui.painter().rect_filled(circle, 10.0, ink.gamma_multiply(0.16));
        crate::icons::paint_ink(ui.painter(), circle.shrink(9.0), "status_recovery", ink);
    }
    let ink = kit.ink(|p| p.text_primary);
    ui.painter().galley(origin + vec2(lead, (spot.y - galley.size().y) / 2.0), galley, ink);
    let mut pressed = None;
    for (index, (act, rect)) in acts.iter().zip(buttons).enumerate() {
        let look = if index == 0 { Button::Primary } else { Button::Normal };
        let words = egui::RichText::new(act.label.as_ref()).font(face.clone());
        let response = crate::actions::button_at(ui, &act.id, rect.translate(origin.to_vec2()), words, look);
        torno_ui_registry::publish_handle(&act.id, response.rect.center());
        torno_ui_registry::publish_rect(&act.id, response.rect);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        if response.clicked() {
            pressed = Some(index);
        }
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strips_buttons_move_below_the_words_and_then_one_to_a_line_as_it_narrows() {
        let buttons = [90.0, 80.0];
        for (width, tops) in [(600.0, 1), (300.0, 1), (120.0, 2)] {
            let plan = plan(width, 50.0, WORDS, &buttons, |room| 2_000.0 / room);
            let whole = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, plan.height));
            assert!(plan.buttons.iter().all(|rect| whole.contains_rect(*rect)), "{width}: {:?}", plan.buttons);
            assert!(!plan.buttons[0].intersects(plan.buttons[1]));
            assert_eq!(plan.buttons[0].top() < plan.words.y, width == 600.0, "{width}: beside only with room");
            let lines = if plan.buttons[0].top() == plan.buttons[1].top() { 1 } else { 2 };
            assert_eq!(lines, tops, "{width}");
        }
    }
}
