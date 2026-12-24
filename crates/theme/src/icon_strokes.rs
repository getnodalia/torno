// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stroke colours of the icon set's sketch, constraint and construction accents, `[light, dark]`.
//!
//! They belong to the icon artwork (`look/icons/design/palette.toml`), and a test in `look` holds
//! the two equal. `RED_GREEN` and `BLUE_YELLOW` are the variants for the colour vision modes.

pub const SKETCH_PRIMARY: [[u8; 3]; 2] = [[0x05, 0x7f, 0x45], [0x12, 0x8d, 0x45]];
pub const SKETCH_RED_GREEN: [[u8; 3]; 2] = [[0x1d, 0x7d, 0x52], [0x1d, 0x7f, 0x89]];
pub const CONSTRAINT_PRIMARY: [[u8; 3]; 2] = [[0xca, 0x47, 0x3d], [0xc1, 0x63, 0x58]];
pub const CONSTRAINT_RED_GREEN: [[u8; 3]; 2] = [[0xaf, 0x40, 0x38], [0xc1, 0x63, 0x58]];
pub const CONSTRAINT_BLUE_YELLOW: [[u8; 3]; 2] = [[0xaf, 0x40, 0x38], [0x85, 0x55, 0x4a]];
pub const CONSTRUCTION_PRIMARY: [[u8; 3]; 2] = [[0x9c, 0x56, 0x00], [0xa7, 0x5d, 0x00]];
pub const CONSTRUCTION_RED_GREEN: [[u8; 3]; 2] = [[0xb9, 0x73, 0x00], [0xa7, 0x5d, 0x00]];
pub const CONSTRUCTION_BLUE_YELLOW: [[u8; 3]; 2] = [[0xb9, 0x73, 0x00], [0xc3, 0x7d, 0x00]];
