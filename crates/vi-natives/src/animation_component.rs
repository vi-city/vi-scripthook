use std::{fmt, sync::OnceLock};

pub use vi_core::animation_component::{EntryError, PackedEntry};

use crate::types::Entity;

pub const APPLY_VECTORS: u64 = 0x25AB_2756_110D_7FD8;
pub const APPLY_FLOAT_PAIRS: u64 = 0xC42E_612F_78EF_8E8D;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  Vector,
  FloatPair,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyError {
  Unavailable,
  MissingComponent,
  EntryCount,
}

impl fmt::Display for ApplyError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Unavailable => "Animation component writes are unavailable on this script thread",
      Self::MissingComponent => "The entity has no live animation component",
      Self::EntryCount => "The number of animation entries does not fit the game's array view",
    })
  }
}

impl std::error::Error for ApplyError {}

pub type ApplyEntries = fn(Entity, Kind, &[PackedEntry]) -> Result<(), ApplyError>;

static APPLY: OnceLock<ApplyEntries> = OnceLock::new();

pub fn set_entry_writer(writer: ApplyEntries) -> Result<(), crate::InvokerAlreadySet> {
  APPLY.set(writer).map_err(|_| crate::InvokerAlreadySet)
}

pub fn apply(entity: Entity, kind: Kind, entries: &[PackedEntry]) -> Result<(), ApplyError> {
  if entries.is_empty() {
    return Ok(());
  }
  u32::try_from(entries.len()).map_err(|_| ApplyError::EntryCount)?;
  APPLY.get().ok_or(ApplyError::Unavailable)?(entity, kind, entries)
}
