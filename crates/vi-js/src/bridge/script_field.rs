use std::num::NonZeroU32;

use rquickjs::{Ctx, Exception, Object, Value};
use vi_natives::script_field::{
  ActivityField, FieldIdentity, FieldUpdate, LivestreamField, SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE,
  SUBMIT_SCRIPT_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE_MODE_2, TooltipCard, UiListMode,
  submit_activity_field, submit_by_id, submit_livestream_field, submit_tooltip_field,
};

use super::animation::unsigned32;

const FIELD_ID: &str =
  "{ fieldHash: number; fieldPath?: never } | { fieldPath: readonly [number, ...number[]]; fieldHash?: never }";

pub(super) fn handles(hash: u64) -> bool {
  matches!(
    hash,
    SUBMIT_SCRIPT_FIELD_REFERENCE
      | SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE
      | SUBMIT_UI_FIELD_REFERENCE
      | SUBMIT_UI_FIELD_REFERENCE_MODE_2
  )
}

pub(super) fn signature(hash: u64) -> Option<String> {
  let shortcut = match hash {
    SUBMIT_SCRIPT_FIELD_REFERENCE => "0 | 1",
    SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE => "0 | 1 | \"state\"",
    SUBMIT_UI_FIELD_REFERENCE | SUBMIT_UI_FIELD_REFERENCE_MODE_2 => "\"regular\" | \"sticky\"",
    _ => return None,
  };
  Some(format!("(providerKey: number, field: {shortcut} | {FIELD_ID}): void"))
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [key, field] = args else {
    return Err(Exception::throw_type(
      ctx,
      "Expected a registered provider key and a field selector",
    ));
  };
  let provider = unsigned32(key)
    .and_then(NonZeroU32::new)
    .ok_or_else(|| Exception::throw_type(ctx, "providerKey must be a nonzero hash32"))?;
  if let Some(field) = field.as_object() {
    let field = field_identity(ctx, provider, field)?;
    let update = match hash {
      SUBMIT_UI_FIELD_REFERENCE => FieldUpdate::List(UiListMode::Added),
      SUBMIT_UI_FIELD_REFERENCE_MODE_2 => FieldUpdate::List(UiListMode::Removed),
      _ => FieldUpdate::Value,
    };
    submit_by_id(field, update).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
    return Ok(Value::new_undefined(ctx.clone()));
  }
  let key = provider.get();
  let result = match hash {
    SUBMIT_SCRIPT_FIELD_REFERENCE => {
      let field = match unsigned32(field) {
        Some(0) => ActivityField::FirstFlag,
        Some(1) => ActivityField::SecondFlag,
        _ => return Err(Exception::throw_range(ctx, "flag must be 0 or 1")),
      };
      submit_activity_field(key, field)
    }
    SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE => submit_livestream_field(key, livestream_field(ctx, field)?),
    SUBMIT_UI_FIELD_REFERENCE => submit_tooltip_field(key, UiListMode::Added, tooltip_card(ctx, field)?),
    SUBMIT_UI_FIELD_REFERENCE_MODE_2 => submit_tooltip_field(key, UiListMode::Removed, tooltip_card(ctx, field)?),
    _ => return Err(Exception::throw_type(ctx, "Unknown script field notification")),
  };
  result.map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  Ok(Value::new_undefined(ctx.clone()))
}

fn field_identity(ctx: &Ctx<'_>, provider: NonZeroU32, field: &Object<'_>) -> rquickjs::Result<FieldIdentity> {
  let hash: Value<'_> = field.get("fieldHash")?;
  let path: Value<'_> = field.get("fieldPath")?;
  if path.is_undefined() {
    let hash = unsigned32(&hash)
      .and_then(NonZeroU32::new)
      .ok_or_else(|| Exception::throw_type(ctx, "fieldHash must be a nonzero hash32"))?;
    return Ok(FieldIdentity::new(provider, hash));
  }
  if !hash.is_undefined() {
    return Err(Exception::throw_type(ctx, "Pass either fieldHash or fieldPath"));
  }
  let path = path
    .as_array()
    .ok_or_else(|| Exception::throw_type(ctx, "fieldPath must be an array of property hashes"))?;
  let length = path.len();
  if !(1..=FieldIdentity::MAX_PATH).contains(&length) {
    return Err(Exception::throw_range(ctx, "fieldPath must have 1 to 47 elements"));
  }
  let mut segments = Vec::with_capacity(length);
  for index in 0..length {
    let segment = path.get::<Value<'_>>(index)?;
    segments.push(
      unsigned32(&segment)
        .and_then(NonZeroU32::new)
        .ok_or_else(|| Exception::throw_type(ctx, "fieldPath elements must be nonzero hash32 values"))?,
    );
  }
  FieldIdentity::from_path(provider, &segments)
    .ok_or_else(|| Exception::throw_range(ctx, "fieldPath hashes to an invalid field identity"))
}

fn livestream_field(ctx: &Ctx<'_>, value: &Value<'_>) -> rquickjs::Result<LivestreamField> {
  match unsigned32(value) {
    Some(0) => return Ok(LivestreamField::FirstFlag),
    Some(1) => return Ok(LivestreamField::SecondFlag),
    _ => {}
  }
  if let Some(name) = value.as_string()
    && name.to_string()? == "state"
  {
    return Ok(LivestreamField::State);
  }
  Err(Exception::throw_type(ctx, "field must be 0, 1, or \"state\""))
}

fn tooltip_card(ctx: &Ctx<'_>, value: &Value<'_>) -> rquickjs::Result<TooltipCard> {
  if let Some(name) = value.as_string() {
    match name.to_string()?.as_str() {
      "regular" => return Ok(TooltipCard::Regular),
      "sticky" => return Ok(TooltipCard::Sticky),
      _ => {}
    }
  }
  Err(Exception::throw_type(ctx, "card must be \"regular\" or \"sticky\""))
}
