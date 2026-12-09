use rquickjs::{Array, Ctx, Exception, Object, TypedArray, Value};
use vi_natives::scoped_event::{
  ADVANCE_EVENT_CURSOR, DISPATCH_SCOPED_EVENT, EventPayload, ReferenceValue, advance_cursor, dispatch,
};

use crate::marshal;

pub(crate) fn signature(hash: u64) -> Option<String> {
  let signature = match hash {
    ADVANCE_EVENT_CURSOR => {
      "(eventCategory: number, cursor: number, capacity: number): [hasMore: boolean, cursor: number, eventTypes: Uint32Array]"
    }
    DISPATCH_SCOPED_EVENT => {
      "(eventCategory: number, eventIndex: number): [status: number, payload: { bytes: Uint8Array; reference: { offset: number; value: string | Uint32Array | BigUint64Array | null } | null } | null]"
    }
    _ => return None,
  };
  Some(signature.to_owned())
}

pub(super) fn handles(hash: u64) -> bool {
  matches!(hash, ADVANCE_EVENT_CURSOR | DISPATCH_SCOPED_EVENT)
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  if hash == DISPATCH_SCOPED_EVENT {
    return dispatch_event(ctx, args);
  }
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

fn dispatch_event<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [category, index] = args else {
    return Err(Exception::throw_type(ctx, "Expected an event category and event index"));
  };
  let result = dispatch(
    integer(ctx, "eventCategory", category)?,
    integer(ctx, "eventIndex", index)?,
  )
  .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  let output = Array::new(ctx.clone())?;
  output.set(0, result.status)?;
  output.set(1, encode_payload(ctx, result.payload)?)?;
  Ok(output.into_value())
}

fn encode_payload<'js>(ctx: &Ctx<'js>, payload: Option<EventPayload>) -> rquickjs::Result<Value<'js>> {
  let Some(payload) = payload else {
    return Ok(Value::new_null(ctx.clone()));
  };
  let data = Object::new(ctx.clone())?;
  data.set("bytes", TypedArray::new(ctx.clone(), payload.bytes)?)?;
  if let Some(reference) = payload.reference {
    let field = Object::new(ctx.clone())?;
    field.set("offset", reference.offset)?;
    match reference.value {
      Some(ReferenceValue::Text(text)) => field.set("value", text)?,
      Some(ReferenceValue::Dwords(words)) => field.set("value", TypedArray::new(ctx.clone(), words)?)?,
      Some(ReferenceValue::Qwords(words)) => field.set("value", TypedArray::new(ctx.clone(), words)?)?,
      None => field.set("value", Value::new_null(ctx.clone()))?,
    }
    data.set("reference", field)?;
  } else {
    data.set("reference", Value::new_null(ctx.clone()))?;
  }
  Ok(data.into_value())
}

fn integer(ctx: &Ctx<'_>, name: &str, value: &Value<'_>) -> rquickjs::Result<u32> {
  marshal::number(value)
    .filter(|value| (0.0..=f64::from(u32::MAX)).contains(value) && value.fract() == 0.0)
    .map(|value| value as u32)
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name} must be an unsigned 32-bit integer")))
}
