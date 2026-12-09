use crate::{
  PreparedInputRecord, Vector3,
  records::pair,
  types::{Entity, Guid128, VolumeId},
};

pub struct DescriptorIdentity {
  pub guid: Guid128,
  /// When nonzero, the resolver uses the registry ID in place of the GUID.
  pub registry_id: u32,
}

pub struct LinkedEntriesDescriptor {
  pub descriptor: DescriptorIdentity,
  pub linked_key: u32,
}

pub struct TrackedLookupRecord {
  pub key: u32,
  pub position: Vector3,
}

impl TrackedLookupRecord {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x143E94CD0 passes the vector at +0x10 to the aligned loads in 0x142B13E50.
    let [xy, zw] = self.position.to_cells();
    PreparedInputRecord::plain([u64::from(self.key), 0, xy, zw])
  }
}

pub struct DescriptorQueueRequest {
  pub descriptor: DescriptorIdentity,
  pub mode: u32,
  pub dword24: u32,
  pub volume: Option<VolumeId>,
  pub dword32: u32,
  pub flags: [bool; 4],
}

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum TaskSlotPositionMode {
  Mode2 = 2,
  Mode3 = 3,
}

pub enum TaskSlotTarget {
  Clear,
  Entity(Entity),
  Position {
    mode: TaskSlotPositionMode,
    position: Vector3,
  },
}

fn shifted_pair(prefix: u32, words: [u64; 2], suffix: u32) -> [u64; 3] {
  let [low, high] = words;
  [
    pair(prefix, low as u32),
    (low >> 32) | (high << 32),
    (high >> 32) | (u64::from(suffix) << 32),
  ]
}

impl LinkedEntriesDescriptor {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x144511C60 reads a GUID at +0x04, the registry ID at +0x14 and the linked key at +0x20.
    let [a, b, c] = shifted_pair(0, self.descriptor.guid.0, self.descriptor.registry_id);
    PreparedInputRecord::plain([a, b, c, 0, u64::from(self.linked_key), 0])
  }
}

impl DescriptorQueueRequest {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x143B49FA0 copies the scalars and converts the four byte flags before queueing.
    let [a, b, c] = shifted_pair(self.mode, self.descriptor.guid.0, self.descriptor.registry_id);
    let volume = self.volume.map_or(0, |volume| volume.0[0] as u32);
    let flags = u32::from_le_bytes(self.flags.map(u8::from));
    PreparedInputRecord::plain([a, b, c, pair(self.dword24, volume), pair(self.dword32, flags), 0])
  }
}

impl TaskSlotTarget {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    let cells = match self {
      Self::Clear => [0; 6],
      Self::Entity(entity) => {
        let [a, b, c] = shifted_pair(1, entity.0, 0);
        [a, b, c, 0, 0, 0]
      }
      Self::Position { mode, position } => {
        let [xy, z] = position.to_cells();
        [u64::from(*mode as u32), 0, 0, 0, xy, z]
      }
    };
    PreparedInputRecord::plain(cells)
  }
}
