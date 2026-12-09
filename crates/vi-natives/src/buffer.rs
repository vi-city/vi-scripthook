use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteBufferLengthError {
  pub requested: i64,
  pub available: usize,
}

impl ByteBufferLengthError {
  pub(crate) fn check(requested: impl Into<i64>, available: usize) -> Result<(), Self> {
    let requested = requested.into();
    if !usize::try_from(requested).is_ok_and(|bytes| (1..=available).contains(&bytes)) {
      return Err(Self { requested, available });
    }
    Ok(())
  }
}

impl fmt::Display for ByteBufferLengthError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "byte buffer length {} outside 1..={}",
      self.requested, self.available
    )
  }
}

impl std::error::Error for ByteBufferLengthError {}
