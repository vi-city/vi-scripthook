use rquickjs::{Array, Ctx, Object, Value};
use vi_natives::{
  IkPointAtParameters, ItemInteractionStartParameters, MeleeTaskParameters, SpecialAbilityParameters, types::Ped,
};

use super::{
  Cells, dword_tuple, entity_field,
  packed_records::{byte_field, float32, word_field},
  read_vector3, wrong,
};

pub(super) fn special_ability(record: &Object<'_>) -> rquickjs::Result<SpecialAbilityParameters> {
  let get = |field| float32(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a finite float32 value"));
  Ok(SpecialAbilityParameters([
    get("float0")?,
    get("float4")?,
    get("float8")?,
  ]))
}

pub(super) fn melee(record: &Object<'_>) -> rquickjs::Result<MeleeTaskParameters> {
  let actor = entity_field(record, "actor")?.ok_or_else(|| wrong(record.ctx(), "actor", "a Ped"))?;
  Ok(MeleeTaskParameters {
    actor: Ped(actor.0),
    target: entity_field(record, "target")?,
    mode: byte_field(record, "mode")?,
    byte33: byte_field(record, "byte33")?,
    byte34: byte_field(record, "byte34")?,
    profile_key: word_field(record, "profileKey")?,
    dword40: word_field(record, "dword40")?,
    fields: dword_tuple(record, "fields")?,
    flags: word_field(record, "flags")?,
  })
}

pub(super) fn point_at(record: &Object<'_>) -> rquickjs::Result<IkPointAtParameters> {
  Ok(IkPointAtParameters {
    mode: byte_field(record, "mode")?,
    target_position: read_vector3(record.ctx(), "targetPosition", &record.get("targetPosition")?)?,
    target: entity_field(record, "target")?,
    dword48: word_field(record, "dword48")?,
    dword52: word_field(record, "dword52")?,
    dword56: word_field(record, "dword56")?,
    byte60: byte_field(record, "byte60")?,
    byte64: byte_field(record, "byte64")?,
    dword68: word_field(record, "dword68")?,
    dword72: word_field(record, "dword72")?,
  })
}

pub(super) fn push_item_interaction(
  ctx: &Ctx<'_>,
  name: &str,
  given: &Value<'_>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let record = given
    .as_object()
    .ok_or_else(|| wrong(ctx, name, "an ItemInteractionStartParameters object"))?;
  let options = dword_tuple::<5>(record, "options")?;
  let mut bytes = [0; 5];
  for (byte, value) in bytes.iter_mut().zip(options) {
    *byte = u8::try_from(value).map_err(|_| wrong(ctx, "options", "five unsigned bytes"))?;
  }
  let data = ItemInteractionStartParameters::new(
    word_field(record, "interactionKey")?,
    word_field(record, "cachedInteractionId")?,
    word_field(record, "dword12")?,
    word_field(record, "dword52")?,
    bytes,
  );
  cells.extend(data.to_cells());
  Ok(())
}

pub(super) fn item_interaction_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let data = ItemInteractionStartParameters::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("interactionKey", f64::from(data.interaction_key()))?;
  record.set("cachedInteractionId", f64::from(data.cached_interaction_id()))?;
  record.set("dword12", f64::from(data.dword12()))?;
  record.set("dword52", f64::from(data.dword52()))?;
  let options = Array::new(ctx.clone())?;
  for (index, byte) in data.options().into_iter().enumerate() {
    options.set(index, byte)?;
  }
  record.set("options", options)?;
  Ok(record.into_value())
}
