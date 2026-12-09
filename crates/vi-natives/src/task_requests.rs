use crate::{
  PreparedInputRecord, Vector3,
  records::pair,
  types::{Entity, Ped},
};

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
