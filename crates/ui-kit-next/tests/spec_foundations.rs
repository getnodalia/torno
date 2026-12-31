// SPDX-License-Identifier: MIT OR Apache-2.0
//! Black-box tests of the foundations of `torno-ui-kit` (fonts, text, sizes, keyboard
//! bookkeeping, small painters, settings search and icons) through its public API.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Ported from crates/ui-kit/tests/spec_foundations.rs: the same tests against the new crate,
// under the name the old one has.
extern crate torno_ui_kit_next as torno_ui_kit;

include!("shared/spec_foundations.rs");
