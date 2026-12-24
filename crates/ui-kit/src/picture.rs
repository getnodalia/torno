//! What a host may hand a control as its picture.
use egui::{Painter, Rect, TextureId, pos2};
use torno_theme::Tokens;

/// The whole of a texture, corner to corner.
const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

/// A picture for a row or a button.
#[derive(Clone, Copy)]
pub enum Icon<'a> {
    /// One of the icons this crate draws, by name. The empty name draws nothing.
    Kit(&'a str),
    /// An image the host uploaded, such as its app icon.
    Texture(TextureId),
    /// The host draws it, into the rectangle and at the opacity it is called with.
    Paint(&'a dyn Fn(&Painter, Rect, f32)),
}

impl<'a, S: AsRef<str> + ?Sized> From<&'a S> for Icon<'a> {
    fn from(name: &'a S) -> Self {
        Self::Kit(name.as_ref())
    }
}

impl Icon<'_> {
    /// Nothing would be drawn, so a row can close the gap.
    pub fn is_blank(&self) -> bool {
        matches!(self, Self::Kit(name) if name.is_empty())
    }

    /// Draws it with a named icon's accent parts in the accent.
    pub fn paint(&self, painter: &Painter, rect: Rect, opacity: f32) {
        self.draw(painter, rect, opacity, true);
    }

    /// Draws it with a named icon in its resting colours.
    pub fn paint_plain(&self, painter: &Painter, rect: Rect, opacity: f32) {
        self.draw(painter, rect, opacity, false);
    }

    fn draw(&self, painter: &Painter, rect: Rect, opacity: f32, accented: bool) {
        match *self {
            Self::Kit(name) if accented => crate::icons::paint_accented(painter, rect, name, None, opacity),
            Self::Kit(name) => crate::icons::paint_icon(painter, rect, name, opacity),
            Self::Texture(id) => {
                let tint = Tokens::get().file_image_tint.gamma_multiply(opacity);
                painter.image(id, rect, WHOLE, tint);
            }
            Self::Paint(draw) => draw(painter, rect, opacity),
        }
    }
}
