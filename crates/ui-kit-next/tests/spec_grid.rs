// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box benchmark of the data grid of `torno-ui-kit` through its public API, and the one
//! property it rests on: only the rows in view are built.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_grid.rs: the same tests against the new crate, under the
// name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;

include!("shared/spec_grid.rs");
