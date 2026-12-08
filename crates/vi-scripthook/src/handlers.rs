//! `unsafe`: the invoker runs the game's handlers through pointers.

#![allow(unsafe_code)]

use std::{collections::HashMap, fmt, mem, sync::OnceLock};

use vi_core::call::{self, Handler};

static HANDLERS: OnceLock<HashMap<u64, usize>> = OnceLock::new();

#[derive(Debug, PartialEq, Eq)]
pub enum RegisterError {
  /// The game has no handler for some commands `vi-natives` wraps: how many, and one of them.
  Missing {
    count: usize,
    example: &'static str,
  },
  AlreadyRegistered,
}

impl fmt::Display for RegisterError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      RegisterError::Missing { count, example } => {
        write!(
          f,
          "the game has no handler for {count} wrapped command(s), {example} among them"
        )
      }
      RegisterError::AlreadyRegistered => f.write_str("the native handlers are registered already"),
    }
  }
}

impl std::error::Error for RegisterError {}

/// Connects the wrappers of `vi-natives` to the game's handlers, given by address for each hash.
///
/// # Safety
///
/// Each address must be that of the game's handler for its hash, or of a trampoline that runs it.
pub unsafe fn register(handlers: HashMap<u64, usize>) -> Result<(), RegisterError> {
  let mut missing = vi_natives::NATIVES
    .iter()
    .filter(|native| !handlers.contains_key(&native.hash));
  if let Some(example) = missing.next() {
    return Err(RegisterError::Missing {
      count: 1 + missing.count(),
      example: example.name,
    });
  }
  HANDLERS.set(handlers).map_err(|_| RegisterError::AlreadyRegistered)?;
  vi_natives::set_invoker(invoke).map_err(|_| RegisterError::AlreadyRegistered)
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  let handler = HANDLERS
    .get()
    .and_then(|handlers| handlers.get(&hash))
    .expect("`register` found a handler for every wrapped command before it set this invoker");
  // SAFETY: `register`'s caller vouched that this is the handler of the command, and the wrapper's caller for the
  // rest.
  unsafe { call::call(mem::transmute::<usize, Handler>(*handler), args, ret) }
}
