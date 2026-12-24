// SPDX-License-Identifier: MIT OR Apache-2.0
//! The colours picked lately, newest first. The host persists them.

use egui::{Context, Id};

/// sRGB.
type Rgb = [u8; 3];

pub const MAX_RECENT_COLORS: usize = 12;

#[derive(Clone, Default)]
struct Recent {
    list: Vec<Rgb>,
    unsaved: bool,
}

fn id() -> Id {
    Id::unique("torno-kit/recent-colors")
}

pub fn recent_colors(ctx: &Context) -> Vec<Rgb> {
    ctx.data(|d| d.get_temp::<Recent>(id())).map(|r| r.list).unwrap_or_default()
}

/// Puts `rgb` first. If `replacing` is first now (a picker being dragged), it goes.
pub fn remember_color(ctx: &Context, rgb: Rgb, replacing: Option<Rgb>) {
    ctx.data_mut(|d| {
        let recent = d.get_temp_mut_or_default::<Recent>(id());
        if replacing.is_some() && recent.list.first() == replacing.as_ref() {
            recent.list.remove(0);
        }
        recent.list.retain(|c| *c != rgb);
        recent.list.insert(0, rgb);
        recent.list.truncate(MAX_RECENT_COLORS);
        recent.unsaved = true;
    });
}

/// Called by the host each frame: unsaved picks go into `saved`, else `saved` rules.
pub fn share(ctx: &Context, saved: &mut Vec<Rgb>) {
    saved.truncate(MAX_RECENT_COLORS);
    ctx.data_mut(|d| {
        let recent = d.get_temp_mut_or_default::<Recent>(id());
        if std::mem::take(&mut recent.unsaved) {
            saved.clone_from(&recent.list);
        } else {
            recent.list.clone_from(saved);
        }
    });
}
