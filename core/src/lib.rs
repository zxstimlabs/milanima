//! The Milanima engine. It reads a `.mila` file and decides everything that moves; a player only draws.
//!
//! x is right, y is up, z is towards the viewer, and one unit is a metre.

pub mod actor;
pub mod clip;
pub mod file;
pub mod math;
pub mod read;

#[cfg(target_arch = "wasm32")]
mod web;

pub use actor::Actor;
pub use file::Model;
