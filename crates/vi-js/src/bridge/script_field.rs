use rquickjs::{Ctx, Exception, Value};
use vi_natives::script_field::{ActivityField, SUBMIT_SCRIPT_FIELD_REFERENCE, submit_activity_field};

use super::animation::unsigned32;

pub(super) fn handles(hash: u64) -> bool {
  hash == SUBMIT_SCRIPT_FIELD_REFERENCE
}

pub(super) fn signature(hash: u64) -> Option<String> {
  handles(hash).then(|| "(providerKey: number, flag: 0 | 1): void".to_owned())
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [key, flag] = args else {
    return Err(Exception::throw_type(
      ctx,
      "Expected a registered provider key and a flag index",
    ));
  };
  let key = unsigned32(key)
    .filter(|&key| key != 0)
    .ok_or_else(|| Exception::throw_type(ctx, "providerKey must be a nonzero hash32"))?;
  let field = match unsigned32(flag) {
    Some(0) => ActivityField::FirstFlag,
    Some(1) => ActivityField::SecondFlag,
    _ => return Err(Exception::throw_range(ctx, "flag must be 0 or 1")),
  };
  submit_activity_field(key, field).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  Ok(Value::new_undefined(ctx.clone()))
}
