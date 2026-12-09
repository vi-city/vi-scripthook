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
