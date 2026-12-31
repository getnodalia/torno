// SPDX-License-Identifier: MIT OR Apache-2.0
//! Draws a [`Doc`] into pixels.

use std::cell::RefCell;

use tiny_skia::{BlendMode, Mask, MaskType, Pixmap, PixmapPaint, Transform};
use torno_theme::ColorVision;

use super::set::{MAX_ACCENTS, MAX_ROLES};
use super::svg::{CANVAS, Doc, Kind, Node, Paint};

/// The largest picture drawn.
const MAX_SIDE: u32 = 4096;
/// The most pixels of nested layers held at once.
const MAX_LAYER_PIXELS: u64 = 1 << 26;

/// A theme's own colours, per role and per accent (`active-1/2/3`; slot 0 is no accent).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Palette {
    pub roles: [Option<[u8; 3]>; MAX_ROLES],
    pub accents: [Option<[[u8; 3]; 3]>; MAX_ACCENTS + 1],
}

thread_local! {
    static THEME_PALETTE: RefCell<Option<(bool, Palette)>> = const { RefCell::new(None) };
}

/// Sets the palette of the theme (`dark` says which base it is for). True if it changed.
pub fn set_theme_palette(palette: Option<(bool, Palette)>) -> bool {
    THEME_PALETTE.with_borrow_mut(|current| {
        let changed = *current != palette;
        *current = palette;
        changed
    })
}

pub fn theme_palette_state() -> Option<(bool, Palette)> {
    THEME_PALETTE.with_borrow(|p| *p)
}

pub fn theme_palette(dark: bool) -> Option<Palette> {
    theme_palette_state().filter(|(base, _)| *base == dark).map(|(_, p)| p)
}

/// Everything that decides an icon's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Look {
    pub dark: bool,
    pub accent: Option<usize>,
    pub vision: ColorVision,
    pub palette: Option<Palette>,
}

impl Look {
    pub fn themed(dark: bool, accent: Option<usize>, vision: ColorVision) -> Self {
        Self { dark, accent, vision, palette: theme_palette(dark) }
    }
}

pub fn render(doc: &Doc, look: Look, px: u32) -> Option<Pixmap> {
    render_with(doc, px, &|role| doc.set.role_rgb(look, role))
}

/// As [`render`], with every `passive-N` face in the colour of `active-N`.
pub fn render_tinted(doc: &Doc, look: Look, px: u32) -> Option<Pixmap> {
    render_with(doc, px, &|role| {
        let name = doc.set.data().role_names.get(role).copied().unwrap_or("");
        let tinted = name.strip_prefix("passive-").and_then(|n| doc.set.role_index(&format!("active-{n}")));
        doc.set.role_rgb(look, tinted.unwrap_or(role))
    })
}

/// The picture with `colour` giving each role its colour.
pub(super) fn render_with(doc: &Doc, px: u32, colour: &dyn Fn(usize) -> [u8; 3]) -> Option<Pixmap> {
    if px == 0 || px > MAX_SIDE {
        return None;
    }
    let mut picture = Pixmap::new(px, px)?;
    let scale = px as f32 / CANVAS;
    let painter = Painter { doc, colour, px, transform: Transform::from_scale(scale, scale) };
    painter.nodes(&doc.nodes, &mut picture, None, 0)?;
    Some(picture)
}

struct Painter<'a> {
    doc: &'a Doc,
    colour: &'a dyn Fn(usize) -> [u8; 3],
    px: u32,
    transform: Transform,
}

impl Painter<'_> {
    fn nodes(&self, nodes: &[Node], target: &mut Pixmap, clip: Option<&Mask>, layers: u64) -> Option<()> {
        nodes.iter().try_for_each(|node| self.node(node, target, clip, layers))
    }

    /// `parent` narrowed to the union of the shapes of one clip path.
    fn clip(&self, index: usize, parent: Option<&Mask>) -> Option<Mask> {
        let mut mask = Mask::new(self.px, self.px)?;
        for (path, rule) in self.doc.clips.get(index)? {
            mask.fill_path(path, *rule, true, self.transform);
        }
        if let Some(parent) = parent {
            for (inner, outer) in mask.data_mut().iter_mut().zip(parent.data()) {
                *inner = ((u16::from(*inner) * u16::from(*outer)) / 255) as u8;
            }
        }
        Some(mask)
    }

    fn node(&self, node: &Node, target: &mut Pixmap, parent: Option<&Mask>, layers: u64) -> Option<()> {
        let narrowed = match node.clip {
            Some(index) => Some(self.clip(index, parent)?),
            None => None,
        };
        let clip = narrowed.as_ref().or(parent);
        // A layer is needed where parts must be joined before they are faded or masked.
        let parts = match &node.kind {
            Kind::Group(_) => 2,
            Kind::Shape { fill, stroke, .. } => usize::from(fill.is_some()) + usize::from(stroke.is_some()),
        };
        let layered = node.mask.is_some() || (node.opacity < 1.0 && parts > 1);
        if !layered {
            return self.content(node, target, clip, node.opacity, layers, false);
        }
        let layers = layers + 1;
        if (layers + 1) * u64::from(self.px) * u64::from(self.px) > MAX_LAYER_PIXELS {
            return None;
        }
        // A gap drawn on its own layer would have nothing to erase: paint it there and erase with
        // the layer.
        let erases = matches!(&node.kind, Kind::Shape { fill, stroke, .. }
            if fill.map(|f| f.0) == Some(Paint::Gap) || stroke.as_ref().map(|s| s.0) == Some(Paint::Gap));
        let mut layer = Pixmap::new(self.px, self.px)?;
        self.content(node, &mut layer, clip, 1.0, layers, erases)?;
        if let Some(index) = node.mask {
            let mut shade = Pixmap::new(self.px, self.px)?;
            self.nodes(self.doc.masks.get(index)?, &mut shade, None, layers)?;
            layer.apply_mask(&Mask::from_pixmap(shade.as_ref(), MaskType::Luminance));
        }
        let blend_mode = if erases { BlendMode::DestinationOut } else { BlendMode::SourceOver };
        let over = PixmapPaint { opacity: node.opacity, blend_mode, ..PixmapPaint::default() };
        target.draw_pixmap(0, 0, layer.as_ref(), &over, Transform::identity(), None);
        Some(())
    }

    fn paint(&self, paint: Paint, opacity: f32, plain: bool) -> tiny_skia::Paint<'static> {
        let ([r, g, b], blend) = match paint {
            Paint::Role(role) => ((self.colour)(role), BlendMode::SourceOver),
            Paint::Gap => ([0, 0, 0], if plain { BlendMode::SourceOver } else { BlendMode::DestinationOut }),
            Paint::White => ([255, 255, 255], BlendMode::SourceOver),
            Paint::Black => ([0, 0, 0], BlendMode::SourceOver),
        };
        let mut out = tiny_skia::Paint { blend_mode: blend, anti_alias: true, ..tiny_skia::Paint::default() };
        out.set_color_rgba8(r, g, b, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        out
    }

    fn content(&self, node: &Node, target: &mut Pixmap, clip: Option<&Mask>, opacity: f32, layers: u64, plain: bool) -> Option<()> {
        match &node.kind {
            Kind::Group(children) => self.nodes(children, target, clip, layers),
            Kind::Shape { path, fill, stroke } => {
                if let Some((paint, rule)) = fill {
                    target.fill_path(path, &self.paint(*paint, opacity, plain), *rule, self.transform, clip);
                }
                if let Some((paint, stroke)) = stroke {
                    target.stroke_path(path, &self.paint(*paint, opacity, plain), stroke, self.transform, clip);
                }
                Some(())
            }
        }
    }
}
