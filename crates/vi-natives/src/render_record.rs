use crate::{PreparedInputRecord, Vector3, records::pair, types::Entity};

pub struct RenderRecordParameters {
  pub render_key: u32,
  pub entity: Option<Entity>,
  pub position: Vector3,
  pub direction: Vector3,
  pub up: Vector3,
  pub size: Vector3,
  /// Red, green, blue and alpha as normalized floats.
  pub color: [f32; 4],
  pub float_6c: f32,
  pub float_70: f32,
  pub flag_74: bool,
  pub flag_75: bool,
  pub flag_76: bool,
  pub flag_77: bool,
  pub byte_79: u8,
  pub byte_7a: u8,
}

impl RenderRecordParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x143C390B0 loads the Entity at +0x04 and the vectors at aligned offsets.
    let [entity_lo, entity_hi] = self.entity.map_or([0; 2], |entity| entity.0);
    let [position_xy, position_zw] = self.position.to_cells();
    let [direction_xy, direction_zw] = self.direction.to_cells();
    let [up_xy, up_zw] = self.up.to_cells();
    let [size_xy, size_zw] = self.size.to_cells();
    let [red, green, blue, alpha] = self.color.map(f32::to_bits);
    let flags = u32::from_le_bytes([
      u8::from(self.flag_74),
      u8::from(self.flag_75),
      u8::from(self.flag_76),
      u8::from(self.flag_77),
    ]);
    PreparedInputRecord::plain([
      pair(self.render_key, entity_lo as u32),
      pair((entity_lo >> 32) as u32, entity_hi as u32),
      entity_hi >> 32,
      0,
      position_xy,
      position_zw,
      direction_xy,
      direction_zw,
      up_xy,
      up_zw,
      size_xy,
      pair(size_zw as u32, red),
      pair(green, blue),
      pair(alpha, self.float_6c.to_bits()),
      pair(self.float_70.to_bits(), flags),
      u64::from(self.byte_79) << 8 | u64::from(self.byte_7a) << 16,
    ])
  }
}
