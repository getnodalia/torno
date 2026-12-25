// SPDX-License-Identifier: MIT OR Apache-2.0
//! What picture a control shows.

use egui::{Painter, Rect, TextureId, pos2};
use torno_theme::Tokens;

use crate::icons;

#[derive(Clone, Copy)]
pub enum Icon<'a> {
    /// A named icon of the installed set.
    Kit(&'a str),
    Texture(TextureId),
    /// Painted by the caller: painter, rect, opacity.
    Paint(&'a dyn Fn(&Painter, Rect, f32)),
}

impl<'a, S: AsRef<str> + ?Sized> From<&'a S> for Icon<'a> {
    fn from(name: &'a S) -> Self {
        Self::Kit(name.as_ref())
    }
}

impl Icon<'_> {
    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Kit(name) if name.is_empty())
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, opacity: f32) {
        match self {
            Self::Kit(name) => icons::paint_icon(painter, rect, name, opacity),
            Self::Texture(texture) => paint_texture(painter, rect, *texture, opacity),
            Self::Paint(draw) => draw(painter, rect, opacity),
        }
    }

    /// Without the accent treatment of kit icons.
    pub fn paint_plain(&self, painter: &Painter, rect: Rect, opacity: f32) {
        match self {
            Self::Kit(name) => icons::paint_accented(painter, rect, name, None, opacity),
            _ => self.paint(painter, rect, opacity),
        }
    }
}

fn paint_texture(painter: &Painter, rect: Rect, texture: TextureId, opacity: f32) {
    let tint = Tokens::get().file_image_tint.gamma_multiply(opacity.clamp(0.0, 1.0));
    painter.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
}
