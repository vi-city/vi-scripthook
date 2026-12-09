//! `unsafe`: the registered host keeps the selected table and entry valid through the callback.

#![allow(unsafe_code)]

use std::{fmt, sync::OnceLock};

use crate::{InvokerAlreadySet, Vector3};

pub const INDEXED_EMERGENT_ENTRY: u64 = 0xC209_97AF_2658_F6AD;

/// Build 1.0.2.1, worker 0x14446C730 clears 64 bytes and uses an aligned vector store at +0.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy)]
pub struct EmergentEntryData([u64; 8]);

impl EmergentEntryData {
  pub fn from_cells(cells: [u64; 8]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 8] {
    self.0
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[0], self.0[1]])
  }

  pub fn heading_degrees(&self) -> f32 {
    f32::from_bits(self.0[2] as u32)
  }

  pub fn word_20(&self) -> u32 {
    (self.0[2] >> 32) as u32
  }

  pub fn word_24(&self) -> u64 {
    self.0[3]
  }

  pub fn word_32(&self) -> u64 {
    self.0[4]
  }

  pub fn byte_40(&self) -> u8 {
    self.0[5] as u8
  }

  pub fn flags(&self) -> [bool; 4] {
    let bytes = self.0[5].to_le_bytes();
    [bytes[1] != 0, bytes[2] != 0, bytes[3] != 0, bytes[4] != 0]
  }

  pub fn state(&self) -> u32 {
    self.0[6] as u32
  }

  pub fn duration_seconds(&self) -> f32 {
    f32::from_bits((self.0[6] >> 32) as u32)
  }
}

pub type EmergentEntryScope = fn(u32, u32, &mut dyn FnMut()) -> Result<(), EmergentEntryUnavailable>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmergentEntryUnavailable;

impl fmt::Display for EmergentEntryUnavailable {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("Indexed emergent entry lookup is unavailable on this script thread")
  }
}

impl std::error::Error for EmergentEntryUnavailable {}

static SCOPE: OnceLock<EmergentEntryScope> = OnceLock::new();

/// # Safety
/// The host runs the callback only for a live table whose current entry count exceeds the index.
/// It must keep that entry valid until the callback returns. A stale key or an invalid index skips the callback.
pub unsafe fn set_emergent_entry_scope(scope: EmergentEntryScope) -> Result<(), InvokerAlreadySet> {
  SCOPE.set(scope).map_err(|_| InvokerAlreadySet)
}

pub fn with_emergent_entry<T>(
  table_key: i32,
  index: i32,
  call: impl FnOnce() -> T,
) -> Result<Option<T>, EmergentEntryUnavailable> {
  let (Ok(table_key), Ok(index)) = (u32::try_from(table_key), u32::try_from(index)) else {
    return Ok(None);
  };
  let scope = SCOPE.get().ok_or(EmergentEntryUnavailable)?;
  let mut result = None;
  let mut call = Some(call);
  scope(table_key, index, &mut || {
    if let Some(call) = call.take() {
      result = Some(call());
    }
  })?;
  Ok(result)
}
