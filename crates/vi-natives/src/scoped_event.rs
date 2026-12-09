use std::{fmt, sync::OnceLock};

pub const ADVANCE_EVENT_CURSOR: u64 = 0x5C58_35CC_943D_0D9B;

#[derive(Debug)]
pub struct EventTypes {
  pub has_more: bool,
  pub cursor: u32,
  pub hashes: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError {
  InvalidCategory,
  Unavailable,
  StaleList,
}

impl fmt::Display for ReadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidCategory => "Event category must be between 0 and 8",
      Self::Unavailable => "Script event lookup is unavailable on this thread",
      Self::StaleList => "The current script event list is no longer valid",
    })
  }
}

impl std::error::Error for ReadError {}

pub type Reader = fn(category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError>;

static READER: OnceLock<Reader> = OnceLock::new();

pub fn set_reader(reader: Reader) -> Result<(), crate::InvokerAlreadySet> {
  READER.set(reader).map_err(|_| crate::InvokerAlreadySet)
}

pub fn advance_cursor(category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError> {
  if vi_core::scoped_event::Registry::for_category(category).is_none() {
    return Err(ReadError::InvalidCategory);
  }
  READER.get().ok_or(ReadError::Unavailable)?(category, cursor, capacity)
}
