// SPDX-License-Identifier: MIT OR Apache-2.0
//! Preferences page chrome, inline marks, and theme-option controls.

mod marks;
mod options;
pub(crate) mod page_card;
mod pages;

pub use marks::{centred_text, font_specimen, rounded_perimeter, settings_badge, settings_font_row, settings_inline_note, settings_segments};
pub use options::{ThemeOptionRow, ThemeOptionsText, theme_option_notice, theme_options_list};
pub use page_card::{settings_column, settings_row_box};
pub use pages::{
    PAGE_SCROLL_GUTTER, settings_card, settings_card_frame, settings_heading, settings_heading_with_tag, settings_list_section, settings_pair,
    settings_scroll, settings_section, settings_section_count,
};
