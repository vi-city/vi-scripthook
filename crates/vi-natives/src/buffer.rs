use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteBufferLengthError {
  pub requested: i32,
  pub available: usize,
}

impl ByteBufferLengthError {
  pub(crate) fn check(requested: i32, available: usize) -> Result<(), Self> {
    if requested <= 0 || requested as usize > available {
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
