use rquickjs::{Array, Ctx, Value};

use super::{Left, Written};
use crate::marshal;

/// What a script gets of a call: the command's result, and what it wrote through references.
pub(super) fn finish<'js>(
  ctx: &Ctx<'js>,
  result: Option<Value<'js>>,
  left: Left<'_, 'js>,
) -> rquickjs::Result<Value<'js>> {
  let Left {
    slots,
    written,
    byte_buffers,
    mut snapshot,
  } = left;
  let undefined = Value::new_undefined(ctx.clone());
  if written.is_empty() {
    return Ok(result.unwrap_or(undefined));
  }
  for written in written {
    // The handler wrote that many bytes: what is above them in the cell is not the value's.
    if let Written::Slot { bytes, at, .. } = *written
      && bytes < 8
    {
      slots[at] &= (1 << (bytes * 8)) - 1;
    }
  }
  let written_count = written.len();
  let mut written = written.iter().map(|written| match *written {
    Written::Slot { kind, at, .. } => marshal::from_cells(ctx, kind, &slots[at..]),
    Written::ByteBuffer(index) => Ok(byte_buffers[index].clone().into_value()),
    Written::Managed => snapshot
      .take()
      .map_or_else(|| Ok(Value::new_null(ctx.clone())), |result| result.into_js(ctx)),
  });
  // The one value of a command that gives nothing else is that value, not an array of it.
  if result.is_none() && written_count == 1 {
    return written.next().unwrap_or(Ok(undefined));
  }
  let returned = Array::new(ctx.clone())?;
  for (index, value) in result.map(Ok).into_iter().chain(written).enumerate() {
    returned.set(index, value?)?;
  }
  Ok(returned.into_value())
}
