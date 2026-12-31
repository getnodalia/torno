// SPDX-License-Identifier: MIT OR Apache-2.0
//! Compiled Torno SVG icon masters, aliases, colour roles, and accent ramps.

use torno_ui_kit::icons::{IconData, IconSet};

include!(concat!(env!("OUT_DIR"), "/icon_data.rs"));

/// Static icon catalogue data wired into [`SET`] or host-extended icon sets.
pub const DATA: IconData = IconData {
    role_names: ROLE_NAMES,
    role_source_hex: ROLE_SOURCE_HEX,
    palette: PALETTE,
    accent_names: ACCENT_NAMES,
    accents: ACCENTS,
    accent_variants: ACCENT_VARIANTS,
    masters: MASTERS,
    aliases: ALIASES,
    icon_accents: ICON_ACCENTS,
    danger_accent: "constraint",
};

/// Process-lifetime default [`IconSet`] backed by [`DATA`].
pub static SET: IconSet = IconSet::new(DATA);

/// Installs [`SET`] as the active icon set in `torno-ui-kit`.
pub fn install() {
    torno_ui_kit::icons::install(&SET);
}
