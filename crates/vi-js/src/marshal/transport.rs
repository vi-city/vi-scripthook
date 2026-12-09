use std::ffi::CString;

use rquickjs::{Object, Value};
use vi_natives::{
  TransportEntryParameters,
  types::{Ped, Vehicle},
};

use super::{
  entity_field,
  input_records::optional_text,
  number,
  packed_records::{float32, word_field},
  read_vector3, wrong,
};

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<TransportEntryParameters<CString>> {
  let ctx = record.ctx();
  let read_pair = |field, expected| entity_field(record, field)?.ok_or_else(|| wrong(ctx, field, expected));
  let i32_field = |field| {
    number(&record.get(field)?)
      .filter(|n| n.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n))
      .map(|n| n as i32)
      .ok_or_else(|| wrong(ctx, field, "a signed 32-bit integer"))
  };
  let vector = |field| {
    let v = read_vector3(ctx, field, &record.get(field)?)?;
    if ![v.x, v.y, v.z].into_iter().all(f32::is_finite) {
      return Err(wrong(ctx, field, "a Vector3 with finite float32 lanes"));
    }
    Ok(v)
  };
  let field: Value<'_> = record.get("text")?;
  let array = field
    .as_array()
    .filter(|a| a.len() == 3)
    .ok_or_else(|| wrong(ctx, "text", "three strings or null entries"))?;
  let mut text = [None, None, None];
  for (index, value) in text.iter_mut().enumerate() {
    *value = optional_text(&array.get(index)?, "text")?;
  }

  Ok(TransportEntryParameters {
    text,
    ped: Ped(read_pair("ped", "a Ped")?.0),
    vehicle: Vehicle(read_pair("vehicle", "a Vehicle")?.0),
    target: entity_field(record, "target")?,
    target_bone: word_field(record, "targetBone")?,
    target_option: word_field(record, "targetOption")?,
    target_offset: vector("targetOffset")?,
    fallback_position: vector("fallbackPosition")?,
    speed: float32(&record.get("speed")?).ok_or_else(|| wrong(ctx, "speed", "a finite float32 value"))?,
    entry_flags: word_field(record, "entryFlags")?,
    seat_index: i32_field("seatIndex")?,
    timeout_ms: i32_field("timeoutMs")?,
  })
}
