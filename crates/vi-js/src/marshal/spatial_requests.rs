use rquickjs::{Object, Value};
use vi_natives::{EntityOrPositionSpatialRequest, SpatialCollectionRequest, VolumeLockRequest};

use super::{
  entity_field,
  packed_records::{byte_field, float32, word_field},
  read_vector3, words, wrong,
};

fn scalar(record: &Object<'_>, field: &str) -> rquickjs::Result<f32> {
  float32(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a finite float32 value"))
}

pub(super) fn entity_or_position(record: &Object<'_>) -> rquickjs::Result<EntityOrPositionSpatialRequest> {
  let ctx = record.ctx();
  Ok(EntityOrPositionSpatialRequest {
    entity: entity_field(record, "entity")?,
    position: read_vector3(ctx, "position", &record.get("position")?)?,
    duration_seconds: scalar(record, "durationSeconds")?,
    radius_preset: word_field(record, "radiusPreset")?,
    radius: scalar(record, "radius")?,
    byte40: byte_field(record, "byte40")?,
    byte48: byte_field(record, "byte48")?,
  })
}

pub(super) fn collection(record: &Object<'_>) -> rquickjs::Result<SpatialCollectionRequest<Vec<u32>>> {
  let ctx = record.ctx();
  Ok(SpatialCollectionRequest {
    entity: entity_field(record, "entity")?,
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
