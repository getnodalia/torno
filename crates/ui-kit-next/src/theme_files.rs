// SPDX-License-Identifier: MIT OR Apache-2.0
//! Portable JSON theme files: schema, validation, option overlays, built-in catalog, export, and live file watching.

mod catalog;
mod color_codec;
mod eval;
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
mod parser;
mod schema;
mod slots;
mod watch;
mod writer;

/// Required `format` header for theme documents.
pub const FORMAT: &str = "solidcraft-theme/1";
/// Highest `requires` level understood by this build.
pub const REQUIREMENTS_LEVEL: u64 = 2;
/// Reserved option identifiers with application-owned semantics.
pub const STANDARD_OPTIONS: [&str; 4] = ["opacity", "blur", "tab_colours", "tab_fade_ms"];

/// Maximum raw theme document size in bytes (256 KiB).
pub const MAX_BYTES: usize = 256 * 1024;
/// Maximum number of entries allowed in a single `colors` table.
pub const MAX_COLORS: usize = 512;
/// Maximum number of user-installed custom themes retained in memory.
pub const MAX_CUSTOM: usize = 64;
/// Maximum number of options declared by one theme.
pub const MAX_OPTIONS: usize = 16;
/// Maximum number of conditional overlays declared by one theme.
pub const MAX_OVERLAYS: usize = 32;

/// Minimum interval (in seconds) between automatic filesystem checks while following a theme file.
pub const FOLLOW_INTERVAL: f64 = 1.0;
/// Maximum accepted length (in bytes) of a watched theme path.
pub const MAX_FOLLOW_PATH: usize = 4096;

/// Retired Gruvbox theme IDs mapped to `(family_id, contrast_choice_id)`.
pub const GRUVBOX_ALIASES: [(&str, &str, &str); 4] = [
    ("gruvbox-dark-hard", "gruvbox-dark", "hard"),
    ("gruvbox-dark-soft", "gruvbox-dark", "soft"),
    ("gruvbox-light-hard", "gruvbox-light", "hard"),
    ("gruvbox-light-soft", "gruvbox-light", "soft"),
];

pub use catalog::{add, builtin, find, install_builtin, legacy_gruvbox, read_builtin, slug};
pub use color_codec::{colors_of, parse_color};
pub use eval::{effective_values, ordered_options, resolve, resolve_base, resolve_for_tab, resolve_icon_palette, resolve_with};
pub use parser::{from_value, parse, parse_borders, parse_icon_palette};
pub use schema::{
    Base, ChoiceValue, Condition, OptionDef, OptionEffect, OptionKind, OptionNotice, OptionNoticeKind, OptionText, OptionValue, Overlay, ThemeFile,
    ThemeLayer,
};
pub use slots::{color_key, keys, slot};
pub use watch::{Follow, FollowChange, follow_path};
pub use writer::{export, export_file, export_icon_palette};
