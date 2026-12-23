//! What a button looks like: its fill, its ink and, only for the keyboard focus, its ring.
//!
//! An NDL button is a surface a shade off the card it stands on. It never has an outline at rest.
use egui::{Button, Color32, Key, Response, Stroke, Ui, WidgetText};
use torno_theme::{Tokens, contrast_ratio};

/// How far a resting button stands off its card, towards the ink.
const LIFT: f32 = 0.16;
/// The shade of a coloured button under the pointer, and while it is pressed.
const HOVER_SHADE: f32 = 0.12;
const PRESS_SHADE: f32 = 0.24;
/// The least contrast of a label on its button.
const READABLE: f64 = 4.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tone {
    Normal,
    /// The action the card is for.
    Primary,
    /// The action that destroys something, when it is the one the card is for.
    Danger,
    /// The same beside other actions: only its words are red.
    DangerQuiet,
    /// The choice in force among several.
    Selected,
    /// Words alone.
    Bare,
}

/// What the pointer and the keyboard are doing to a button.
#[derive(Clone, Copy, Default)]
struct Touch {
    hovered: bool,
    focused: bool,
    pressed: bool,
}

impl Touch {
    fn of(ui: &Ui, response: Option<&Response>) -> Self {
        let Some(response) = response.filter(|_| ui.is_enabled()) else { return Self::default() };
        let focused = response.has_focus();
        let by_pointer = response.is_pointer_button_down_on() && response.contains_pointer();
        let by_key = focused && ui.input(|input| input.key_down(Key::Space) || input.key_down(Key::Enter));
        Self { hovered: response.hovered(), focused, pressed: by_pointer || by_key }
    }
}

pub(super) struct Look {
    pub fill: Color32,
    pub ink: Color32,
    pub stroke: Stroke,
}

/// The fill and ink of a chosen button.
pub(super) fn selected(t: &Tokens) -> (Color32, Color32) {
    (t.selected_bg, t.selected_ink)
}

/// The look of a button of `tone` in the state `response` is in.
pub(super) fn look(ui: &Ui, response: Option<&Response>, tone: Tone) -> Look {
    let t = Tokens::get();
    let touch = Touch::of(ui, response);
    // A theme with bevelled controls tells them apart by their relief instead of their colour.
    let bevelled_choice = t.borders.bevel.is_some() && matches!(tone, Tone::Primary | Tone::Selected);
    let tone = if bevelled_choice { Tone::Normal } else { tone };
    let resting = ui.is_enabled() && !touch.hovered && !touch.pressed;
    let (fill, ink) = match tone {
        Tone::Primary => coloured(&t, touch, t.form_primary_fill, t.on_accent),
        Tone::Danger => coloured(&t, touch, t.form_error, t.on_accent),
        Tone::Selected => {
            let (fill, ink) = selected(&t);
            coloured(&t, touch, fill, ink)
        }
        Tone::Bare => plain(&t, touch, t.form_ink),
        Tone::Normal | Tone::DangerQuiet => {
            let danger = tone == Tone::DangerQuiet;
            let (fill, ink) = plain(&t, touch, if danger { t.form_error } else { t.form_ink });
            let fill = if resting && !bevelled_choice { fill.lerp_to_gamma(t.form_ink, LIFT) } else { fill };
            (if danger { fill.lerp_to_gamma(t.form_error, 0.18) } else { fill }, ink)
        }
    };
    let ink = if !ui.is_enabled() {
        t.form_dim
    } else if tone == Tone::Bare && (touch.hovered || touch.pressed || touch.focused) {
        t.form_primary.lerp_to_gamma(t.form_ink, if touch.pressed { PRESS_SHADE } else { 0.0 })
    } else {
        readable(&t, ink, fill)
    };
    let stroke = if touch.focused { t.control_border_stroke(t.form_primary) } else { Stroke::NONE };
    Look { fill, ink, stroke }
}

/// A button with a colour of its own keeps it, a shade deeper as it is touched.
fn coloured(t: &Tokens, touch: Touch, fill: Color32, ink: Color32) -> (Color32, Color32) {
    let shade = match touch {
        Touch { pressed: true, .. } => PRESS_SHADE,
        Touch { hovered: true, .. } => HOVER_SHADE,
        _ => 0.0,
    };
    (fill.lerp_to_gamma(t.form_ink, shade), ink)
}

/// A plain button takes the theme's hover and selection colours. Some themes use one colour for
/// two of them, which would leave the button dead under the pointer: those get a shade instead.
fn plain(t: &Tokens, touch: Touch, ink: Color32) -> (Color32, Color32) {
    let (rest, over) = (t.control_fill, t.hover);
    if touch.pressed {
        let (fill, ink) = selected(t);
        let same = fill == over || fill == rest;
        (if same { fill.lerp_to_gamma(t.form_ink, PRESS_SHADE) } else { fill }, ink)
    } else if touch.hovered {
        (if over == rest { over.lerp_to_gamma(t.form_ink, HOVER_SHADE) } else { over }, ink)
    } else {
        (rest, ink)
    }
}

/// `ink` if it reads on `fill`, or the clearest of the theme's inks: a theme's accent can be too
/// light for its own label.
fn readable(t: &Tokens, ink: Color32, fill: Color32) -> Color32 {
    if contrast_ratio(ink, fill) >= READABLE {
        return ink;
    }
    let mut best = ink;
    for other in [t.form_ink, t.on_accent, t.tab_on_fill_dark] {
        if contrast_ratio(other, fill) > contrast_ratio(best, fill) {
            best = other;
        }
    }
    best
}

/// An egui button of this tone.
pub(super) fn widget(ui: &Ui, label: WidgetText, tone: Tone) -> Button<'static> {
    // egui looks its button up the same way: where it was last frame, against this frame's
    // pointer. Asking first adds neither a widget nor an id.
    let last = ui.ctx().read_response(ui.next_auto_id());
    let mut look = look(ui, last.as_ref(), tone);
    if Tokens::get().borders.bevel.is_none() && tone != Tone::Selected {
        // egui's padding counts on the width of the state's outline: another one here would
        // make the button grow and its row wrap.
        let state = last.as_ref().map(Response::widget_state).unwrap_or_default();
        look.stroke.width = ui.visuals().widgets.state(state).bg_stroke.width;
    }
    Button::new(label.color(look.ink)).fill(look.fill).stroke(look.stroke)
}
