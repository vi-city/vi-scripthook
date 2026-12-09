use std::{fmt, sync::OnceLock};

use crate::InvokerAlreadySet;

pub const COPY_SCRIPT_TABLE_ENTRY: u64 = 0x9ED8_C3C3_883D_9C74;
pub const COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE: u64 = 0xECBF_ED88_A18A_9D7F;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyError {
  Unavailable,
  Missing,
  UnsupportedComponent,
}

impl fmt::Display for CopyError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Unavailable => "Script-table lookup is unavailable on this script thread",
      Self::Missing => "Script-table key, component or index is unavailable",
      Self::UnsupportedComponent => "The registered component cannot be copied as plain bytes",
    })
  }
}

impl std::error::Error for CopyError {}

pub type Reader = fn(table_key: u64, index: u32, component_hash: u64) -> Result<Option<Vec<u8>>, CopyError>;

static READER: OnceLock<Reader> = OnceLock::new();

pub fn set_reader(reader: Reader) -> Result<(), InvokerAlreadySet> {
  READER.set(reader).map_err(|_| InvokerAlreadySet)
}

/// Copies a registered, untraced script-table value. No VM storage is borrowed by the returned bytes.
pub fn copy_script_table_entry(table_key: u64, index: u32, component_hash: u64) -> Result<Vec<u8>, CopyError> {
  copy_script_table_entry_if_available(table_key, index, component_hash)?.ok_or(CopyError::Missing)
}

/// Returns None for a stale key, absent component or out-of-bounds index.
pub fn copy_script_table_entry_if_available(
  table_key: u64,
  index: u32,
  component_hash: u64,
) -> Result<Option<Vec<u8>>, CopyError> {
  READER.get().ok_or(CopyError::Unavailable)?(table_key, index, component_hash)
}
