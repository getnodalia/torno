// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the basic controls and forms of `torno-ui-kit` (buttons, footers,
//! checkboxes, chips, form rows, segmented values, sections, settings layout, text and report
//! widgets, suggestions and shortcuts) through its public API and the widget registry.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_controls.rs: the same tests against the new crate, under
// the name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;

include!("shared/spec_controls.rs");
