//! Script values to the cells a command takes, and back.
//!
//! | The catalog's kind       | In a script                                   |
//! | ------------------------ | --------------------------------------------- |
//! | int, float, 32-bit hash  | number                                        |
//! | 64-bit int or hash, raw  | bigint (a number is taken too)                |
//! | BOOL                     | boolean                                       |
//! | Vector3                  | `{ x, y, z }`                                 |
//! | entity                   | string of 32 hex digits; `null` for none      |
//! | other handle             | string of 16 hex digits                       |
//! | string                   | string                                        |

use rquickjs::{BigInt, Ctx, Exception, Object, Value};
use vi_core::call::Vector3;
use vi_natives::signature::{Pointee, Value as Kind};

/// The cells of a value of two cells or fewer; a one-cell value leaves the second zero.
pub type Cells = [u64; 2];

fn wrong<'js>(ctx: &Ctx<'js>, name: &str, expected: &str) -> rquickjs::Error {
  Exception::throw_type(ctx, &format!("{name}: expected {expected}"))
}

fn number(value: &Value<'_>) -> Option<f64> {
  value.as_number().filter(|number| number.is_finite())
}

/// A whole cell: a bigint's low 64 bits, or a number that is a whole one.
fn wide(value: &Value<'_>) -> Option<u64> {
  if let Some(big) = value.clone().into_big_int() {
    return big.to_i64().ok().map(|bits| bits as u64);
  }
  number(value)
    .filter(|number| number.fract() == 0.0)
    .map(|number| number as i64 as u64)
}

fn hex(text: &str, digits: usize) -> Option<u64> {
  (text.len() == digits)
    .then(|| u64::from_str_radix(text, 16).ok())
    .flatten()
}

fn vector(value: &Value<'_>) -> Option<Vector3> {
  let object = value.as_object()?;
  let lane = |name| object.get::<_, f64>(name).ok().map(|lane| lane as f32);
  Some(Vector3 {
    x: lane("x")?,
    y: lane("y")?,
    z: lane("z")?,
  })
}

pub fn to_cells<'js>(ctx: &Ctx<'js>, name: &str, kind: Kind, value: &Value<'js>) -> rquickjs::Result<Cells> {
  let one = |cell: Option<u64>, expected| cell.map(|cell| [cell, 0]).ok_or_else(|| wrong(ctx, name, expected));
  match kind {
    Kind::Int { wide: false } => one(number(value).map(|number| number as i32 as i64 as u64), "a number"),
    Kind::Float => one(
      number(value).map(|number| u64::from((number as f32).to_bits())),
      "a number",
    ),
    Kind::Bool => one(value.as_bool().map(u64::from), "a boolean"),
    Kind::Hash { wide: false } => one(wide(value).map(|hash| hash & 0xFFFF_FFFF), "a number"),
    Kind::Int { wide: true } | Kind::Hash { wide: true } | Kind::Raw => one(wide(value), "a bigint or a whole number"),
    Kind::Vector3 => vector(value)
      .map(Vector3::to_cells)
      .ok_or_else(|| wrong(ctx, name, "an object { x, y, z }")),
    Kind::Entity if value.is_null() || value.is_undefined() => Ok([0, 0]),
    Kind::Entity => {
      let text = value.as_string().and_then(|text| text.to_string().ok());
      let cells = text.and_then(|text| Some([hex(text.get(..16)?, 16)?, hex(text.get(16..)?, 16)?]));
      cells.ok_or_else(|| wrong(ctx, name, "an entity (32 hex digits) or null"))
    }
    Kind::Handle => {
      let text = value.as_string().and_then(|text| text.to_string().ok());
      one(text.and_then(|text| hex(&text, 16)), "a handle (16 hex digits)")
    }
  }
}

pub fn from_cells<'js>(ctx: &Ctx<'js>, kind: Kind, cells: Cells) -> rquickjs::Result<Value<'js>> {
  let text = |text: String| rquickjs::String::from_str(ctx.clone(), &text).map(rquickjs::String::into_value);
  Ok(match kind {
    Kind::Int { wide: false } => Value::new_int(ctx.clone(), cells[0] as i32),
    Kind::Int { wide: true } => BigInt::from_i64(ctx.clone(), cells[0] as i64)?.into_value(),
    Kind::Float => Value::new_float(ctx.clone(), f64::from(f32::from_bits(cells[0] as u32))),
    Kind::Bool => Value::new_bool(ctx.clone(), cells[0] != 0),
    Kind::Hash { wide: false } => Value::new_number(ctx.clone(), f64::from(cells[0] as u32)),
    Kind::Hash { wide: true } | Kind::Raw => BigInt::from_u64(ctx.clone(), cells[0])?.into_value(),
    Kind::Vector3 => vector_object(ctx, Vector3::from_cells(cells))?,
    Kind::Entity if cells == [0, 0] => Value::new_null(ctx.clone()),
    Kind::Entity => text(format!("{:016X}{:016X}", cells[0], cells[1]))?,
    Kind::Handle => text(format!("{:016X}", cells[0]))?,
  })
}

fn vector_object<'js>(ctx: &Ctx<'js>, vector: Vector3) -> rquickjs::Result<Value<'js>> {
  let object = Object::new(ctx.clone())?;
  object.set("x", f64::from(vector.x))?;
  object.set("y", f64::from(vector.y))?;
  object.set("z", f64::from(vector.z))?;
  Ok(object.into_value())
}

/// What a command reads through a pointer, in the 16 bytes the pointer is given. Nothing passed is all zero.
pub fn to_slot<'js>(ctx: &Ctx<'js>, name: &str, pointee: Pointee, value: &Value<'js>) -> rquickjs::Result<Cells> {
  if value.is_undefined() || value.is_null() {
    return Ok([0, 0]);
  }
  match pointee {
    Pointee::Vector3 => to_cells(ctx, name, Kind::Vector3, value),
    Pointee::Float => to_cells(ctx, name, Kind::Float, value),
    Pointee::Int => to_cells(ctx, name, Kind::Int { wide: false }, value).map(|[cell, _]| [cell & 0xFFFF_FFFF, 0]),
    Pointee::Bool32 | Pointee::Bool8 => to_cells(ctx, name, Kind::Bool, value),
    Pointee::Hash32 => to_cells(ctx, name, Kind::Hash { wide: false }, value),
    Pointee::Hash64 => to_cells(ctx, name, Kind::Hash { wide: true }, value),
  }
}

/// What a command left behind a pointer.
pub fn from_slot<'js>(ctx: &Ctx<'js>, pointee: Pointee, slot: Cells) -> rquickjs::Result<Value<'js>> {
  match pointee {
    Pointee::Vector3 => from_cells(ctx, Kind::Vector3, slot),
    Pointee::Float => from_cells(ctx, Kind::Float, slot),
    Pointee::Int => from_cells(ctx, Kind::Int { wide: false }, slot),
    Pointee::Bool32 => Ok(Value::new_bool(ctx.clone(), slot[0] as u32 != 0)),
    Pointee::Bool8 => Ok(Value::new_bool(ctx.clone(), slot[0] as u8 != 0)),
    Pointee::Hash32 => from_cells(ctx, Kind::Hash { wide: false }, slot),
    Pointee::Hash64 => from_cells(ctx, Kind::Hash { wide: true }, slot),
  }
}
