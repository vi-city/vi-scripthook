//! Script values to the cells a command takes, and back.
//!
//! | The prototype's type                        | In a script                                               |
//! | ------------------------------------------- | --------------------------------------------------------- |
//! | bool                                        | boolean                                                   |
//! | a whole number to 32 bits, float, hash32    | number                                                    |
//! | a whole number of 64 bits, hash64, cell     | bigint (a number is taken too)                            |
//! | vector2, vector3, vector4 and quaternion    | `{ x, y }`, `{ x, y, z }`, `{ x, y, z, w }`               |
//! | keyedRecordState                           | `{ first, second, flags }`                                |
//! | scopedPlacement                            | output object `{ position, heading }`                    |
//! | volumeComponent30Data                      | output object `{ position, key, status }`                |
//! | pedInteractionTask                         | output object `{ entity, guid, stateValue }`             |
//! | interactionTargetState                     | output object `{ entity, relativePosition, position }`   |
//! | keyedRecordData                             | output object `{ position, typeHash }`                  |
//! | uiQueueMessage                              | output object `{ eventHash, detail }`                   |
//! | sharedState24                               | output object `{ dword0, dword4, dword8 }`                |
//! | spatialContextPositions                     | pair of vectors `{ primary, secondary }`                 |
//! | vmString                                    | string                                                    |
//! | managedCancellationToken                    | `AbortSignal` or `null`: `bridge` passes it, not this      |
//! | any other (ped, blip, inventoryId, a record) | string of 16 hex digits a cell, as a command gave it;     |
//! |                                             | `null` for one of two cells or more that is all zero      |

mod descriptors;
mod emergent_entry;
mod hash32_array;
mod input_records;
mod packed_records;
mod physical_attachment;
mod render_record;
mod scoped_options;
mod scoped_query;
mod script_context;
mod shape_tests;
mod spatial_record_query;
mod spatial_requests;
mod tagged_parameter;
mod task_requests;
mod transport;

use std::ffi::CString;

pub(super) use hash32_array::packed_hash32_array;
pub(super) use input_records::ParsedInputRecord;
use rquickjs::{Array, BigInt, Ctx, Exception, Object, Value};
pub(super) use shape_tests::shape_test_entity_list;
use smallvec::SmallVec;
use vi_core::call::{Vector2, Vector3, Vector4};
use vi_natives::{
  InteractionTargetState, KeyCodeInfo, KeyedRecordData, KeyedRecordState, PedInteractionTask, ScopedPlacement,
  SharedState24, SpatialContextPositions, UiQueueMessage, VolumeComponent30Data, WorldSample, signature::Value as Kind,
};

use crate::math;

/// The cells of a call. Nearly every command takes fewer than these hold in place, so a call asks the heap for none.
pub type Cells = SmallVec<[u64; 16]>;

const HEX_DIGITS: usize = 16;
const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn wrong<'js>(ctx: &Ctx<'js>, name: &str, expected: &str) -> rquickjs::Error {
  Exception::throw_type(ctx, &format!("{name}: expected {expected}"))
}

pub(crate) fn number(value: &Value<'_>) -> Option<f64> {
  value.as_number().filter(|number| number.is_finite())
}

pub(super) fn native_string(ctx: &Ctx<'_>, name: &str, value: Option<&Value<'_>>) -> rquickjs::Result<CString> {
  value
    .and_then(Value::as_string)
    .and_then(|text| text.to_string().ok())
    .and_then(|text| CString::new(text).ok())
    .ok_or_else(|| wrong(ctx, name, "a string"))
}

/// A whole cell: a bigint's low 64 bits, or a number that is a whole one.
pub(crate) fn wide(value: &Value<'_>) -> Option<u64> {
  if let Some(big) = value.clone().into_big_int() {
    return big.to_i64().ok().map(|bits| bits as u64);
  }
  number(value)
    .filter(|number| number.fract() == 0.0)
    .map(|number| number as i64 as u64)
}

/// A whole number in the low `bits` of a cell: one too large wraps, as it would in the game's own scripts.
fn narrow(value: &Value<'_>, bits: u8, signed: bool) -> Option<u64> {
  let whole = number(value)? as i64;
  let spare = 64 - u32::from(bits);
  Some(if signed {
    ((whole << spare) >> spare) as u64
  } else {
    (whole as u64) << spare >> spare
  })
}

pub(crate) fn lanes<const N: usize>(value: &Value<'_>, names: [&str; N]) -> Option<[f32; N]> {
  let object = value.as_object()?;
  let mut lanes = [0.0; N];
  for (lane, name) in lanes.iter_mut().zip(names) {
    *lane = object.get::<_, f64>(name).ok()? as f32;
  }
  Some(lanes)
}

/// Adds the cells of a value a script only carries, from the hex digits a command gave for it. Nothing is added
/// when they are not that.
fn push_opaque(value: &Value<'_>, count: usize, cells: &mut Cells) -> Option<()> {
  if count >= 2 && (value.is_null() || value.is_undefined()) {
    cells.extend(std::iter::repeat_n(0, count));
    return Some(());
  }
  let text = value.as_string()?.to_string().ok()?;
  if text.len() != count * HEX_DIGITS || !text.is_ascii() {
    return None;
  }
  let before = cells.len();
  for digits in text.as_bytes().chunks_exact(HEX_DIGITS) {
    let cell = std::str::from_utf8(digits)
      .ok()
      .and_then(|digits| u64::from_str_radix(digits, 16).ok());
    let Some(cell) = cell else {
      cells.truncate(before);
      return None;
    };
    cells.push(cell);
  }
  Some(())
}

/// Adds the cells of `value` to `cells`: as many as the kind takes.
pub fn push_cells<'js>(
  ctx: &Ctx<'js>,
  name: &str,
  kind: Kind,
  value: &Value<'js>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let mut one = |cell: Option<u64>, expected| {
    cells.push(cell.ok_or_else(|| wrong(ctx, name, expected))?);
    Ok(())
  };
  match kind {
    Kind::Bool => one(value.as_bool().map(u64::from), "a boolean"),
    Kind::Int { bits: 64, .. } | Kind::Hash { wide: true } | Kind::Raw => {
      one(wide(value), "a bigint or a whole number")
    }
    Kind::Int { bits, signed } => one(narrow(value, bits, signed), "a number"),
    Kind::Float => one(
      number(value).map(|number| u64::from((number as f32).to_bits())),
      "a number",
    ),
    Kind::Hash { wide: false } => one(wide(value).map(|hash| hash & 0xFFFF_FFFF), "a number"),
    Kind::Vector2 => one(
      lanes(value, ["x", "y"]).map(|[x, y]| Vector2 { x, y }.to_cell()),
      "an object { x, y }",
    ),
    Kind::Vector3 => {
      cells.extend(read_vector3(ctx, name, value)?.to_cells());
      Ok(())
    }
    Kind::Vector4 => {
      let vector = lanes(value, ["x", "y", "z", "w"]).ok_or_else(|| wrong(ctx, name, "an object { x, y, z, w }"))?;
      let [x, y, z, w] = vector;
      cells.extend(Vector4 { x, y, z, w }.to_cells());
      Ok(())
    }
    Kind::KeyedRecordState => {
      let record = value
        .as_object()
        .ok_or_else(|| wrong(ctx, name, "an object { first, second, flags }"))?;
      let state = KeyedRecordState {
        first: record.get("first")?,
        second: record.get("second")?,
        flags: record.get("flags")?,
      };
      cells.extend(state.to_cells());
      Ok(())
    }
    // `bridge` passes a token itself: it is no cells a script has.
    Kind::CancellationToken => one(None, "an AbortSignal or null"),
    Kind::SpatialContextPositions => packed_records::push_spatial_context_positions(ctx, name, value, cells),
    Kind::Dwords { count, .. } => push_dwords(ctx, name, value, usize::from(count), cells),
    Kind::CameraStateRecord => packed_records::push_camera_state(ctx, name, value, cells),
    Kind::SkyCameraSwitchParameters => packed_records::push_sky_camera_switch(ctx, name, value, cells),
    Kind::EventStartData => packed_records::push_event_start(ctx, name, value, cells),
    Kind::ItemInteractionStartParameters => task_requests::push_item_interaction(ctx, name, value, cells),
    Kind::ScriptContextSlotFlags => script_context::push_flags(ctx, name, value, cells),
    Kind::TaggedParameterRecord => tagged_parameter::push_record(ctx, name, value, cells),
    Kind::ScopedPlacement
    | Kind::VolumeComponent30Data
    | Kind::PedInteractionTask
    | Kind::InteractionTargetState
    | Kind::KeyedRecordData
    | Kind::ScopedRecordQueryResult
    | Kind::KeyCodeInfo
    | Kind::UiQueueMessage
    | Kind::SharedState24
    | Kind::WorldSample
    | Kind::EmergentEntryData => Err(Exception::throw_type(
      ctx,
      &format!("{name}: this record is output-only"),
    )),
    Kind::Opaque { name: ty, cells: count } => {
      let count = usize::from(count);
      push_opaque(value, count, cells).ok_or_else(|| {
        let expected = format!(
          "a value of the type {ty} ({} hex digits){}",
          count * HEX_DIGITS,
          if count >= 2 { " or null" } else { "" }
        );
        wrong(ctx, name, &expected)
      })
    }
  }
}

/// The value in the first cells of `cells`: as many as the kind takes.
pub fn from_cells<'js>(ctx: &Ctx<'js>, kind: Kind, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let first = cells[0];
  let pair = || [first, cells[1]];
  Ok(match kind {
    Kind::Bool => Value::new_bool(ctx.clone(), first != 0),
    Kind::Int { bits: 64, signed: true } => BigInt::from_i64(ctx.clone(), first as i64)?.into_value(),
    Kind::Int { bits: 64, .. } | Kind::Hash { wide: true } | Kind::Raw => {
      BigInt::from_u64(ctx.clone(), first)?.into_value()
    }
    Kind::Int { bits, signed } => {
      let spare = 64 - u32::from(bits);
      if signed {
        Value::new_int(ctx.clone(), (((first as i64) << spare) >> spare) as i32)
      } else {
        Value::new_number(ctx.clone(), f64::from((first << spare >> spare) as u32))
      }
    }
    Kind::Float => Value::new_float(ctx.clone(), f64::from(f32::from_bits(first as u32))),
    Kind::Hash { wide: false } => Value::new_number(ctx.clone(), f64::from(first as u32)),
    Kind::Vector2 => {
      let vector = Vector2::from_cell(first);
      math::vector2(ctx, [vector.x, vector.y])?
    }
    Kind::Vector3 => vector3_object(ctx, Vector3::from_cells(pair()))?,
    Kind::Vector4 => {
      let vector = Vector4::from_cells(pair());
      object(
        ctx,
        &[("x", vector.x), ("y", vector.y), ("z", vector.z), ("w", vector.w)],
      )?
    }
    Kind::KeyedRecordState => {
      let state = KeyedRecordState::from_cells(pair());
      let record = Object::new(ctx.clone())?;
      record.set("first", f64::from(state.first))?;
      record.set("second", f64::from(state.second))?;
      record.set("flags", f64::from(state.flags))?;
      record.into_value()
    }
    Kind::ScopedPlacement => {
      let placement = ScopedPlacement::from_cells(std::array::from_fn(|index| cells[index]));
      let record = Object::new(ctx.clone())?;
      record.set("position", vector3_object(ctx, placement.position())?)?;
      record.set("heading", f64::from(placement.heading()))?;
      record.into_value()
    }
    Kind::VolumeComponent30Data => {
      let data = VolumeComponent30Data::from_cells(std::array::from_fn(|index| cells[index]));
      let record = Object::new(ctx.clone())?;
      record.set("position", vector3_object(ctx, data.position())?)?;
      record.set("key", f64::from(data.key()))?;
      record.set("status", data.status())?;
      record.into_value()
    }
    Kind::PedInteractionTask => ped_interaction_from_cells(ctx, cells)?,
    // No command gives one.
    Kind::CancellationToken => Value::new_undefined(ctx.clone()),
    Kind::InteractionTargetState => interaction_target_from_cells(ctx, cells)?,
    Kind::KeyedRecordData => keyed_record_from_cells(ctx, cells)?,
    Kind::KeyCodeInfo => key_code_info_from_cells(ctx, cells)?,
    Kind::ScopedRecordQueryResult => scoped_query::result_from_cells(ctx, pair())?,
    Kind::TaggedParameterRecord => tagged_parameter::from_cells(ctx, cells)?,
    Kind::ScriptContextSlotFlags => script_context::flags_from_cells(ctx, cells)?,
    Kind::UiQueueMessage => ui_queue_message_from_cells(ctx, cells)?,
    Kind::SharedState24 => shared_state_from_cells(ctx, cells)?,
    Kind::SpatialContextPositions => spatial_positions_from_cells(ctx, cells)?,
    Kind::Dwords { count, .. } => dwords_from_cells(ctx, usize::from(count), cells)?,
    Kind::CameraStateRecord => packed_records::camera_state_from_cells(ctx, cells)?,
    Kind::SkyCameraSwitchParameters => packed_records::sky_camera_switch_from_cells(ctx, cells)?,
    Kind::EventStartData => packed_records::event_start_from_cells(ctx, cells)?,
    Kind::ItemInteractionStartParameters => task_requests::item_interaction_from_cells(ctx, cells)?,
    Kind::WorldSample => {
      let sample = WorldSample::from_cells(std::array::from_fn(|index| cells[index]));
      let record = Object::new(ctx.clone())?;
      record.set("position", vector3_object(ctx, sample.position())?)?;
      record.set("angleDegrees", sample.angle_degrees())?;
      record.into_value()
    }
    Kind::EmergentEntryData => emergent_entry::from_cells(ctx, cells)?,
    Kind::Opaque { cells: count, .. } => opaque_from_cells(ctx, &cells[..usize::from(count)])?,
  })
}

fn ped_interaction_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let task = PedInteractionTask::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("entity", opaque_from_cells(ctx, &task.entity().0)?)?;
  record.set("guid", opaque_from_cells(ctx, &task.guid().0)?)?;
  record.set("stateValue", task.state_value())?;
  Ok(record.into_value())
}

fn interaction_target_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let target = InteractionTargetState::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("entity", opaque_from_cells(ctx, &target.entity().0)?)?;
  record.set("relativePosition", vector3_object(ctx, target.relative_position())?)?;
  record.set("position", vector3_object(ctx, target.position())?)?;
  Ok(record.into_value())
}

fn key_code_info_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let info = KeyCodeInfo::from_cells(std::array::from_fn(|index| cells[index]));
  let codes = Array::new(ctx.clone())?;
  for (index, code) in info.codes().enumerate() {
    codes.set(index, code)?;
  }
  let record = Object::new(ctx.clone())?;
  record.set("key", f64::from(info.key()))?;
  record.set("codes", codes)?;
  Ok(record.into_value())
}

fn keyed_record_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let data = KeyedRecordData::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("key", f64::from(data.key()))?;
  record.set("position", vector3_object(ctx, data.position())?)?;
  record.set("typeHash", f64::from(data.type_hash()))?;
  Ok(record.into_value())
}

fn ui_queue_message_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let data = UiQueueMessage::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("eventHash", f64::from(data.event_hash()))?;
  record.set("detail", data.detail())?;
  Ok(record.into_value())
}

fn shared_state_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let data = SharedState24::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("dword0", data.dword0())?;
  record.set("dword4", data.dword4())?;
  record.set("dword8", data.dword8())?;
  Ok(record.into_value())
}

fn spatial_positions_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let positions = SpatialContextPositions::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("primary", vector3_object(ctx, positions.primary)?)?;
  record.set("secondary", vector3_object(ctx, positions.secondary)?)?;
  Ok(record.into_value())
}

pub(crate) fn read_vector3(ctx: &Ctx<'_>, name: &str, value: &Value<'_>) -> rquickjs::Result<Vector3> {
  let [x, y, z] = lanes(value, ["x", "y", "z"]).ok_or_else(|| wrong(ctx, name, "an object { x, y, z }"))?;
  Ok(Vector3::new(x, y, z))
}

fn dword(value: &Value<'_>) -> Option<u32> {
  number(value)
    .filter(|word| word.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(u32::MAX)).contains(word))
    .map(|word| word as i64 as u32)
}

fn push_dwords(ctx: &Ctx<'_>, name: &str, value: &Value<'_>, count: usize, cells: &mut Cells) -> rquickjs::Result<()> {
  let expected = || wrong(ctx, name, &format!("an array of {count} 32-bit integers"));
  let array = value
    .as_array()
    .filter(|array| array.len() == count)
    .ok_or_else(expected)?;
  let start = cells.len();
  cells.resize(start + count.div_ceil(2), 0);
  for index in 0..count {
    let word = dword(&array.get(index)?).ok_or_else(expected)?;
    cells[start + index / 2] |= u64::from(word) << (32 * (index % 2));
  }
  Ok(())
}

fn words(record: &Object<'_>, field: &str, limit: usize) -> rquickjs::Result<Vec<u32>> {
  let value: Value<'_> = record.get(field)?;
  let expected = || wrong(record.ctx(), field, "an array of 32-bit integers");
  let array = value.as_array().ok_or_else(expected)?;
  (0..array.len().min(limit))
    .map(|index| dword(&array.get(index)?).ok_or_else(expected))
    .collect()
}

fn dword_tuple<const N: usize>(record: &Object<'_>, field: &str) -> rquickjs::Result<[u32; N]> {
  let value: Value<'_> = record.get(field)?;
  let expected = || wrong(record.ctx(), field, &format!("{N} 32-bit integers"));
  let array = value.as_array().filter(|array| array.len() == N).ok_or_else(expected)?;
  let mut fields = [0; N];
  for (index, field) in fields.iter_mut().enumerate() {
    *field = dword(&array.get(index)?).ok_or_else(expected)?;
  }
  Ok(fields)
}

fn entity_field(record: &Object<'_>, field: &str) -> rquickjs::Result<Option<vi_natives::types::Entity>> {
  let value: Value<'_> = record.get(field)?;
  entity_value(record, field, &value)
}

pub(crate) fn optional_entity_field(
  record: &Object<'_>,
  field: &str,
) -> rquickjs::Result<Option<vi_natives::types::Entity>> {
  let value: Value<'_> = record.get(field)?;
  if value.is_undefined() {
    return Ok(None);
  }
  entity_value(record, field, &value)
}

fn entity_value(
  record: &Object<'_>,
  field: &str,
  value: &Value<'_>,
) -> rquickjs::Result<Option<vi_natives::types::Entity>> {
  if value.is_null() {
    return Ok(None);
  }
  let mut cells = Cells::new();
  if value.is_undefined() || push_opaque(value, 2, &mut cells).is_none() {
    return Err(wrong(record.ctx(), field, "an Entity or null"));
  }
  Ok(Some(vi_natives::types::Entity([cells[0], cells[1]])))
}

fn dwords_from_cells<'js>(ctx: &Ctx<'js>, count: usize, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let array = Array::new(ctx.clone())?;
  for index in 0..count {
    array.set(index, (cells[index / 2] >> (32 * (index % 2))) as u32)?;
  }
  Ok(array.into_value())
}

fn vector3_object<'js>(ctx: &Ctx<'js>, Vector3 { x, y, z, .. }: Vector3) -> rquickjs::Result<Value<'js>> {
  math::vector3(ctx, [x, y, z])
}

fn opaque_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  if cells.len() >= 2 && cells.iter().all(|cell| *cell == 0) {
    return Ok(Value::new_null(ctx.clone()));
  }
  let mut digits = SmallVec::<[u8; 2 * HEX_DIGITS]>::new();
  for cell in cells {
    digits.extend(
      (0..HEX_DIGITS)
        .rev()
        .map(|digit| HEX[(cell >> (digit * 4)) as usize & 0xF]),
    );
  }
  let digits = std::str::from_utf8(&digits).expect("hex digits are ASCII");
  Ok(rquickjs::String::from_str(ctx.clone(), digits)?.into_value())
}

fn object<'js>(ctx: &Ctx<'js>, lanes: &[(&str, f32)]) -> rquickjs::Result<Value<'js>> {
  let object = Object::new(ctx.clone())?;
  for (name, lane) in lanes {
    object.set(*name, f64::from(*lane))?;
  }
  Ok(object.into_value())
}
