#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScriptContextFlagGroup {
  pub flags64: u64,
  pub flags32: u32,
}

/// Flags that the current script context merges into the caller's record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(transparent)]
pub struct ScriptContextSlotFlags([u64; 8]);

impl ScriptContextSlotFlags {
  pub fn new(flags: u32, [first, second, third]: [ScriptContextFlagGroup; 3], extra_flags: u32) -> Self {
    Self([
      0,
      u64::from(flags),
      first.flags64,
      u64::from(first.flags32),
      second.flags64,
      u64::from(second.flags32),
      third.flags64,
      u64::from(third.flags32) | (u64::from(extra_flags) << 32),
    ])
  }

  pub fn flags(&self) -> u32 {
    self.0[1] as u32
  }

  pub fn groups(&self) -> [ScriptContextFlagGroup; 3] {
    [2, 4, 6].map(|index| ScriptContextFlagGroup {
      flags64: self.0[index],
      flags32: self.0[index + 1] as u32,
    })
  }

  pub fn extra_flags(&self) -> u32 {
    (self.0[7] >> 32) as u32
  }

  pub fn to_cells(self) -> [u64; 8] {
    self.0
  }

  pub fn from_cells(cells: [u64; 8]) -> Self {
    Self(cells)
  }
}
