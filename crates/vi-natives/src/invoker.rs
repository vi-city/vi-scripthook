//! `unsafe`: the invoker is a function pointer into whatever hosts the wrappers.

#![allow(unsafe_code)]

use std::{fmt, sync::OnceLock};

use crate::signature::ManagedOutput;

/// Runs the handler of the command with this hash on `args`, writing its result to `ret`.
pub type Invoker = unsafe fn(hash: u64, args: &mut [u64], ret: &mut [u64]);

static INVOKER: OnceLock<Invoker> = OnceLock::new();

pub type ManagedOutputScope = fn(ManagedOutput, &mut dyn FnMut());

static MANAGED_OUTPUT_SCOPE: OnceLock<ManagedOutputScope> = OnceLock::new();

#[derive(Debug, PartialEq, Eq)]
pub struct InvokerAlreadySet;

impl fmt::Display for InvokerAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the native invoker is set already")
  }
}

impl std::error::Error for InvokerAlreadySet {}

/// Connects the wrappers to the game. The host does this once, before any wrapper is called.
pub fn set_invoker(invoker: Invoker) -> Result<(), InvokerAlreadySet> {
  INVOKER.set(invoker).map_err(|_| InvokerAlreadySet)
}

/// # Safety
/// A host may run the callback only while the VM can trace its native stack and preserve managed outputs until the
/// callback returns. The active script must provide the requested output's VM types. If these conditions are
/// unavailable it must skip the callback.
pub unsafe fn set_managed_output_scope(scope: ManagedOutputScope) -> Result<(), InvokerAlreadySet> {
  MANAGED_OUTPUT_SCOPE.set(scope).map_err(|_| InvokerAlreadySet)
}

pub fn with_managed_output<T>(output: ManagedOutput, call: impl FnOnce() -> T) -> Option<T> {
  let scope = MANAGED_OUTPUT_SCOPE.get()?;
  let mut result = None;
  let mut call = Some(call);
  scope(output, &mut || {
    if let Some(call) = call.take() {
      result = Some(call());
    }
  });
  result
}

/// Runs the command with this hash on argument cells, as the wrappers do.
///
/// # Safety
///
/// The crate's contract for a wrapper, and `args` and `ret` must hold the cells the command takes and returns, laid
/// out as [`crate::NativeInfo`] describes.
pub unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  let invoker = INVOKER
    .get()
    .expect("the host sets the invoker before any command is called");
  // SAFETY: the caller's, by this function's contract.
  unsafe { invoker(hash, args, ret) }
}
