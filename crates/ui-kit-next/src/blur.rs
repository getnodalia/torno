// SPDX-License-Identifier: MIT OR Apache-2.0
//! A frosted backing behind translucent surfaces: what is already painted under a panel is
//! blurred on the GPU before the panel goes over it. Off (radius 0) it costs nothing: no texture
//! and no extra shape.

mod backing;
#[cfg(not(target_arch = "wasm32"))]
mod compositor;
#[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
mod fixture;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod gpu_tests;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod off;
mod quality;
mod report;
mod scene;

pub use backing::decorate;
#[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
pub use fixture::{FixturePolicy, fixture_budget, fixture_state};
#[cfg(not(target_arch = "wasm32"))]
pub use native::{Scope, State, enabled, panel_fill};
#[cfg(target_arch = "wasm32")]
pub use off::{Scope, State, enabled, panel_fill};
pub use quality::{Guard, Session, schedule, schedule_capped, validate_radius};
pub use report::{Capability, Counters, PaintedFrame};
pub use scene::viewport;
