//! Blur behind translucent panels, over the 3D view.
//!
//! Off by default, and free while it is off: no texture is made and no shape is added. When a
//! theme asks for a radius, each translucent panel puts a *backing* before its own shapes. The
//! compositor paints the frame up to a backing, filters what it has so far and draws the result
//! under the panel.
//!
//! [`quality`] turns a radius into passes and lowers them when frames run late, [`report`] is
//! what the effect tells the rest of the app, and `native` does the drawing. A browser has no
//! compositor to hook into: `off` answers the same calls and draws the panels as they are.

mod quality;
mod report;

pub use quality::{Guard, Session, schedule, schedule_capped, validate_radius};
pub use report::{Capability, Counters, PaintedFrame};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod off;
#[cfg(target_arch = "wasm32")]
pub use off::*;
