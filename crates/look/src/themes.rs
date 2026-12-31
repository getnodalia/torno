// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bundled built-in theme definitions registered into `torno-ui-kit`.

include!(concat!(env!("OUT_DIR"), "/builtin_themes.rs"));

/// Registers [`BUILTIN`] theme definitions with `torno-ui-kit::theme_files`.
pub fn install() {
    torno_ui_kit::theme_files::install_builtin(BUILTIN);
}
