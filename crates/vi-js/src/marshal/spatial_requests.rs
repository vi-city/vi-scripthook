use rquickjs::{Object, Value};
use vi_natives::{EntityOrPositionSpatialRequest, SpatialCollectionRequest, VolumeLockRequest, types::Entity};

use super::{
  Cells,
  packed_records::{float32, word_field},
  push_opaque, read_vector3, words, wrong,
};

fn entity(record: &Object<'_>) -> rquickjs::Result<Option<Entity>> {
  let value: Value<'_> = record.get("entity")?;
  if value.is_null() {
    return Ok(None);
  }
  let mut cells = Cells::new();
  if value.is_undefined() || push_opaque(&value, 2, &mut cells).is_none() {
    return Err(wrong(record.ctx(), "entity", "an Entity or null"));
  }
  Ok(Some(Entity([cells[0], cells[1]])))
}

fn scalar(record: &Object<'_>, field: &str) -> rquickjs::Result<f32> {
  float32(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a finite float32 value"))
}

pub(super) fn entity_or_position(record: &Object<'_>) -> rquickjs::Result<EntityOrPositionSpatialRequest> {
  let ctx = record.ctx();
  let byte = |field| u8::try_from(word_field(record, field)?).map_err(|_| wrong(ctx, field, "an unsigned byte"));
  Ok(EntityOrPositionSpatialRequest {
    entity: entity(record)?,
    position: read_vector3(ctx, "position", &record.get("position")?)?,
    duration_seconds: scalar(record, "durationSeconds")?,
    radius_preset: word_field(record, "radiusPreset")?,
    radius: scalar(record, "radius")?,
    byte40: byte("byte40")?,
    byte48: byte("byte48")?,
  })
}

pub(super) fn collection(record: &Object<'_>) -> rquickjs::Result<SpatialCollectionRequest<Vec<u32>>> {
  let ctx = record.ctx();
  Ok(SpatialCollectionRequest {
    entity: entity(record)?,
    position: read_vector3(ctx, "position", &record.get("position")?)?,
    radius: scalar(record, "radius")?,
    flags: u16::try_from(word_field(record, "flags")?)
      .map_err(|_| wrong(ctx, "flags", "an unsigned 16-bit integer"))?,
    group_keys: words(record, "groupKeys", SpatialCollectionRequest::<Vec<u32>>::GROUP_LIMIT)?,
    override_keys: words(
      record,
      "overrideKeys",
      SpatialCollectionRequest::<Vec<u32>>::OVERRIDE_LIMIT,
    )?,
  })
}

pub(super) fn volume_lock(record: &Object<'_>) -> rquickjs::Result<VolumeLockRequest<Vec<u32>>> {
  let value: Value<'_> = record.get("collection")?;
  let nested = value
    .as_object()
    .ok_or_else(|| wrong(record.ctx(), "collection", "a SpatialCollectionRequest"))?;
  Ok(VolumeLockRequest {
    collection: collection(nested)?,
    dword48: word_field(record, "dword48")?,
    dword72: word_field(record, "dword72")?,
  })
}
