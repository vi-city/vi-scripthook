use rquickjs::{Array, BigInt, Ctx, Object, Value};
use vi_natives::{ScriptContextFlagGroup, ScriptContextSlotFlags};

use super::{Cells, packed_records::word_field, wrong};

pub(super) fn push_flags(ctx: &Ctx<'_>, name: &str, value: &Value<'_>, cells: &mut Cells) -> rquickjs::Result<()> {
  let record = value
    .as_object()
    .ok_or_else(|| wrong(ctx, name, "an object { flags, groups, extraFlags }"))?;
  let groups = record.get::<_, Value>("groups")?;
  let groups = groups
    .as_array()
    .filter(|array| array.len() == 3)
    .ok_or_else(|| wrong(ctx, "groups", "three flag groups"))?;
  let mut fields = [ScriptContextFlagGroup::default(); 3];
  for (index, field) in fields.iter_mut().enumerate() {
    let group = groups.get::<Value>(index)?;
    let group = group
      .as_object()
      .ok_or_else(|| wrong(ctx, "groups", "objects { flags64, flags32 }"))?;
    let flags64 = group.get::<_, Value>("flags64")?;
    let flags64 = flags64
      .into_big_int()
      .ok_or_else(|| wrong(ctx, "flags64", "a bigint"))?;
    *field = ScriptContextFlagGroup {
      flags64: flags64.to_i64()? as u64,
      flags32: word_field(group, "flags32")?,
    };
  }
  let flags = ScriptContextSlotFlags::new(word_field(record, "flags")?, fields, word_field(record, "extraFlags")?);
  cells.extend(flags.to_cells());
  Ok(())
}

pub(super) fn flags_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let flags = ScriptContextSlotFlags::from_cells(std::array::from_fn(|index| cells[index]));
  let groups = Array::new(ctx.clone())?;
  for (index, group) in flags.groups().into_iter().enumerate() {
    let fields = Object::new(ctx.clone())?;
    fields.set("flags64", BigInt::from_u64(ctx.clone(), group.flags64)?)?;
    fields.set("flags32", f64::from(group.flags32))?;
    groups.set(index, fields)?;
  }
  let record = Object::new(ctx.clone())?;
  record.set("flags", f64::from(flags.flags()))?;
  record.set("groups", groups)?;
  record.set("extraFlags", f64::from(flags.extra_flags()))?;
  Ok(record.into_value())
}
