use std::{fmt, sync::OnceLock};

pub use vi_core::animation_record::{Entry, PackedEntry};
use vi_core::animation_record::{EntryError, pack};

pub const CREATE_ANIMATION_RECORD: u64 = 0x62B7_82D3_EC00_7F84;

/// The host owns the VM root and checks that it still resolves to this type.
pub trait RecordRoot: Send + Sync {
  fn is_valid(&self) -> bool;
}

pub struct AnimationRecord(Box<dyn RecordRoot>);

impl AnimationRecord {
  pub fn new(root: impl RecordRoot + 'static) -> Self {
    Self(Box::new(root))
  }

  pub fn is_valid(&self) -> bool {
    self.0.is_valid()
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateError {
  Kind(u8),
  OffsetOverflow,
  Allocation,
  Unavailable,
  InvalidObject,
  RootUnavailable,
}

impl fmt::Display for CreateError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Kind(kind) => write!(f, "Animation kind {kind} is outside 0 through 4"),
      Self::OffsetOverflow => f.write_str("Animation entries exceed the game's 16-bit value offsets"),
      Self::Allocation => f.write_str("Could not allocate the animation record"),
      Self::Unavailable => f.write_str("Animation record creation is unavailable on this script thread"),
      Self::InvalidObject => f.write_str("The VM returned a different animation object type"),
      Self::RootUnavailable => f.write_str("The VM could not hold the animation record"),
    }
  }
}

impl std::error::Error for CreateError {}

impl From<EntryError> for CreateError {
  fn from(error: EntryError) -> Self {
    match error {
      EntryError::Kind(kind) => Self::Kind(kind),
      EntryError::OffsetOverflow => Self::OffsetOverflow,
      EntryError::Allocation => Self::Allocation,
    }
  }
}

pub type MakeRecord = fn(&[PackedEntry]) -> Result<AnimationRecord, CreateError>;

static MAKER: OnceLock<MakeRecord> = OnceLock::new();

pub fn set_maker(make: MakeRecord) -> Result<(), crate::InvokerAlreadySet> {
  MAKER.set(make).map_err(|_| crate::InvokerAlreadySet)
}

pub fn create(entries: &[Entry]) -> Result<AnimationRecord, CreateError> {
  let make = MAKER.get().ok_or(CreateError::Unavailable)?;
  make(&pack(entries)?)
}
