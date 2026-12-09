use std::{collections::TryReserveError, error::Error, fmt};

use crate::{records::pair, types::Entity};

pub struct ShapeTestEntityList(Vec<u64>);

#[derive(Debug)]
pub enum ShapeTestEntityListError {
  TooMany(usize),
  Reserve(TryReserveError),
}

impl fmt::Display for ShapeTestEntityListError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::TooMany(count) => write!(f, "{count} ignored entities exceed the shape-test list's offset range"),
      Self::Reserve(error) => write!(f, "cannot allocate the shape-test ignore list: {error}"),
    }
  }
}

impl Error for ShapeTestEntityListError {}

impl ShapeTestEntityList {
  // Build 1.0.2.1, 0x145E51960 computes index * stride in a DWORD before reading the inline Entity.
  const MAX_ENTITIES: usize = u32::MAX as usize / size_of::<Entity>() + 1;

  pub fn new(entities: &[Entity]) -> Result<Self, ShapeTestEntityListError> {
    let count = entities.len();
    if count > Self::MAX_ENTITIES {
      return Err(ShapeTestEntityListError::TooMany(count));
    }
    let mut cells = Vec::new();
    cells
      .try_reserve_exact(5 + 2 * count)
      .map_err(ShapeTestEntityListError::Reserve)?;
    // The handler reads count at +0x0C, stride at +0x10, and starts the inline data at +0x28.
    cells.extend([0, pair(count as u32, count as u32), size_of::<Entity>() as u64, 0, 0]);
    for entity in entities {
      cells.extend(entity.0);
    }
    Ok(Self(cells))
  }

  /// The array header and inline handles stay live while this list is borrowed for the call.
  pub fn as_ptr(&self) -> *const u64 {
    self.0.as_ptr()
  }
}
