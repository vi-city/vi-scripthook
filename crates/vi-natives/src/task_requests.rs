use std::ffi::CStr;

use crate::{
  PreparedInputRecord, Vector3,
  records::pair,
  types::{Entity, Ped, Vehicle},
};

pub struct TransportEntryParameters<T> {
  pub text: [Option<T>; 3],
  pub ped: Ped,
  pub vehicle: Vehicle,
  pub target: Option<Entity>,
  pub target_bone: u32,
  pub target_option: u32,
  pub target_offset: Vector3,
  pub fallback_position: Vector3,
  pub speed: f32,
  pub entry_flags: u32,
  pub seat_index: i32,
  pub timeout_ms: i32,
}

impl<T: AsRef<CStr>> TransportEntryParameters<T> {
  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    // 0x145803780 resolves the strings before dispatching the task. 0x145803AE0 aligned-loads the target.
    let [ped_lo, ped_hi] = self.ped.0;
    let [vehicle_lo, vehicle_hi] = self.vehicle.0;
    let [target_lo, target_hi] = self.target.map_or([0; 2], |entity| entity.0);
    let [offset_xy, offset_zw] = self.target_offset.to_cells();
    let [position_xy, position_zw] = self.fallback_position.to_cells();
    PreparedInputRecord::plain([
      0,
      0,
      0,
      ped_lo,
      ped_hi,
      vehicle_lo,
      vehicle_hi,
      0,
      target_lo,
      target_hi,
      pair(self.target_bone, self.target_option),
      0,
      offset_xy,
      offset_zw,
      position_xy,
      position_zw,
      pair(self.speed.to_bits(), self.entry_flags),
      0,
      pair(self.seat_index as u32, self.timeout_ms as u32),
      0,
    ])
    .with_text(std::array::from_fn(|index| {
      (index, self.text[index].as_ref().map(AsRef::as_ref))
    }))
  }
}

/// Slots accepted by the ability initializer in build 1.0.2.1.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecialAbilitySlot {
  First = 0,
  Second = 1,
}

/// Three float32 settings in storage order. A negative setting leaves the current value in place.
pub struct SpecialAbilityParameters(pub [f32; 3]);

impl SpecialAbilityParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    let [first, second, third] = self.0.map(f32::to_bits);
    PreparedInputRecord::plain([pair(first, second), u64::from(third)])
  }
}

pub struct MeleeTaskParameters {
  pub actor: Ped,
  pub target: Option<Entity>,
  pub mode: u8,
  pub byte33: u8,
  pub byte34: u8,
  pub profile_key: u32,
  pub dword40: u32,
  /// Raw DWORDs at offsets 44 through 60 in storage order.
  pub fields: [u32; 5],
  pub flags: u32,
}

impl MeleeTaskParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x1437C0750 copies 68 bytes before the worker resolves the handles.
    let [actor_lo, actor_hi] = self.actor.0;
    let [target_lo, target_hi] = self.target.map_or([0; 2], |target| target.0);
    let [dword44, dword48, dword52, dword56, dword60] = self.fields;
    let options = u32::from_le_bytes([self.mode, self.byte33, self.byte34, 0]);
    PreparedInputRecord::plain([
      actor_lo,
      actor_hi,
      target_lo,
      target_hi,
      pair(options, self.profile_key),
      pair(self.dword40, dword44),
      pair(dword48, dword52),
      pair(dword56, dword60),
      u64::from(self.flags),
    ])
  }
}

pub struct IkPointAtParameters {
  pub mode: u8,
  pub target_position: Vector3,
  pub target: Option<Entity>,
  pub dword48: u32,
  pub dword52: u32,
  pub dword56: u32,
  pub byte60: u8,
  pub byte64: u8,
  pub dword68: u32,
  pub dword72: u32,
}

impl IkPointAtParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x143401C30 aligned-loads the position (+0x10) and target (+0x20).
    let [xy, zw] = self.target_position.to_cells();
    let [target_lo, target_hi] = self.target.map_or([0; 2], |target| target.0);
    PreparedInputRecord::plain([
      u64::from(self.mode),
      0,
      xy,
      zw,
      target_lo,
      target_hi,
      pair(self.dword48, self.dword52),
      pair(self.dword56, u32::from(self.byte60)),
      pair(u32::from(self.byte64), self.dword68),
      u64::from(self.dword72),
    ])
  }
}

// Build 1.0.2.1, 0x1444F7E60 reads through +0x42 and updates only the cached ID at +0x04.
#[repr(transparent)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ItemInteractionStartParameters([u64; 9]);

impl ItemInteractionStartParameters {
  pub fn new(interaction_key: u32, cached_interaction_id: u32, dword12: u32, dword52: u32, options: [u8; 5]) -> Self {
    let [a, b, c, d, e] = options;
    Self([
      pair(interaction_key, cached_interaction_id),
      pair(0, dword12),
      0,
      0,
      0,
      0,
      pair(0, dword52),
      u64::from(a) << 48 | u64::from(b) << 56,
      u64::from(u32::from_le_bytes([c, d, e, 0])),
    ])
  }

  pub fn from_cells(cells: [u64; 9]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 9] {
    self.0
  }

  pub fn interaction_key(&self) -> u32 {
    self.0[0] as u32
  }

  pub fn cached_interaction_id(&self) -> u32 {
    (self.0[0] >> 32) as u32
  }

  pub fn dword12(&self) -> u32 {
    (self.0[1] >> 32) as u32
  }

  pub fn dword52(&self) -> u32 {
    (self.0[6] >> 32) as u32
  }

  pub fn options(&self) -> [u8; 5] {
    let first = self.0[7].to_le_bytes();
    let second = self.0[8].to_le_bytes();
    [first[6], first[7], second[0], second[1], second[2]]
  }
}
