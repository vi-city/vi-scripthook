use crate::{PreparedInputRecord, Vector3, records::pair, types::Entity};

pub struct EntityOrPositionSpatialRequest {
  pub entity: Option<Entity>,
  pub position: Vector3,
  pub duration_seconds: f32,
  pub radius_preset: u32,
  pub radius: f32,
  pub byte40: u8,
  pub byte48: u8,
}

impl EntityOrPositionSpatialRequest {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x145A7D590 resolves the Entity or copies the vector before queueing a separate request.
    let [entity_lo, entity_hi] = self.entity.map_or([0; 2], |entity| entity.0);
    let [xy, zw] = self.position.to_cells();
    PreparedInputRecord::plain([
      entity_lo,
      entity_hi,
      xy,
      zw,
      pair(self.duration_seconds.to_bits(), self.radius_preset),
      pair(u32::from(self.byte40), self.radius.to_bits()),
      u64::from(self.byte48),
    ])
  }
}

pub struct SpatialCollectionRequest<A> {
  pub position: Vector3,
  pub entity: Option<Entity>,
  pub radius: f32,
  pub flags: u16,
  pub group_keys: A,
  pub override_keys: A,
}

impl<A: AsRef<[u32]>> SpatialCollectionRequest<A> {
  // Capacities of the copies made by 0x141A20F20 and 0x144A99500 in build 1.0.2.1.
  pub const GROUP_LIMIT: usize = 5;
  pub const OVERRIDE_LIMIT: usize = 16;

  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    self.prepare_with_controls(0, 0)
  }

  fn prepare_with_controls(&self, dword48: u32, dword72: u32) -> PreparedInputRecord<'static> {
    let [xy, zw] = self.position.to_cells();
    let [entity_lo, entity_hi] = self.entity.map_or([0; 2], |entity| entity.0);
    PreparedInputRecord::plain([
      xy,
      zw,
      entity_lo,
      entity_hi,
      pair(self.radius.to_bits(), u32::from(self.flags)),
      0,
      u64::from(dword48),
      0,
      0,
      u64::from(dword72),
    ])
    .with_dword_arrays([
      (5, self.group_keys.as_ref(), Self::GROUP_LIMIT),
      (8, self.override_keys.as_ref(), Self::OVERRIDE_LIMIT),
    ])
  }
}

pub struct VolumeLockRequest<A> {
  pub collection: SpatialCollectionRequest<A>,
  pub dword48: u32,
  pub dword72: u32,
}

impl<A: AsRef<[u32]>> VolumeLockRequest<A> {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    self.collection.prepare_with_controls(self.dword48, self.dword72)
  }
}
