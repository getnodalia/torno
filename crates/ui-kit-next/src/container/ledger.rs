// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a host that draws native content under the UI needs to know: the regions windows cover,
//! the layers raised, whether a modal is up and who owns Escape.

use egui::{Context, Event, Id, Key, LayerId, Modifiers, Rect};

use super::Container;

/// The most windows recorded in a pass.
const MAX_WINDOWS: usize = 256;

#[derive(Clone, Default)]
struct Windows {
    pass: u64,
    active: bool,
    regions: Vec<(Id, Option<Rect>)>,
    overflow: bool,
}

#[derive(Clone, Default)]
struct Raises {
    pass: u64,
    layers: Vec<LayerId>,
    overflow: bool,
}

#[derive(Clone)]
struct ReservedEscape {
    pass: u64,
    event: Event,
}

fn key(ctx: &Context, what: &str) -> Id {
    Id::unique("torno-kit/ledger").with((ctx.viewport_id(), what))
}

/// Records that a modal of the kit is up this pass, and gives a reserved Escape back to it.
pub(super) fn modal_opened(ctx: &Context) {
    // The keys are made before the locks: making one asks the context for the viewport.
    let (pass, modal, escape) = (ctx.cumulative_pass_nr(), key(ctx, "modal"), key(ctx, "escape"));
    ctx.data_mut(|d| d.insert_temp(modal, pass));
    let reserved: Option<ReservedEscape> = ctx.data(|d| d.get_temp(escape));
    if let Some(reserved) = reserved
        && reserved.pass == pass
    {
        ctx.data_mut(|d| d.remove::<ReservedEscape>(escape));
        ctx.input_mut(|i| i.events.push(reserved.event));
    }
}

impl Container {
    /// Starts the window ledger of a pass.
    pub fn begin_host_windows(ctx: &Context) {
        let (at, pass) = (key(ctx, "windows"), ctx.cumulative_pass_nr());
        ctx.data_mut(|d| d.insert_temp(at, Windows { pass, active: true, ..Windows::default() }));
    }

    /// Records a window's region; `None` for one whose region is unknown.
    pub fn record_host_window(ctx: &Context, id: Id, bounds: Option<Rect>) {
        let (at, pass) = (key(ctx, "windows"), ctx.cumulative_pass_nr());
        ctx.data_mut(|d| {
            let Some(mut windows) = d.get_temp::<Windows>(at) else {
                return;
            };
            if !windows.active || windows.pass != pass {
                return;
            }
            if let Some(rect) = bounds
                && (!rect.is_finite() || !rect.is_positive())
            {
                windows.overflow = true;
            }
            if let Some(idx) = windows.regions.iter().position(|(existing_id, _)| *existing_id == id) {
                if bounds.is_some() {
                    if let Some(entry) = windows.regions.get_mut(idx) {
                        entry.1 = bounds;
                    }
                } else {
                    windows.regions.remove(idx);
                }
            } else if windows.regions.len() >= MAX_WINDOWS {
                windows.overflow = true;
            } else {
                windows.regions.push((id, bounds));
            }
            d.insert_temp(at, windows);
        });
    }

    /// The regions recorded this pass, or `None` when any of them is unknown or unusable: the
    /// host must then assume the whole window.
    pub fn host_window_regions(ctx: &Context) -> Option<Vec<Rect>> {
        let (at, pass) = (key(ctx, "windows"), ctx.cumulative_pass_nr());
        let Some(windows) = ctx.data(|d| d.get_temp::<Windows>(at)) else {
            return Some(Vec::new());
        };
        if !windows.active || windows.pass != pass {
            return Some(Vec::new());
        }
        if windows.overflow {
            return None;
        }
        windows.regions.iter().map(|(_, rect)| rect.filter(|r| r.is_finite() && r.is_positive())).collect()
    }

    /// Raises `layer` above the others of its order.
    pub fn bring_to_front(ctx: &Context, layer: LayerId) {
        ctx.move_to_top(layer);
        let (at, pass) = (key(ctx, "raises"), ctx.cumulative_pass_nr());
        ctx.data_mut(|d| {
            let raises = d.get_temp_mut_or_default::<Raises>(at);
            if raises.pass != pass {
                *raises = Raises { pass, ..Raises::default() };
            }
            if !raises.layers.contains(&layer) {
                if raises.layers.len() >= MAX_WINDOWS {
                    raises.overflow = true;
                } else {
                    raises.layers.push(layer);
                }
            }
        });
    }

    /// The layers raised this pass; `None` when there were too many to keep.
    pub fn current_layer_raises(ctx: &Context) -> Option<Vec<LayerId>> {
        let (at, pass) = (key(ctx, "raises"), ctx.cumulative_pass_nr());
        let raises: Raises = ctx.data(|d| d.get_temp(at)).unwrap_or_default();
        if raises.pass != pass {
            return Some(Vec::new());
        }
        (!raises.overflow).then_some(raises.layers)
    }

    /// Whether a modal is up.
    pub fn modal_input_blocked(ctx: &Context) -> bool {
        let at = key(ctx, "modal");
        let shown: Option<u64> = ctx.data(|d| d.get_temp(at));
        shown == Some(ctx.cumulative_pass_nr()) || ctx.memory(|m| m.top_modal_layer().is_some())
    }

    /// Takes a plain Escape for the host and says whether it did. Not while a modal is up; a
    /// modal that opens later in the same pass gets it back verbatim.
    pub fn reserve_host_escape(ctx: &Context) -> bool {
        if Self::modal_input_blocked(ctx) {
            return false;
        }
        let taken = ctx.input_mut(|i| {
            let pos = i.events.iter().position(
                |event| matches!(event, Event::Key { key: Key::Escape, pressed: true, modifiers, .. } if modifiers.matches_exact(Modifiers::NONE)),
            );
            pos.map(|idx| i.events.remove(idx))
        });
        if let Some(event) = taken {
            let (at, pass) = (key(ctx, "escape"), ctx.cumulative_pass_nr());
            ctx.data_mut(|d| d.insert_temp(at, ReservedEscape { pass, event }));
            true
        } else {
            false
        }
    }
}
