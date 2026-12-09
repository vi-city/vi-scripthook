use std::{collections::TryReserveError, fmt};

/// An inline DWORD array for handlers that only read the count and its element payload.
pub struct PackedHash32Array(Box<[u64]>);

#[derive(Debug)]
pub enum Hash32ArrayError {
  TooManyElements(usize),
  Reserve(TryReserveError),
}

impl fmt::Display for Hash32ArrayError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::TooManyElements(count) => write!(f, "{count} hashes exceed the native array's 32-bit count"),
      Self::Reserve(error) => write!(f, "could not allocate the packed hash array: {error}"),
    }
  }
}

impl std::error::Error for Hash32ArrayError {}

impl PackedHash32Array {
  pub fn new(values: &[u32]) -> Result<Self, Hash32ArrayError> {
    let count = values.len();
    u32::try_from(count).map_err(|_| Hash32ArrayError::TooManyElements(count))?;
    let mut cells = Vec::new();
    cells
      .try_reserve_exact(cells_for(count))
      .map_err(Hash32ArrayError::Reserve)?;
    Ok(Self(pack_dwords(values, cells)))
  }

  pub fn as_ptr(&self) -> *const u64 {
    self.0.as_ptr()
  }
}

pub(crate) fn cells_for(count: usize) -> usize {
  5 + count.div_ceil(2)
}

pub(crate) fn pack_dwords(values: &[u32], mut cells: Vec<u64>) -> Box<[u64]> {
  // Build 1.0.2.1, 0x14447B220 reads the count at +0x08 and the payload at +0x28.
  cells.resize(cells_for(values.len()), 0);
  cells[1] = values.len() as u64;
  cells[2] = size_of::<u32>() as u64;
  for (index, &value) in values.iter().enumerate() {
    cells[5 + index / 2] |= u64::from(value) << (32 * (index % 2));
  }
  cells.into_boxed_slice()
}
