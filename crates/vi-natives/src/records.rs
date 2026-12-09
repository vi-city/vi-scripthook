use crate::Vector3;

// Build 1.0.2.1, IDA 0x142AFAFC0: three DWORDs at +0x00, +0x04 and +0x08, with shared flags ORed into the last.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyedRecordState {
  pub first: u32,
  pub second: u32,
  pub flags: u32,
}

impl KeyedRecordState {
  pub fn from_cells([first_cell, second_cell]: [u64; 2]) -> Self {
    Self {
      first: first_cell as u32,
      second: (first_cell >> 32) as u32,
      flags: second_cell as u32,
    }
  }

  pub fn to_cells(self) -> [u64; 2] {
    [
      u64::from(self.first) | (u64::from(self.second) << 32),
      u64::from(self.flags),
    ]
  }
}
// Build 1.0.2.1, IDA 0x144472A80 and 0x144472E40: the workers copy 48 bytes. Their script callers
// read a 16-byte position at +0x00 and a float32 heading at +0x18.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScopedPlacement([u64; 6]);

impl ScopedPlacement {
  pub fn from_cells(cells: [u64; 6]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 6] {
    self.0
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[0], self.0[1]])
  }

  pub fn heading(&self) -> f32 {
    f32::from_bits(self.0[3] as u32)
  }
}

// Build 1.0.2.1, IDA 0x1414A4930: 46 bytes written, with an aligned vmovaps at +0x00. The
// caller at script 047e6e6147fa3186 PC 0x1A570 reserves 48 bytes and tests the byte at +0x28.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct VolumeComponent30Data([u64; 6]);

impl VolumeComponent30Data {
  pub fn from_cells(cells: [u64; 6]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 6] {
    self.0
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[0], self.0[1]])
  }

  pub fn key(&self) -> u32 {
    self.0[2] as u32
  }

  pub fn status(&self) -> bool {
    self.0[5] as u8 != 0
  }
}
