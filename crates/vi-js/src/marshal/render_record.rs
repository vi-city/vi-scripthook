use rquickjs::{Object, Value};
use vi_natives::RenderRecordParameters;

use super::{
  entity_field,
  packed_records::{byte_field, float32, word_field},
  read_vector3, wrong,
};

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<RenderRecordParameters> {
  let ctx = record.ctx();
  let vector = |field| {
    let vector = read_vector3(ctx, field, &record.get(field)?)?;
    if ![vector.x, vector.y, vector.z].into_iter().all(f32::is_finite) {
      return Err(wrong(ctx, field, "a Vector3 with finite float32 lanes"));
    }
    Ok(vector)
  };
  let scalar = |field| float32(&record.get(field)?).ok_or_else(|| wrong(ctx, field, "a finite float32 value"));
  let flag = |field| {
    let value: Value<'_> = record.get(field)?;
    value.as_bool().ok_or_else(|| wrong(ctx, field, "a boolean"))
  };

  let color: Value<'_> = record.get("color")?;
  let expected = || wrong(ctx, "color", "four finite float32 channels in RGBA order");
  let channels = color.as_array().filter(|array| array.len() == 4).ok_or_else(expected)?;
  let mut color = [0.0; 4];
  for (index, channel) in color.iter_mut().enumerate() {
    *channel = float32(&channels.get(index)?).ok_or_else(expected)?;
  }

  Ok(RenderRecordParameters {
    render_key: word_field(record, "renderKey")?,
    entity: entity_field(record, "entity")?,
    position: vector("position")?,
    direction: vector("direction")?,
    up: vector("up")?,
    size: vector("size")?,
    color,
    float_6c: scalar("float6c")?,
    float_70: scalar("float70")?,
    flag_74: flag("flag74")?,
    flag_75: flag("flag75")?,
    flag_76: flag("flag76")?,
    flag_77: flag("flag77")?,
    byte_79: byte_field(record, "byte79")?,
    byte_7a: byte_field(record, "byte7a")?,
  })
}
