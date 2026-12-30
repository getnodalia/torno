// SPDX-License-Identifier: MIT OR Apache-2.0
//! Nodalia's own B-rep kernel (experimental).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod bernstein;
pub mod boolean;
pub mod build;
pub mod cdt;
pub mod chamfer;
pub mod check;
pub(crate) mod clash;
mod copier;
pub(crate) mod crossing;
pub mod curve;
pub mod error;
pub mod fillet;
pub mod helix;
pub mod imprint;
pub mod intersect;
pub mod mass;
pub mod math;
pub mod mesh;
pub mod moved;
pub mod nurbs;
pub mod offset;
pub mod pattern;
pub mod profile;
pub mod quad;
pub mod quartic;
pub mod region;
pub mod robust;
pub mod ruled;
pub mod sheet;
pub mod shell;
pub mod surface;
pub mod swept;
pub mod tessellate;
pub mod thread;
pub mod tol;
pub mod topology;
pub mod trim;
pub(crate) mod tube;
pub mod uv;

pub use error::{BrepError, Result};
pub use math::{Frame, Mat3, Point3, Transform, Vec2, Vec3};
pub use tol::Tolerance;
