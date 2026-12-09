use rquickjs::{Array, Ctx, Object, Value};
use vi_natives::{TaggedParameterKind, TaggedParameterRecord};

use super::{Cells, dword, wrong};

pub(super) fn push_record(ctx: &Ctx<'_>, name: &str, value: &Value<'_>, cells: &mut Cells) -> rquickjs::Result<()> {
  let kind = dword(value)
    .and_then(|code| u8::try_from(code).ok())
    .and_then(TaggedParameterKind::from_code)
    .ok_or_else(|| wrong(ctx, name, "a tagged parameter kind (7, 8 or 10 through 15)"))?;
  cells.extend(TaggedParameterRecord::new(kind).to_cells());
  Ok(())
}

pub(super) fn from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let record = TaggedParameterRecord::from_cells(std::array::from_fn(|index| cells[index]))
    .ok_or_else(|| wrong(ctx, "recordType", "a recognized tagged parameter descriptor"))?;
  let words = Array::new(ctx.clone())?;
  for (index, word) in record.words().enumerate() {
    words.set(index, f64::from(word))?;
  }
  let result = Object::new(ctx.clone())?;
  result.set("kind", record.kind() as u8)?;
  result.set("words", words)?;
  Ok(result.into_value())
}
