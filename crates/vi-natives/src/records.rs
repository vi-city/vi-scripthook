use crate::{
  Vector3,
  types::{Entity, Guid128},
};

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

// Build 1.0.2.1, IDA 0x143C2AA10 and 0x143C2A890: the handle writer at 0x1402A6520 takes +0x04,
// the GUID writer at 0x141079700 takes +0x14, and the final DWORD at +0x24 is written directly.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PedInteractionTask([u64; 5]);

impl PedInteractionTask {
  pub fn from_cells(cells: [u64; 5]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 5] {
    self.0
  }

  fn pair_after_dword(&self, cell: usize) -> [u64; 2] {
    let [low, middle, high] = [self.0[cell], self.0[cell + 1], self.0[cell + 2]];
    [low >> 32 | middle << 32, middle >> 32 | high << 32]
  }

  pub fn entity(&self) -> Entity {
    Entity(self.pair_after_dword(0))
  }

  pub fn guid(&self) -> Guid128 {
    Guid128(self.pair_after_dword(2))
  }

  pub fn state_value(&self) -> i32 {
    (self.0[4] >> 32) as i32
  }
}

// Build 1.0.2.1, IDA 0x142CEF3A0: aligned entity at +0x00, relative target vector at +0x20
// through 0x144FFA230 or position at +0x30 through 0x144FA06B0, depending on the target variant.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InteractionTargetState([u64; 8]);

impl InteractionTargetState {
  pub fn from_cells(cells: [u64; 8]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 8] {
    self.0
  }

  pub fn entity(&self) -> Entity {
    Entity([self.0[0], self.0[1]])
  }

  pub fn relative_position(&self) -> Vector3 {
    Vector3::from_cells([self.0[4], self.0[5]])
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[6], self.0[7]])
  }
}

// Build 1.0.2.1, IDA 0x142B22FA0: the serializer writes 52 bytes and filters on the DWORD at +0x24.
// Script d2601e252151e04b reads the position vector at +0x10.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyedRecordData([u64; 7]);

impl KeyedRecordData {
  pub fn from_cells(cells: [u64; 7]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 7] {
    self.0
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[2], self.0[3]])
  }

  pub fn type_hash(&self) -> u32 {
    (self.0[4] >> 32) as u32
  }
}

// Build 1.0.2.1, IDA 0x144035E90: three cells. Script 947d998bd81f7ac1 uses the event hash at +0x00
// and compares the message-specific DWORD at +0x04 as an integer.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UiQueueMessage([u64; 3]);

impl UiQueueMessage {
  pub fn from_cells(cells: [u64; 3]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 3] {
    self.0
  }

  pub fn event_hash(&self) -> u32 {
    self.0[0] as u32
  }

  pub fn detail(&self) -> i32 {
    (self.0[0] >> 32) as i32
  }
}

// Build 1.0.2.1, IDA 0x145EFBCF0 copies three cells. Script 973ba46b8bfc304b reads the signed fields at +0x00,
// +0x04 and +0x08 at PCs 0x327D0A, 0x327E93 and 0x42C1BA respectively.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SharedState24([u64; 3]);

impl SharedState24 {
  pub fn from_cells(cells: [u64; 3]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 3] {
    self.0
  }

  pub fn dword0(&self) -> i32 {
    self.0[0] as i32
  }

  pub fn dword4(&self) -> i32 {
    (self.0[0] >> 32) as i32
  }

  pub fn dword8(&self) -> i32 {
    self.0[1] as i32
  }
}

// Build 1.0.2.1, IDA 0x144BE5E10 reads vectors with vmovaps at +0x00 and +0x10.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SpatialContextPositions {
  pub primary: Vector3,
  pub secondary: Vector3,
}

impl SpatialContextPositions {
  pub fn from_cells([xy1, z1, xy2, z2]: [u64; 4]) -> Self {
    Self {
      primary: Vector3::from_cells([xy1, z1]),
      secondary: Vector3::from_cells([xy2, z2]),
    }
  }

  pub fn to_cells(self) -> [u64; 4] {
    let [xy1, z1] = self.primary.to_cells();
    let [xy2, z2] = self.secondary.to_cells();
    [xy1, z1, xy2, z2]
  }
}
