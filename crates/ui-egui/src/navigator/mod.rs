// SPDX-License-Identifier: MIT OR Apache-2.0
//! The navigator and its bars: the Browser tree, the history bar, the navigation bar and the
//! navigation settings, drawn from [`crate::ink::Ink`].

pub mod browser;
pub mod history_bar;
pub mod nav_bar;
pub mod nav_bar_layout;
pub mod navigation_bar;

mod history;
mod history_group;
mod navigation;
mod navigation_menu;
mod navigation_settings;
mod tree;

pub use history::*;
pub use history_group::*;
pub use navigation::*;
pub use navigation_menu::*;
pub use navigation_settings::*;
pub use tree::*;

#[cfg(test)]
mod gallery_tests;
