//! Themes as files. A theme is a JSON file that starts from one of the two built-in palettes and
//! names the [`Tokens`](torno_theme::Tokens) it changes, so one can be a few lines long:
//!
//! ```json
//! {"format": "solidcraft-theme/1", "name": "Mine", "base": "dark",
//!  "colors": {"panel": "#282828", "axis_x": "#fb4934"}}
//! ```
//!
//! It can also set corner radii, borders, the colours icons are drawn with, a ground for each
//! ribbon tab, and options of its own with the tables each one lays over the rest.
//!
//! The app ships some ([`install_builtin`]) and keeps the ones a person imports in its preferences,
//! so that they work in the browser too. A desktop can also [`Follow`] a file another program writes.
//!
//! - `model`: what a file holds.
//! - `inventory`: the names of the tokens it can set.
//! - `colour`, `table`, `read`, `options`: reading one, and refusing one that is wrong.
//! - `resolve`: from a file and the values of its options to tokens.
//! - `write`, `shelf`, `follow`: writing one, the ones there are, and the one that is followed.

mod colour;
mod follow;
mod inventory;
mod model;
mod options;
mod read;
mod resolve;
mod shelf;
mod table;
mod write;

#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
#[cfg(test)]
mod tests;

pub use colour::{colors_of, parse_color};
pub use follow::{FOLLOW_INTERVAL, Follow, FollowChange, MAX_FOLLOW_PATH, follow_path};
pub use inventory::{color_key, keys, slot};
pub use model::{
    Base, ChoiceValue, Condition, OptionDef, OptionEffect, OptionKind, OptionNotice, OptionNoticeKind, OptionText, OptionValue, Overlay, ThemeFile,
    ThemeLayer,
};
pub use options::{effective_values, ordered_options};
pub use read::{from_value, parse, parse_borders, parse_icon_palette};
pub use resolve::{resolve, resolve_base, resolve_for_tab, resolve_icon_palette, resolve_with};
pub use shelf::{GRUVBOX_ALIASES, add, builtin, find, install_builtin, legacy_gruvbox, read_builtin, slug};
pub use write::{export, export_file, export_icon_palette};

/// What a file says it is. The first word is older than Torno, and stays so that the files people
/// already have can be read.
pub const FORMAT: &str = "solidcraft-theme/1";
/// The newest `requires` this app understands.
pub const REQUIREMENTS_LEVEL: u64 = 2;

/// The options every app gives the same meaning, and shows in the same words.
pub const STANDARD_OPTIONS: [&str; 4] = ["opacity", "blur", "tab_colours", "tab_fade_ms"];

/// The most bytes a file can have.
pub const MAX_BYTES: usize = 256 * 1024;
/// The most colours one table can set.
pub const MAX_COLORS: usize = 512;
/// The most themes a person can import.
pub const MAX_CUSTOM: usize = 64;
/// The most options a file can have.
pub const MAX_OPTIONS: usize = 16;
/// The most overlays a file can have.
pub const MAX_OVERLAYS: usize = 32;
