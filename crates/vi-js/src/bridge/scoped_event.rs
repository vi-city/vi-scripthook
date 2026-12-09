use rquickjs::{Array, Ctx, Exception, Object, TypedArray, Value};
use vi_natives::{
  NativeInfo,
  scoped_event::{
    ADVANCE_EVENT_CURSOR, DISPATCH_SCOPED_EVENT, ENQUEUE_TYPED_EVENT, EventPayload, ReferenceValue,
    TRIGGER_NETWORK_SCRIPT_EVENT, advance_cursor, dispatch, enqueue, trigger_network_script_event,
  },
};

use crate::marshal;

const PREPARE_EVENT_LIST: u64 = 0x4566_E7F7_29CA_9638;
const REGISTER_SUBSCRIPTION: u64 = 0xC148_E399_94ED_217E;

pub(crate) fn signature(hash: u64) -> Option<String> {
  let signature = match hash {
    ADVANCE_EVENT_CURSOR => {
      "(eventCategory: number, cursor: number, capacity: number): [hasMore: boolean, cursor: number, eventTypes: Uint32Array]"
    }
    DISPATCH_SCOPED_EVENT => {
      "(eventCategory: number, eventIndex: number): [status: number, payload: { bytes: Uint8Array; reference: { offset: number; value: string | Uint32Array | BigUint64Array | null } | null } | null]"
    }
    ENQUEUE_TYPED_EVENT | TRIGGER_NETWORK_SCRIPT_EVENT => "(eventTypeHash: number, payload: Uint8Array): void",
    PREPARE_EVENT_LIST => "(eventCategory: number): number",
    _ => return None,
  };
  Some(signature.to_owned())
}

pub(super) fn handles(hash: u64) -> bool {
  matches!(
    hash,
    ADVANCE_EVENT_CURSOR | DISPATCH_SCOPED_EVENT | ENQUEUE_TYPED_EVENT | TRIGGER_NETWORK_SCRIPT_EVENT
  )
}

pub(super) fn prepares_event_list(hash: u64) -> bool {
  matches!(hash, PREPARE_EVENT_LIST | REGISTER_SUBSCRIPTION)
}

pub(super) fn prepare<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: &[Value<'js>],
) -> rquickjs::Result<Value<'js>> {
  let Some(category) = args.first() else {
    return super::call(ctx, native, args);
  };
  let category = integer(ctx, "eventCategory", category)?;
  // 0x14124C9C0 indexes the subscription lists by category. The context has nine lists at +0..+144.
  if vi_core::scoped_event::Registry::for_category(category).is_none() {
    return Err(Exception::throw_range(ctx, "Event category must be between 0 and 8"));
  }
  super::call(ctx, native, args)
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  if matches!(hash, ENQUEUE_TYPED_EVENT | TRIGGER_NETWORK_SCRIPT_EVENT) {
    return enqueue_event(ctx, hash, args);
  }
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

fn enqueue_event<'js>(ctx: &Ctx<'js>, native: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [hash, payload] = args else {
    return Err(Exception::throw_type(ctx, "Expected an event type hash and payload"));
  };
  let hash = integer(ctx, "eventTypeHash", hash)?;
  let payload = TypedArray::<u8>::from_value(payload.clone())
    .map_err(|_| Exception::throw_type(ctx, "payload must be a Uint8Array"))?;
  let mut record = [0; vi_core::scoped_event::payload::MAX_BYTES];
  // SAFETY: we copy the typed array before calling the host or running any JavaScript.
  let bytes = unsafe { payload.as_bytes() }.ok_or_else(|| Exception::throw_type(ctx, "payload is detached"))?;
  let Some(record) = record.get_mut(..bytes.len()) else {
    return Err(Exception::throw_range(
      ctx,
      "payload exceeds the script event queue's capacity",
    ));
  };
  record.copy_from_slice(bytes);
  let result = if native == TRIGGER_NETWORK_SCRIPT_EVENT {
    trigger_network_script_event(hash, record)
  } else {
    enqueue(hash, record)
  };
  result.map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  Ok(Value::new_undefined(ctx.clone()))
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
