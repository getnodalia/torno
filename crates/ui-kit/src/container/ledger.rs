//! What happened to the windows in the pass being drawn. egui tells it only in the next one, and
//! a panel being dragged or a key press has to be decided in this one.
use super::Container;
use egui::{Context, Event, Id, Key, LayerId, Modifiers, Rect};
use std::any::Any;

/// More windows than this in one pass is a mistake, and the list is given up.
const MOST: usize = 256;

/// The window, the frame and the pass.
type Pass = (egui::ViewportId, u64, u64);

fn pass(ctx: &Context) -> Pass {
    (ctx.viewport_id(), ctx.cumulative_frame_nr(), ctx.cumulative_pass_nr())
}

fn key(ctx: &Context, name: &str) -> Id {
    Id::unique(("container_pass", name, ctx.viewport_id()))
}

/// What was noted as `name` in this pass.
fn noted<T: Clone + Any + Send + Sync>(ctx: &Context, name: &str) -> Option<T> {
    let (key, now) = (key(ctx, name), pass(ctx));
    let (then, value) = ctx.data(|data| data.get_temp::<(Pass, T)>(key))?;
    (then == now).then_some(value)
}

fn note<T: Clone + Any + Send + Sync>(ctx: &Context, name: &str, value: T) {
    let (key, now) = (key(ctx, name), pass(ctx));
    ctx.data_mut(|data| data.insert_temp(key, (now, value)));
}

const WINDOWS: &str = "windows";
const RAISED: &str = "raised";
const MODAL: &str = "modal";
const ESCAPE: &str = "escape";

/// `None` once there were too many, or one without a size.
type Windows = Option<Vec<(Id, Rect)>>;
type Raised = Option<Vec<LayerId>>;

impl Container {
    /// Starts noting the windows of this pass. Without it none is.
    pub fn begin_host_windows(ctx: &Context) {
        note::<Windows>(ctx, WINDOWS, Some(Vec::new()));
    }

    /// Notes that the window `id` was drawn at `bounds`, or was not. Menus, dialogs and what is
    /// attached to the model are not windows here.
    pub fn record_host_window(ctx: &Context, id: Id, bounds: Option<Rect>) {
        let Some(Some(mut windows)) = noted::<Windows>(ctx, WINDOWS) else { return };
        let place = windows.iter().position(|(other, _)| *other == id);
        let sound = match (bounds, place) {
            (None, _) => {
                windows.retain(|(other, _)| *other != id);
                true
            }
            (Some(bounds), _) if !(bounds.is_positive() && bounds.is_finite()) => false,
            (Some(bounds), Some(place)) => {
                windows[place].1 = bounds;
                true
            }
            (Some(bounds), None) => {
                windows.push((id, bounds));
                windows.len() <= MOST
            }
        };
        note::<Windows>(ctx, WINDOWS, sound.then_some(windows));
    }

    /// Where the windows drawn so far are. `None` when that is not known.
    pub fn host_window_regions(ctx: &Context) -> Option<Vec<Rect>> {
        let windows = noted::<Windows>(ctx, WINDOWS).unwrap_or_else(|| Some(Vec::new()))?;
        Some(windows.into_iter().map(|(_, bounds)| bounds).collect())
    }

    /// Raises a window over the others. Those raised in one pass keep the order they had.
    pub fn bring_to_front(ctx: &Context, layer: LayerId) {
        let raised = noted::<Raised>(ctx, RAISED).unwrap_or_else(|| Some(Vec::new()));
        let raised = raised.and_then(|mut raised| {
            if !raised.contains(&layer) {
                raised.push(layer);
            }
            (raised.len() <= MOST).then_some(raised)
        });
        note(ctx, RAISED, raised);
        ctx.move_to_top(layer);
    }

    /// The windows raised in this pass. `None` when that is not known.
    pub fn current_layer_raises(ctx: &Context) -> Option<Vec<LayerId>> {
        noted::<Raised>(ctx, RAISED).unwrap_or_else(|| Some(Vec::new()))
    }

    /// Whether a dialog has the input: one egui knows of, or one shown in this very pass.
    pub fn modal_input_blocked(ctx: &Context) -> bool {
        noted::<()>(ctx, MODAL).is_some() || ctx.memory(|memory| memory.top_modal_layer().is_some())
    }

    /// Takes Escape for the panel being dragged, unless a dialog has the input. Whether there was
    /// one to take.
    pub fn reserve_host_escape(ctx: &Context) -> bool {
        if Self::modal_input_blocked(ctx) {
            return false;
        }
        let taken = ctx.input_mut(|input| {
            let press = input.events.iter().find(|event| is_escape(event)).cloned();
            if press.is_some() {
                input.consume_key(Modifiers::NONE, Key::Escape);
            }
            press
        });
        let found = taken.is_some();
        if found {
            note(ctx, ESCAPE, taken);
        }
        found
    }
}

fn is_escape(event: &Event) -> bool {
    let Event::Key { key: Key::Escape, pressed: true, modifiers, .. } = event else { return false };
    modifiers.matches_logically(Modifiers::NONE)
}

/// A dialog is about to be shown. It gets back an Escape that was taken before it was there.
pub(super) fn modal_opens(ctx: &Context) {
    note(ctx, MODAL, ());
    if let Some(Some(press)) = noted::<Option<Event>>(ctx, ESCAPE) {
        note::<Option<Event>>(ctx, ESCAPE, None);
        ctx.input_mut(|input| {
            if !input.key_pressed(Key::Escape) {
                input.events.push(press);
            }
        });
    }
}
