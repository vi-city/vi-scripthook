//! The process the scripthook runs in, seen from inside: what is mapped where, and which modules are loaded.
//!
//! Windows only, like the game's host.

#![cfg(windows)]

pub mod memory;
pub mod module;
