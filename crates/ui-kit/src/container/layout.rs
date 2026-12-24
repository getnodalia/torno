//! What the workspace tells every surface: its layout, and whether input is held back.
use egui::{Context, CornerRadius, Id, LayerId, Rect};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use torno_theme::Tokens;

/// The room between floating cards, and around them.
pub const SHELL_GAP: f32 = 7.0;

#[derive(Clone, Copy, Debug)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// The edges of a surface that touch the window or another surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl DockEdges {
    pub const ALL: Self = Self { left: true, right: true, top: true, bottom: true };

    /// The edges of `rect` that are at those of `bounds`.
    pub(super) fn reached(rect: Rect, bounds: Rect) -> Self {
        Self {
            left: rect.left() <= bounds.left(),
            right: rect.right() >= bounds.right(),
            top: rect.top() <= bounds.top(),
            bottom: rect.bottom() >= bounds.bottom(),
        }
    }

    /// These and `more`.
    pub(super) fn and(self, more: Self) -> Self {
        Self { left: self.left || more.left, right: self.right || more.right, top: self.top || more.top, bottom: self.bottom || more.bottom }
    }

    /// Round where neither edge of a corner touches anything.
    pub(super) fn rounding(self) -> CornerRadius {
        let corner = |a: bool, b: bool| if a || b { 0 } else { Tokens::get().radius_lg };
        CornerRadius {
            nw: corner(self.left, self.top),
            ne: corner(self.right, self.top),
            sw: corner(self.left, self.bottom),
            se: corner(self.right, self.bottom),
        }
    }
}

/// Whether the panels are cards over the model or are docked around it. Saved with the
/// preferences, where the docked layout has had two names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    #[default]
    Floating,
    #[serde(rename = "compact", alias = "docked")]
    Docked,
}

impl LayoutMode {
    fn key() -> Id {
        Id::unique("workspace_layout_mode")
    }

    /// Makes it the layout of everything shown in `ctx`.
    pub fn publish(self, ctx: &Context) {
        ctx.data_mut(|data| data.insert_temp(Self::key(), self));
    }

    pub fn current(ctx: &Context) -> Self {
        ctx.data(|data| data.get_temp(Self::key())).unwrap_or_default()
    }
}

thread_local! {
    static CANVAS: RefCell<HashSet<Id>> = RefCell::default();
    static BLOCKED: Cell<bool> = const { Cell::new(false) };
}

/// Holds the input of the design back, or lets it go: while a file is being chosen, say.
/// No surface takes any meanwhile but [`Surface::InputShield`](super::Surface::InputShield).
pub fn set_input_blocked(blocked: bool) {
    BLOCKED.set(blocked);
}

pub fn input_blocked() -> bool {
    BLOCKED.get()
}

pub(super) fn remember_canvas(id: Id) {
    CANVAS.with_borrow_mut(|areas| areas.insert(id));
}

/// Whether `layer` is something attached to the model. It has nothing to scroll, so the wheel
/// over it goes on moving the view.
pub fn is_canvas(layer: LayerId) -> bool {
    CANVAS.with_borrow(|areas| areas.contains(&layer.id))
}
