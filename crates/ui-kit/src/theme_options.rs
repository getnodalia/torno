//! What the options of a theme file do. A file can ask for any of them; those that every app
//! knows by name are the [`PROVIDERS`], and the rest only group others.
use crate::theme_files::{MAX_OPTIONS, OptionDef, OptionValue, ThemeFile, ordered_options};
use std::collections::BTreeMap;
use torno_theme::Tokens;

const BLUR: &str = "blur";
const OPACITY: &str = "opacity";
const TAB_COLOURS: &str = "tab_colours";
const TAB_FADE: &str = "tab_fade_ms";

/// The most a panel is blurred, in points.
const MOST_BLUR: f32 = 60.0;
/// The most a tab takes to change its colour, in milliseconds.
const MOST_FADE: f32 = 600.0;

/// The most options one can be under, with itself and one the file does not define.
const DEEPEST: usize = MAX_OPTIONS + 1;

/// The values chosen for the options of a file, by their ids.
type Values = BTreeMap<String, OptionValue>;

/// Whether an option can be used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    /// The computer cannot do it. The key of the text that tells why.
    Unavailable(&'static str),
    /// This app does nothing with it.
    Unsupported,
}

/// An option every app knows by name.
pub struct Provider {
    pub id: &'static str,
    pub availability: fn() -> Availability,
    /// Changes the colours of the theme.
    pub apply: fn(&mut Tokens, &OptionValue),
}

impl Provider {
    /// One that is always there.
    const fn new(id: &'static str, apply: fn(&mut Tokens, &OptionValue)) -> Self {
        Self { id, availability: || Availability::Available, apply }
    }
}

/// The options Torno does something with. Those that change no colour are read when they are
/// used, by [`blur_radius`] and [`tab_settings`].
pub const PROVIDERS: &[Provider] =
    &[Provider::new(BLUR, |_, _| ()), Provider::new(OPACITY, set_opacity), Provider::new(TAB_COLOURS, |_, _| ()), Provider::new(TAB_FADE, |_, _| ())];

fn set_opacity(tokens: &mut Tokens, value: &OptionValue) {
    if let OptionValue::Num(percent) = value {
        tokens.apply_panel_opacity(*percent);
    }
}

/// Whether `id` means the same in every app.
pub fn standard(id: &str) -> bool {
    [BLUR, OPACITY, TAB_COLOURS, TAB_FADE].contains(&id)
}

pub fn provider<'a>(id: &str, providers: &'a [Provider]) -> Option<&'a Provider> {
    providers.iter().find(|provider| provider.id == id)
}

/// The option `id` and those it is under, from the inside out. One not in the file is an id with
/// no definition, and ends it. A file with a circle in it is followed for as many steps as it can
/// have options.
fn line<'a>(options: &'a [OptionDef], id: &'a str) -> impl Iterator<Item = (&'a str, Option<&'a OptionDef>)> {
    let find = move |id: &'a str| (id, options.iter().find(|option| option.id == id));
    std::iter::successors(Some(find(id)), move |(_, option)| option.and_then(|option| option.parent.as_deref()).map(find)).take(DEEPEST + 1)
}

/// Whether the options `id` is under go round in a circle, so that none of them can be on.
fn circular(options: &[OptionDef], id: &str) -> bool {
    line(options, id).count() > DEEPEST
}

/// Whether an option can be used, and if not, the first reason up its line. That of the blur is
/// known by the window it is drawn in.
pub fn availability(file: &ThemeFile, id: &str, providers: &[Provider], blur: Availability) -> Availability {
    let of = |id: &str| match provider(id, providers) {
        Some(provider) => match (provider.availability)() {
            Availability::Available if id == BLUR => blur,
            state => state,
        },
        None if standard(id) => Availability::Unsupported,
        None => Availability::Available,
    };
    if circular(&file.options, id) {
        return Availability::Unsupported;
    }
    line(&file.options, id).map(|(id, _)| of(id)).find(|state| *state != Availability::Available).unwrap_or(Availability::Available)
}

/// The options to show, in order. One under another that does nothing is left out with it.
pub fn offered<'a>(file: &'a ThemeFile, providers: &[Provider]) -> Vec<&'a OptionDef> {
    let works = |id: &str| !standard(id) || provider(id, providers).is_some();
    let mut options = ordered_options(file);
    options.retain(|option| !circular(&file.options, &option.id) && line(&file.options, &option.id).all(|(id, _)| works(id)));
    options
}

/// Whether every option `option` is under is on.
fn active(file: &ThemeFile, option: &OptionDef, values: &Values) -> bool {
    line(&file.options, &option.id).skip(1).all(|(id, _)| values.get(id) == Some(&OptionValue::Bool(true)))
}

/// The value of the option `id`, if the file offers it.
fn value<'a>(file: &ThemeFile, id: &str, values: &'a Values) -> Option<&'a OptionValue> {
    values.get(id).filter(|_| offered(file, PROVIDERS).iter().any(|option| option.id == id))
}

/// Whether the file has the option of the blur, on or off.
pub fn declares_blur(file: &ThemeFile) -> bool {
    !file.needs_newer() && file.options.iter().any(|option| option.id == BLUR)
}

/// How much to blur what is behind the panels, in points. None if it is off or cannot be done.
pub fn blur_radius(file: &ThemeFile, values: &Values, blur: Availability) -> f32 {
    let on = offered(file, PROVIDERS).into_iter().find(|option| option.id == BLUR).is_some_and(|option| active(file, option, values))
        && availability(file, BLUR, PROVIDERS, blur) == Availability::Available;
    match values.get(BLUR) {
        Some(OptionValue::Num(radius)) if on && (0.0..=MOST_BLUR).contains(radius) => *radius,
        _ => 0.0,
    }
}

/// Whether the tabs have the colour of their workspace, and the milliseconds they take to change it.
pub fn tab_settings(file: &ThemeFile, values: &Values) -> (bool, f32) {
    let on = value(file, TAB_COLOURS, values) == Some(&OptionValue::Bool(true));
    let fade = match value(file, TAB_FADE, values) {
        Some(OptionValue::Num(time)) if on && time.is_finite() => time.clamp(0.0, MOST_FADE),
        _ => 0.0,
    };
    (on, fade)
}

/// Changes the colours of the theme as its options say.
pub fn apply(file: &ThemeFile, values: &Values, tokens: &mut Tokens) {
    let usable = |id: &str| provider(id, PROVIDERS).is_none_or(|provider| (provider.availability)() == Availability::Available);
    for option in offered(file, PROVIDERS) {
        let on = active(file, option, values) && line(&file.options, &option.id).all(|(id, _)| usable(id));
        if let (true, Some(provider), Some(value)) = (on, provider(&option.id, PROVIDERS), values.get(&option.id)) {
            (provider.apply)(tokens, value);
        }
    }
}
