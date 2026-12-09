use rquickjs::{Object, Value};
use vi_natives::{
  DescriptorIdentity, DescriptorQueueRequest, LinkedEntriesDescriptor, ObjectComponentSpatialDescriptor,
  TaskSlotPositionMode, TaskSlotTarget, TrackedLookupRecord,
  types::{Entity, Guid128, VolumeId},
};

use super::{
  Cells, entity_field,
  packed_records::{byte_field, float32, word_field},
  push_opaque, read_vector3, wrong,
};

fn identity(record: &Object<'_>) -> rquickjs::Result<DescriptorIdentity> {
  let value: Value<'_> = record.get("descriptor")?;
  let descriptor = value
    .as_object()
    .ok_or_else(|| wrong(record.ctx(), "descriptor", "a DescriptorIdentity"))?;
  let guid: Value<'_> = descriptor.get("guid")?;
  let mut cells = Cells::new();
  if guid.is_undefined() || push_opaque(&guid, 2, &mut cells).is_none() {
    return Err(wrong(record.ctx(), "guid", "a Guid128 or null"));
  }
  Ok(DescriptorIdentity {
    guid: Guid128([cells[0], cells[1]]),
    registry_id: word_field(descriptor, "registryId")?,
  })
}

pub(super) fn linked(record: &Object<'_>) -> rquickjs::Result<LinkedEntriesDescriptor> {
  Ok(LinkedEntriesDescriptor {
    descriptor: identity(record)?,
    linked_key: word_field(record, "linkedKey")?,
  })
}

pub(super) fn tracked_lookup(record: &Object<'_>) -> rquickjs::Result<TrackedLookupRecord> {
  Ok(TrackedLookupRecord {
    key: word_field(record, "key")?,
    position: read_vector3(record.ctx(), "position", &record.get("position")?)?,
  })
}

fn volume(record: &Object<'_>) -> rquickjs::Result<Option<VolumeId>> {
  let value: Value<'_> = record.get("volume")?;
  if value.is_null() {
    return Ok(None);
  }
  let mut cells = Cells::new();
  push_opaque(&value, 1, &mut cells).ok_or_else(|| wrong(record.ctx(), "volume", "a VolumeId or null"))?;
  Ok(Some(VolumeId([cells[0]])))
}

pub(super) fn queued(record: &Object<'_>) -> rquickjs::Result<DescriptorQueueRequest> {
  let value: Value<'_> = record.get("flags")?;
  let expected = || wrong(record.ctx(), "flags", "four booleans");
  let array = value.as_array().filter(|array| array.len() == 4).ok_or_else(expected)?;
  let mut flags = [false; 4];
  for (index, flag) in flags.iter_mut().enumerate() {
    *flag = array.get::<Value<'_>>(index)?.as_bool().ok_or_else(expected)?;
  }
  Ok(DescriptorQueueRequest {
    descriptor: identity(record)?,
    mode: word_field(record, "mode")?,
    dword24: word_field(record, "dword24")?,
    volume: volume(record)?,
    dword32: word_field(record, "dword32")?,
    flags,
  })
}

pub(super) fn object_component_spatial(record: &Object<'_>) -> rquickjs::Result<ObjectComponentSpatialDescriptor> {
  let ctx = record.ctx();
  let scalar = |field| float32(&record.get(field)?).ok_or_else(|| wrong(ctx, field, "a finite float32"));
  let vector = |field| {
    let vector = read_vector3(ctx, field, &record.get(field)?)?;
    if ![vector.x, vector.y, vector.z].into_iter().all(f32::is_finite) {
      return Err(wrong(ctx, field, "a Vector3 with finite float32 lanes"));
    }
    Ok(vector)
  };
  Ok(ObjectComponentSpatialDescriptor {
    mode: byte_field(record, "mode")?,
    config_key: word_field(record, "configKey")?,
    anchor: entity_field(record, "anchor")?,
    position: vector("position")?,
    secondary_entity: entity_field(record, "secondaryEntity")?,
    float_38: scalar("float38")?,
    float_4c: scalar("float4c")?,
    float_50: scalar("float50")?,
    float_54: scalar("float54")?,
    vector_58: vector("vector58")?,
  })
}

pub(super) fn task_slot(record: &Object<'_>) -> rquickjs::Result<TaskSlotTarget> {
  let ctx = record.ctx();
  let mode = word_field(record, "mode")?;
  match mode {
    0 => Ok(TaskSlotTarget::Clear),
    1 => {
      let entity: Value<'_> = record.get("entity")?;
      let mut cells = Cells::new();
      if entity.is_null() || entity.is_undefined() || push_opaque(&entity, 2, &mut cells).is_none() {
        return Err(wrong(ctx, "entity", "an Entity"));
      }
      Ok(TaskSlotTarget::Entity(Entity([cells[0], cells[1]])))
    }
    2 | 3 => Ok(TaskSlotTarget::Position {
      mode: if mode == 2 {
        TaskSlotPositionMode::Mode2
      } else {
        TaskSlotPositionMode::Mode3
      },
      position: read_vector3(ctx, "position", &record.get("position")?)?,
    }),
    _ => Err(wrong(ctx, "mode", "0, 1, 2 or 3")),
  }
}
