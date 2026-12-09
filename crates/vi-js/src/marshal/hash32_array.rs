use rquickjs::{Ctx, Exception, Value};
use vi_natives::PackedHash32Array;

use super::{wide, wrong};

pub(crate) fn packed_hash32_array<'js>(
  ctx: &Ctx<'js>,
  name: &str,
  value: &Value<'js>,
) -> rquickjs::Result<PackedHash32Array> {
  let expected = || wrong(ctx, name, "an array of hashes");
  let array = value.as_array().ok_or_else(expected)?;
  let mut hashes = Vec::new();
  hashes
    .try_reserve_exact(array.len())
    .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  for index in 0..array.len() {
    hashes.push(wide(&array.get(index)?).ok_or_else(expected)? as u32);
  }
  PackedHash32Array::new(&hashes).map_err(|error| Exception::throw_message(ctx, &error.to_string()))
}
