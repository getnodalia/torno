// SPDX-License-Identifier: MIT OR Apache-2.0
//! Actions on a selected thing.
//!
//! Provisional: the panels package (WP5) owns this type and the stage bar around it.

pub struct StageAction<'a> {
    pub icon: Option<&'a str>,
    pub label: &'a str,
    pub enabled: bool,
    pub primary: bool,
    pub reason: Option<&'a str>,
}
