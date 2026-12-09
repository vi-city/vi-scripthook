use std::{fmt, sync::OnceLock};

pub const DISPATCH_SCOPED_EVENT: u64 = 0xB43C_5282_0BB9_31FC;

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
  UnsupportedPayload,
  InvalidPayload,
}

impl fmt::Display for ReadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidCategory => "Event category must be between 0 and 8",
      Self::Unavailable => "Script event lookup is unavailable on this thread",
      Self::StaleList => "The current script event list is no longer valid",
      Self::UnsupportedPayload => "This event serializer and payload layout are not verified",
      Self::InvalidPayload => "The game returned an invalid event payload",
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

#[derive(Debug)]
pub struct DispatchResult {
  pub status: i32,
  pub payload: Option<EventPayload>,
}

#[derive(Debug)]
pub struct EventPayload {
  pub bytes: Vec<u8>,
  pub reference: Option<EventReference>,
}

#[derive(Debug)]
pub struct EventReference {
  pub offset: usize,
  pub value: Option<ReferenceValue>,
}

#[derive(Debug)]
pub enum ReferenceValue {
  Text(String),
  Dwords(Vec<u32>),
  Qwords(Vec<u64>),
}

pub type Dispatcher = fn(category: u32, index: u32) -> Result<DispatchResult, ReadError>;

static DISPATCH: OnceLock<Dispatcher> = OnceLock::new();

pub fn set_dispatcher(dispatch: Dispatcher) -> Result<(), crate::InvokerAlreadySet> {
  DISPATCH.set(dispatch).map_err(|_| crate::InvokerAlreadySet)
}

/// The current script's event, copied while its registry is locked. Reference slots are zeroed
/// in the bytes and their contents returned as owned Rust values.
pub fn dispatch(category: u32, index: u32) -> Result<DispatchResult, ReadError> {
  if vi_core::scoped_event::Registry::for_category(category).is_none() {
    return Err(ReadError::InvalidCategory);
  }
  DISPATCH.get().ok_or(ReadError::Unavailable)?(category, index)
}
