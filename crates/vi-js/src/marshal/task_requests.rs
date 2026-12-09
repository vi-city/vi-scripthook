use rquickjs::Object;
use vi_natives::{IkPointAtParameters, MeleeTaskParameters, types::Ped};

use super::{
  dword_tuple, entity_field,
  packed_records::{byte_field, word_field},
  read_vector3, wrong,
};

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
