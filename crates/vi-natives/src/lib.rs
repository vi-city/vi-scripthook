//! Typed wrappers for the game's native commands, one `unsafe fn` per command of the native catalog.
//!
//! A command the catalog has a name for is that name in snake case (`entity::get_entity_coords`). One it knows only
//! by its hash is `_0x…`, the hash in small letters (`audio::_0x0207adbaa8be3b91`): its namespace and signature are
//! the catalog's guess, labelled `unnamed`, and the least checked of all.
//!
//! # Safety
//!
//! Every wrapper has the same contract:
//!
//! - Call it only on a thread of the game that is running a script, as the scripthook's tick is.
//! - Handles passed in must name things that still exist.
//! - The signature is the catalog's, and each wrapper states the catalog's confidence in it. A wrong one makes the
//!   handler read cells that were not passed or write more than was reserved.
//! - Raw pointers must point at what the command expects, for as long as it uses them.

mod generated;
mod handles;
mod invoker;
pub mod signature;
mod text;

pub use generated::*;
pub use handles::*;
pub use invoker::{Invoker, InvokerAlreadySet, invoke, set_invoker};
pub use text::VmString;
pub use vi_core::call::Vector3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeInfo {
  pub namespace: &'static str,
  pub name: &'static str,
  pub hash: u64,
  /// The catalog's confidence in the signature, in its own words (`verified-high`, `guide`).
  pub confidence: &'static str,
  /// The wrapper's parameters, by name.
  pub params: &'static [(&'static str, signature::Param)],
  pub ret: Option<signature::Value>,
}
