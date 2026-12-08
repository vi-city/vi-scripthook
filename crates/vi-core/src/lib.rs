//! OS-independent pieces of the scripthook.
//!
//! Everything here works on plain byte slices, so the same code runs against
//! the executable on disk (tests, `cargo xtask scan`) and against the image
//! mapped in the game process.

pub mod builds;
pub mod natives;
pub mod pe;
