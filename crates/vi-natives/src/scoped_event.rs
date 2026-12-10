use std::{fmt, sync::OnceLock};

pub const ENQUEUE_TYPED_EVENT: u64 = 0x9B71_2EB4_0903_8D31;
pub const TRIGGER_NETWORK_SCRIPT_EVENT: u64 = 0xE220_C232_4E22_7F3C;
pub const DISPATCH_SCOPED_EVENT: u64 = 0xB43C_5282_0BB9_31FC;

pub const ADVANCE_EVENT_CURSOR: u64 = 0x5C58_35CC_943D_0D9B;
pub const PREPARE_EVENT_LIST: u64 = 0x4566_E7F7_29CA_9638;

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
  UnverifiedEvent {
    category: u32,
    event_hash: u32,
    vtable_rva: u32,
    serializer_rva: u32,
  },
  InvalidPayload,
}

impl fmt::Display for ReadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidCategory => "Event category must be between 0 and 8",
      Self::Unavailable => "Script event lookup is unavailable on this thread",
      Self::StaleList => "The current script event list is no longer valid",
      Self::UnsupportedPayload => "This event serializer and payload layout are not verified",
      Self::UnverifiedEvent {
        category,
        event_hash,
        vtable_rva,
        serializer_rva,
      } => {
        return write!(
          f,
          "Unverified event payload layout in category {category}, type 0x{event_hash:08X}, vtable RVA 0x{vtable_rva:08X}, serializer RVA 0x{serializer_rva:08X}"
        );
      }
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

pub type Enqueuer = fn(event_hash: u32, record: &[u8]) -> Result<(), ReadError>;

static ENQUEUE: OnceLock<Enqueuer> = OnceLock::new();
static NETWORK_ENQUEUE: OnceLock<Enqueuer> = OnceLock::new();

pub fn set_enqueuer(enqueue: Enqueuer) -> Result<(), crate::InvokerAlreadySet> {
  ENQUEUE.set(enqueue).map_err(|_| crate::InvokerAlreadySet)
}

pub fn set_network_event_enqueuer(enqueue: Enqueuer) -> Result<(), crate::InvokerAlreadySet> {
  NETWORK_ENQUEUE.set(enqueue).map_err(|_| crate::InvokerAlreadySet)
}

/// Queues a typed script event. The record must match the known untraced layout at this type hash.
pub fn enqueue(event_hash: u32, record: &[u8]) -> Result<(), ReadError> {
  let bytes = vi_core::scoped_event::payload::queued_payload_bytes(event_hash);
  enqueue_checked(&ENQUEUE, event_hash, bytes, record)
}

/// Sends a script event to the local VM queue used by the network binder in build 1.0.2.1.
pub fn trigger_network_script_event(event_hash: u32, record: &[u8]) -> Result<(), ReadError> {
  let bytes = vi_core::scoped_event::payload::network_event_bytes(event_hash);
  enqueue_checked(&NETWORK_ENQUEUE, event_hash, bytes, record)
}

fn enqueue_checked(
  enqueue: &OnceLock<Enqueuer>,
  event_hash: u32,
  bytes: Option<u16>,
  record: &[u8],
) -> Result<(), ReadError> {
  let bytes = bytes.ok_or(ReadError::UnsupportedPayload)?;
  if usize::from(bytes) != record.len() {
    return Err(ReadError::InvalidPayload);
  }
  enqueue.get().ok_or(ReadError::Unavailable)?(event_hash, record)
}
