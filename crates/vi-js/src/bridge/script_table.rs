use rquickjs::{Coerced, Ctx, Exception, FromJs, TypedArray, Value};
use vi_natives::script_table::{
  COPY_SCRIPT_TABLE_ENTRY, COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE, copy_script_table_entry,
  copy_script_table_entry_if_available,
};

use crate::marshal;

const PARAMETERS: &str = "(tableKey: bigint, index: number, componentHash: bigint)";

pub(crate) fn signature(hash: u64) -> Option<String> {
  let result = match hash {
    COPY_SCRIPT_TABLE_ENTRY => "Uint8Array",
    COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE => "Uint8Array | null",
    _ => return None,
  };
  Some(format!("{PARAMETERS}: {result}"))
}

pub(super) fn handles(hash: u64) -> bool {
  matches!(hash, COPY_SCRIPT_TABLE_ENTRY | COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE)
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [table, index, component] = args else {
    return Err(Exception::throw_type(ctx, &format!("Expected {PARAMETERS}")));
  };
  let key = bigint(ctx, "tableKey", table)?;
  let component = bigint(ctx, "componentHash", component)?;
  let index = marshal::number(index)
    .filter(|n| (0.0..=f64::from(i32::MAX)).contains(n) && n.fract() == 0.0)
    .ok_or_else(|| Exception::throw_type(ctx, "index must be a nonnegative signed 32-bit integer"))?
    as u32;
  let result = if hash == COPY_SCRIPT_TABLE_ENTRY {
    copy_script_table_entry(key, index, component).map(Some)
  } else {
    copy_script_table_entry_if_available(key, index, component)
  };
  match result.map_err(|error| Exception::throw_message(ctx, &error.to_string()))? {
    Some(bytes) => Ok(TypedArray::new(ctx.clone(), bytes)?.into_value()),
    None => Ok(Value::new_null(ctx.clone())),
  }
}

fn bigint(ctx: &Ctx<'_>, field: &str, value: &Value<'_>) -> rquickjs::Result<u64> {
  if value.is_big_int() {
    // Conversion of a primitive BigInt preserves its full width, including out-of-range values.
    let decimal = Coerced::<String>::from_js(value.ctx(), value.clone())?;
    if let Ok(bits) = decimal.0.parse() {
      return Ok(bits);
    }
  }
  Err(Exception::throw_type(
    ctx,
    &format!("{field} must be an unsigned 64-bit bigint"),
  ))
}
