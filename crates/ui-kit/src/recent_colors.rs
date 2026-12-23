//! The last colours picked, which every colour picker of the app offers.
use egui::{Context, Id};

/// How many are kept.
pub const MAX_RECENT_COLORS: usize = 12;

type Rgb = [u8; 3];

/// The list the pickers share, newest first.
#[derive(Clone, Default)]
struct Recent {
    colors: Vec<Rgb>,
    /// It has picks the settings don't.
    unsaved: bool,
}

fn key() -> Id {
    Id::unique("torno_recent_colors")
}

/// The list, newest first.
pub fn recent_colors(ctx: &Context) -> Vec<Rgb> {
    ctx.data(|data| data.get_temp::<Recent>(key())).unwrap_or_default().colors
}

/// Adds a pick. `replacing` is the pick before it in the same popover, which it takes the place
/// of, so that trying colours leaves one and not all of them.
pub fn remember_color(ctx: &Context, rgb: Rgb, replacing: Option<Rgb>) {
    ctx.data_mut(|data| {
        let recent = data.get_temp_mut_or_default::<Recent>(key());
        let tried = replacing.is_some() && recent.colors.first().copied() == replacing;
        let older = recent.colors.iter().copied().skip(usize::from(tried)).filter(|color| *color != rgb);
        recent.colors = std::iter::once(rgb).chain(older).take(MAX_RECENT_COLORS).collect();
        recent.unsaved = true;
    });
}

/// Keeps the list and the one in the settings the same, once a frame. New picks go to the
/// settings; otherwise the settings rule, as when they are loaded or reset.
pub fn share(ctx: &Context, saved: &mut Vec<Rgb>) {
    saved.truncate(MAX_RECENT_COLORS);
    ctx.data_mut(|data| {
        let recent = data.get_temp_mut_or_default::<Recent>(key());
        if std::mem::take(&mut recent.unsaved) {
            saved.clone_from(&recent.colors);
        } else if recent.colors != *saved {
            recent.colors.clone_from(saved);
        }
    });
}
