use rquickjs::{Array, Ctx, Exception, TypedArray, Value};
use vi_natives::scoped_event::{ADVANCE_EVENT_CURSOR, advance_cursor};

use crate::marshal;

pub(crate) fn signature(hash: u64) -> Option<String> {
  (hash == ADVANCE_EVENT_CURSOR)
    .then_some("(eventCategory: number, cursor: number, capacity: number): [hasMore: boolean, cursor: number, eventTypes: Uint32Array]".to_owned())
}

pub(super) fn handles(hash: u64) -> bool {
  hash == ADVANCE_EVENT_CURSOR
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [category, cursor, capacity] = args else {
    return Err(Exception::throw_type(
      ctx,
      "Expected an event category, cursor and capacity",
    ));
  };
  let result = advance_cursor(
    integer(ctx, "eventCategory", category)?,
    integer(ctx, "cursor", cursor)?,
    integer(ctx, "capacity", capacity)?,
  )
  .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  let tuple = Array::new(ctx.clone())?;
  tuple.set(0, result.has_more)?;
  tuple.set(1, result.cursor)?;
  tuple.set(2, TypedArray::new(ctx.clone(), result.hashes)?)?;
  Ok(tuple.into_value())
}

fn integer(ctx: &Ctx<'_>, name: &str, value: &Value<'_>) -> rquickjs::Result<u32> {
  marshal::number(value)
    .filter(|value| (0.0..=f64::from(u32::MAX)).contains(value) && value.fract() == 0.0)
    .map(|value| value as u32)
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name} must be an unsigned 32-bit integer")))
}
