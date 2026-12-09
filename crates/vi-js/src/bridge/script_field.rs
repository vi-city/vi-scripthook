use rquickjs::{Ctx, Exception, Value};
use vi_natives::script_field::{
  ActivityField, LivestreamField, SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE, SUBMIT_SCRIPT_FIELD_REFERENCE,
  SUBMIT_UI_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE_MODE_2, TooltipCard, UiListMode, submit_activity_field,
  submit_livestream_field, submit_tooltip_field,
};

use super::animation::unsigned32;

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
  let signature = match hash {
    SUBMIT_SCRIPT_FIELD_REFERENCE => "(providerKey: number, flag: 0 | 1): void",
    SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE => "(providerKey: number, field: 0 | 1 | \"state\"): void",
    SUBMIT_UI_FIELD_REFERENCE | SUBMIT_UI_FIELD_REFERENCE_MODE_2 => {
      "(providerKey: number, card: \"regular\" | \"sticky\"): void"
    }
    _ => return None,
  };
  Some(signature.to_owned())
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [key, field] = args else {
    return Err(Exception::throw_type(
      ctx,
      "Expected a registered provider key and a field selector",
    ));
  };
  let key = unsigned32(key)
    .filter(|&key| key != 0)
    .ok_or_else(|| Exception::throw_type(ctx, "providerKey must be a nonzero hash32"))?;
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
