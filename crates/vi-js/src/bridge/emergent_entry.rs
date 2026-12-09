use rquickjs::{Ctx, Exception, Value};
use vi_natives::{INDEXED_EMERGENT_ENTRY, with_emergent_entry};

use crate::marshal;

pub(super) struct Selection {
  table_key: i32,
  index: i32,
}

pub(super) fn selection(ctx: &Ctx<'_>, hash: u64, args: &[Value<'_>]) -> rquickjs::Result<Option<Selection>> {
  if hash != INDEXED_EMERGENT_ENTRY {
    return Ok(None);
  }
  let read = |at: usize, name| {
    args
      .get(at)
      .and_then(marshal::number)
      .filter(|value| value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(value))
      .map(|value| value as i32)
      .ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected a signed 32-bit integer")))
  };
  Ok(Some(Selection {
    table_key: read(0, "tableKey")?,
    index: read(1, "entryIndex")?,
  }))
}

pub(super) fn with_selection(ctx: &Ctx<'_>, selected: Option<Selection>, call: impl FnOnce()) -> rquickjs::Result<()> {
  if let Some(selected) = selected {
    with_emergent_entry(selected.table_key, selected.index, call)
      .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  } else {
    call();
  }
  Ok(())
}
