use crate::{PreparedInputRecord, Vector3, records::pair, types::Entity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachmentBone(i32);

impl AttachmentBone {
  pub fn new(index: i32) -> Option<Self> {
    (index >= -1).then_some(Self(index))
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachmentRotationOrder(u8);

impl AttachmentRotationOrder {
  pub fn new(order: u8) -> Option<Self> {
    (order < 6).then_some(Self(order))
  }
}

pub struct PhysicalAttachmentParameters {
  pub parent: Option<Entity>,
  pub parent_offset: Vector3,
  pub rotation: Vector3,
  pub entity_offset: Vector3,
  pub parent_bone: AttachmentBone,
  pub rotation_order: AttachmentRotationOrder,
  pub entity_bone: AttachmentBone,
  pub float_54: f32,
  pub word_58: u32,
  pub word_5c: u32,
}

// Build 1.0.2.1, 0x145DAB37A uses only the size word of the descriptor.
#[repr(C)]
struct AttachmentDescriptor {
  prefix: [u64; 14],
  size: u16,
}

static ATTACHMENT_DESCRIPTOR: AttachmentDescriptor = AttachmentDescriptor {
  prefix: [0; 14],
  size: 96,
};

impl PhysicalAttachmentParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    let [parent_lo, parent_hi] = self.parent.map_or([0; 2], |parent| parent.0);
    let [parent_x_y, parent_z_w] = self.parent_offset.to_cells();
    let [rotation_x_y, rotation_z_w] = self.rotation.to_cells();
    let [entity_x_y, entity_z_w] = self.entity_offset.to_cells();
    // Build 1.0.2.1, 0x145DAB340 loads aligned vectors starting 24 bytes into the record.
    PreparedInputRecord::plain_at(
      [
        &raw const ATTACHMENT_DESCRIPTOR as u64,
        parent_lo,
        parent_hi,
        parent_x_y,
        parent_z_w,
        rotation_x_y,
        rotation_z_w,
        entity_x_y,
        entity_z_w,
        pair(self.parent_bone.0 as u32, u32::from(self.rotation_order.0)),
        pair(self.entity_bone.0 as u32, self.float_54.to_bits()),
        pair(self.word_58, self.word_5c),
      ],
      1,
    )
  }
}
