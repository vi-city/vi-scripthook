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

  pub fn key(&self) -> u32 {
    self.0[0] as u32
  }
}

/// Build 1.0.2.1, 0x144484920 writes the stored key and up to eight codes, leaving the VM header alone.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyCodeInfo([u64; 6]);

impl KeyCodeInfo {
  pub const CAPACITY: u32 = 8;

  pub fn from_cells(cells: [u64; 6]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 6] {
    self.0
  }

  pub fn key(&self) -> u32 {
    self.0[1] as u32
  }

  pub fn codes(&self) -> impl ExactSizeIterator<Item = i32> + '_ {
    let count = (self.0[5] >> 32) as u32;
    (3..3 + count.min(Self::CAPACITY) as usize).map(|word| (self.0[word / 2] >> (32 * (word % 2))) as i32)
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

// Build 1.0.2.1, 0x144511A20 reads the eight floats with YMM vmovaps.
#[repr(C, align(32))]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CameraStateRecord(pub [f32; 8]);

impl CameraStateRecord {
  pub fn from_cells(cells: [u64; 4]) -> Self {
    Self(std::array::from_fn(|index| {
      f32::from_bits((cells[index / 2] >> (32 * (index % 2))) as u32)
    }))
  }

  pub fn to_cells(self) -> [u64; 4] {
    std::array::from_fn(|index| pair(self.0[2 * index].to_bits(), self.0[2 * index + 1].to_bits()))
  }
}

// Build 1.0.2.1, 0x14447DFA0 reads aligned vectors and the fields at +0x30, +0x34, +0x35, +0x38 and +0x3C.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SkyCameraSwitchParameters {
  pub origin: Vector3,
  pub destination: Vector3,
  pub source_model_key: u64,
  pub destination_model_key: u64,
  pub float30: f32,
  pub byte34: u8,
  pub byte35: u8,
  pub options: u32,
  pub switch_type: u32,
}

impl SkyCameraSwitchParameters {
  pub fn from_cells([a, b, c, d, source, destination, fields, options]: [u64; 8]) -> Self {
    Self {
      origin: Vector3::from_cells([a, b]),
      destination: Vector3::from_cells([c, d]),
      source_model_key: source,
      destination_model_key: destination,
      float30: f32::from_bits(fields as u32),
      byte34: (fields >> 32) as u8,
      byte35: (fields >> 40) as u8,
      options: options as u32,
      switch_type: (options >> 32) as u32,
    }
  }

  pub fn to_cells(self) -> [u64; 8] {
    let [a, b] = self.origin.to_cells();
    let [c, d] = self.destination.to_cells();
    let flags = u32::from(self.byte34) | (u32::from(self.byte35) << 8);
    [
      a,
      b,
      c,
      d,
      self.source_model_key,
      self.destination_model_key,
      pair(self.float30.to_bits(), flags),
      pair(self.options, self.switch_type),
    ]
  }
}

// Build 1.0.2.1, 0x141AC9560 copies a 52-byte payload with its GUID at +0x04.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EventStartData {
  pub trigger_type: u32,
  pub content_id: [u32; 4],
  pub event_variant: u32,
  pub event_type: u32,
  pub event_subtype: u32,
  pub playthrough_id: [u32; 2],
  pub mission_giver: u32,
  pub launch_method: u32,
  pub vehicle_name: u32,
}

impl EventStartData {
  pub fn from_cells([first, guid, variant, kind, playthrough, launch, vehicle]: [u64; 7]) -> Self {
    Self {
      trigger_type: first as u32,
      content_id: [(first >> 32) as u32, guid as u32, (guid >> 32) as u32, variant as u32],
      event_variant: (variant >> 32) as u32,
      event_type: kind as u32,
      event_subtype: (kind >> 32) as u32,
      playthrough_id: [playthrough as u32, (playthrough >> 32) as u32],
      mission_giver: launch as u32,
      launch_method: (launch >> 32) as u32,
      vehicle_name: vehicle as u32,
    }
  }

  pub fn to_cells(self) -> [u64; 7] {
    let [a, b, c, d] = self.content_id;
    [
      pair(self.trigger_type, a),
      pair(b, c),
      pair(d, self.event_variant),
      pair(self.event_type, self.event_subtype),
      pair(self.playthrough_id[0], self.playthrough_id[1]),
      pair(self.mission_giver, self.launch_method),
      u64::from(self.vehicle_name),
    ]
  }
}

// Build 1.0.2.1, 0x143C1BBF0 writes an aligned vector eight bytes after its destination pointer.
#[repr(C, align(16))]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WorldSample([u64; 6]);

impl WorldSample {
  pub fn from_cells([header, xy, zw, value]: [u64; 4]) -> Self {
    Self([0, header, xy, zw, value, 0])
  }

  pub fn to_cells(self) -> [u64; 4] {
    let [_, header, xy, zw, value, _] = self.0;
    [header, xy, zw, value]
  }

  pub fn position(&self) -> Vector3 {
    Vector3::from_cells([self.0[2], self.0[3]])
  }

  pub fn angle_degrees(&self) -> f32 {
    f32::from_bits(self.0[4] as u32)
  }

  pub(crate) fn sample_ptr(&mut self) -> *mut u64 {
    self.0.as_mut_ptr().wrapping_add(1)
  }
}

pub(crate) fn pair(low: u32, high: u32) -> u64 {
  u64::from(low) | (u64::from(high) << 32)
}
/// Build 1.0.2.1 type 0x89C190AC1B5F4408, written by 0x142E88E50.
#[repr(C, align(16))]
#[derive(Default)]
pub struct CombatContextData([u64; 16]);

impl CombatContextData {
  pub fn cells(&self) -> &[u64; 16] {
    &self.0
  }

  pub(crate) fn reset(&mut self) -> *mut u64 {
    self.0.fill(0);
    self.0.as_mut_ptr()
  }
}

/// Build 1.0.2.1 worker 0x143E94B90 publishes three VM array references.
#[repr(transparent)]
#[derive(Default)]
pub struct VariantRegistryArrays([u64; 3]);

impl VariantRegistryArrays {
  pub fn cells(&self) -> &[u64; 3] {
    &self.0
  }

  pub(crate) fn reset(&mut self) -> *mut u64 {
    self.0.fill(0);
    self.0.as_mut_ptr()
  }
}

/// Build 1.0.2.1 worker 0x143EB2840 replaces the array cell and adds to the four counters.
#[repr(transparent)]
#[derive(Default)]
pub struct OutfitCollectionCounts([u64; 3]);

impl OutfitCollectionCounts {
  pub fn new([a, b, c, d]: [u32; 4]) -> Self {
    Self([0, pair(a, b), pair(c, d)])
  }

  pub fn counters(&self) -> [u32; 4] {
    [
      self.0[1] as u32,
      (self.0[1] >> 32) as u32,
      self.0[2] as u32,
      (self.0[2] >> 32) as u32,
    ]
  }

  pub fn cells(&self) -> &[u64; 3] {
    &self.0
  }

  pub(crate) fn prepare(&mut self) -> *mut u64 {
    self.0[0] = 0;
    self.0.as_mut_ptr()
  }
}

/// Build 1.0.2.1 worker 0x141759120 writes a packed handle, properties and managed text.
#[repr(transparent)]
#[derive(Default)]
pub struct GamerDetails([u64; 7]);

impl GamerDetails {
  pub const DISPLAY_NAME_OFFSET: u64 = 40;

  pub fn cells(&self) -> &[u64; 7] {
    &self.0
  }

  pub(crate) fn reset(&mut self) -> *mut u64 {
    self.0.fill(0);
    self.0.as_mut_ptr()
  }
}

/// Build 1.0.2.1, serializer 0x144C1EED0 writes this record even when the lookup fails.
#[repr(transparent)]
#[derive(Default)]
pub struct NetworkRecordDetails([u64; 8]);

impl NetworkRecordDetails {
  pub const FIRST_TEXT_OFFSET: u64 = 8;
  pub const TEXT_COUNT: usize = 5;

  pub fn cells(&self) -> &[u64; 8] {
    &self.0
  }

  pub(crate) fn reset(&mut self) -> *mut u64 {
    self.0.fill(0);
    self.0.as_mut_ptr()
  }
}

/// Build 1.0.2.1, serializer 0x144C1BF80 and the 136-byte output in program 0x17CA1D94.
#[repr(transparent)]
#[derive(Default)]
pub struct NetworkEntryGroupDetails([u64; 17]);

impl NetworkEntryGroupDetails {
  pub const CELL_COUNT: usize = 17;
  pub const FIRST_TEXT_OFFSET: u64 = 16;
  pub const ITEMS_OFFSET: u64 = 72;
  pub const TEXT_COUNT: usize = 4;
  pub const MAX_ITEMS: usize = 3;

  pub fn cells(&self) -> &[u64; 17] {
    &self.0
  }

  pub(crate) fn reset(&mut self) -> *mut u64 {
    self.0.fill(0);
    self.0.as_mut_ptr()
  }
}
