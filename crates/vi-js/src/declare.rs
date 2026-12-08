//! How a command looks to a script, in TypeScript's notation: its name on `natives`, what it takes and what it
//! gives. Written from the same signatures, by the same rules, as `bridge` passes values by.

use vi_natives::{
  NativeInfo,
  signature::{Access, Param, Pointee, Value},
};

use crate::bridge;

/// The types the signatures name.
pub const TYPES: &str = "\
type Vector3 = { x: number; y: number; z: number };
/// An entity (ped, vehicle, object): 32 hex digits, as the game returned it. `null` is no entity.
type Entity = string;
/// Any other handle (camera, blip, volume): 16 hex digits, as the game returned it.
type Handle = string;
";

/// `GET_ENTITY_COORDS` is `natives.getEntityCoords`.
pub fn name(native: &NativeInfo) -> String {
  bridge::camel_case(native.name)
}

/// `(entity: Entity | null, alive: boolean): Vector3`. `None` for a command that takes a raw pointer, which a
/// script cannot call.
pub fn signature(native: &NativeInfo) -> Option<String> {
  let mut taken = Vec::new();
  let mut written = Vec::new();
  for (name, param) in native.params {
    match *param {
      Param::Value(kind) => taken.push((*name, taken_type(kind), true)),
      Param::Text => taken.push((*name, "string".to_owned(), true)),
      Param::Pointer => return None,
      Param::Reference { pointee, access } => {
        if access != Access::Out {
          taken.push((*name, format!("{} | null", taken_type(pointed(pointee))), false));
        }
        written.push(given_type(pointed(pointee)));
      }
    }
  }
  // An argument may be left out only when none that must be there comes after it.
  let required = taken
    .iter()
    .rposition(|(_, _, required)| *required)
    .map_or(0, |last| last + 1);
  let params: Vec<String> = taken
    .iter()
    .enumerate()
    .map(|(index, (name, ty, _))| format!("{name}{}: {ty}", if index < required { "" } else { "?" }))
    .collect();

  let result = native.ret.map(given_type);
  let gives = if written.is_empty() {
    result.unwrap_or("void").to_owned()
  } else {
    let parts: Vec<&str> = result.into_iter().chain(written).collect();
    format!("[{}]", parts.join(", "))
  };
  Some(format!("({}): {gives}", params.join(", ")))
}

/// What a pointer points at, as the value a script passes or gets for it.
fn pointed(pointee: Pointee) -> Value {
  match pointee {
    Pointee::Vector3 => Value::Vector3,
    Pointee::Float => Value::Float,
    Pointee::Int => Value::Int { wide: false },
    Pointee::Bool32 | Pointee::Bool8 => Value::Bool,
    Pointee::Hash32 => Value::Hash { wide: false },
    Pointee::Hash64 => Value::Hash { wide: true },
  }
}

fn given_type(kind: Value) -> &'static str {
  match kind {
    Value::Int { wide: false } | Value::Float | Value::Hash { wide: false } => "number",
    Value::Int { wide: true } | Value::Hash { wide: true } | Value::Raw => "bigint",
    Value::Bool => "boolean",
    Value::Vector3 => "Vector3",
    Value::Entity => "Entity | null",
    Value::Handle => "Handle",
  }
}

/// A script may pass a little more than it gets back: either kind of number where the game wants a whole one.
fn taken_type(kind: Value) -> String {
  match kind {
    Value::Hash { wide: false } => "number | bigint".to_owned(),
    Value::Int { wide: true } | Value::Hash { wide: true } | Value::Raw => "bigint | number".to_owned(),
    _ => given_type(kind).to_owned(),
  }
}
