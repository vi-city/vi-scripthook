use rquickjs::{BigInt, Ctx, Object, Value};
use vi_natives::EmergentEntryData;

use super::vector3_object;

pub(super) fn from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let entry = EmergentEntryData::from_cells(std::array::from_fn(|index| cells[index]));
  let result = Object::new(ctx.clone())?;
  result.set("position", vector3_object(ctx, entry.position())?)?;
  result.set("headingDegrees", entry.heading_degrees())?;
  result.set("word20", entry.word_20())?;
  result.set("word24", BigInt::from_u64(ctx.clone(), entry.word_24())?)?;
  result.set("word32", BigInt::from_u64(ctx.clone(), entry.word_32())?)?;
  result.set("byte40", entry.byte_40())?;
  result.set("flags", entry.flags().to_vec())?;
  result.set("state", entry.state())?;
  result.set("durationSeconds", entry.duration_seconds())?;
  Ok(result.into_value())
}
