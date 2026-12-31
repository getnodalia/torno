// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where surfaces sit: the floating or docked layout, edges that touch, blocked input and the
//! layers that belong to a view.

use std::cell::{Cell, RefCell};

use egui::{Context, Id, LayerId};
use serde::{Deserialize, Serialize};

/// The space around a floating surface.
pub const SHELL_GAP: f32 = 7.0;

/// The most canvas layers remembered per thread.
const MAX_CANVAS_LAYERS: usize = 1024;

/// How the panels of the window are laid out. Saved in preferences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    /// Panels float over the view as islands.
    #[default]
    Floating,
    /// Panels are attached to the window edges.
    #[serde(rename = "compact", alias = "docked")]
    Docked,
}

impl LayoutMode {
    fn key() -> Id {
        Id::unique("torno-kit/layout")
    }

    /// Makes this the layout new containers take.
    pub fn publish(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Self::key(), self));
    }

    /// The layout last published, else floating.
    pub fn current(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp(Self::key())).unwrap_or_default()
    }
}

/// The window edge a side panel hangs from.
#[derive(Clone, Copy, Debug)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Which sides of a docked surface touch something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DockEdges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl DockEdges {
    pub const ALL: Self = Self { left: true, right: true, top: true, bottom: true };
}

thread_local! {
    static BLOCKED: Cell<bool> = const { Cell::new(false) };
    static CANVASES: RefCell<Vec<LayerId>> = const { RefCell::new(Vec::new()) };
}

/// A host sets this while a native dialog or a job owns input. Per thread.
pub fn set_input_blocked(blocked: bool) {
    BLOCKED.with(|b| b.set(blocked));
}

pub fn input_blocked() -> bool {
    BLOCKED.with(Cell::get)
}

pub(super) fn remember_canvas(layer: LayerId) {
    CANVASES.with(|list| {
        let mut list = list.borrow_mut();
        if !list.contains(&layer) {
            if list.len() >= MAX_CANVAS_LAYERS {
                list.remove(0);
            }
            list.push(layer);
        }
    });
}

/// Whether `layer` was made by a canvas area: the wheel over it goes to the view. The layer's
/// id decides, so an area its owner moves to another order still counts.
pub fn is_canvas(layer: LayerId) -> bool {
    CANVASES.with(|list| list.borrow().iter().any(|l| l.id == layer.id))
}
