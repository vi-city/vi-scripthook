//! How a command looks to a script, in TypeScript's notation: its name on `natives`, what it takes and what it
//! gives. Written from the same signatures, by the same rules, as `bridge` passes values by.

use std::collections::BTreeMap;

use vi_natives::{
  NativeInfo,
  signature::{Access, Param, Value},
};

use crate::bridge;

const BUILTIN_TYPES: &str = "\
type Vector2 = { x: number; y: number };
type Vector3 = { x: number; y: number; z: number };
/** Four numbers: a quaternion is one. */
type Vector4 = { x: number; y: number; z: number; w: number };
type KeyedRecordState = { first: number; second: number; flags: number };
";

/// Names a parameter cannot have in TypeScript.
const RESERVED: [&str; 12] = [
  "arguments",
  "class",
  "default",
  "delete",
  "enum",
  "eval",
  "function",
  "in",
  "new",
  "this",
  "var",
  "with",
];

/// The types the signatures of `natives` name: built-in types, and a name for every type of the prototypes that a
/// script only carries from one command to another.
pub fn types<'a>(natives: impl IntoIterator<Item = &'a NativeInfo>) -> String {
  let mut carried = BTreeMap::new();
  let mut note = |value: Value| {
    if let Value::Opaque { name, cells } = value {
      carried.insert(type_name(name), (name, cells));
    }
  };
  for native in natives {
    native.ret.into_iter().for_each(&mut note);
    for parameter in native.params {
      match parameter.param {
        Param::Value(value) | Param::Reference { pointee: value, .. } => note(value),
        Param::Text | Param::Pointer => {}
      }
    }
  }
  let mut text = String::from(BUILTIN_TYPES);
  for (alias, (name, cells)) in carried {
    let digits = u32::from(cells) * 16;
    let none = if cells >= 2 {
      " `null` is one that is all zero."
    } else {
      ""
    };
    text.push_str(&format!(
      "/** `{name}`: {digits} hex digits, as a command gave it.{none} */\ntype {alias} = string;\n"
    ));
  }
  text
}

/// `GET_ENTITY_COORDS` is `natives.getEntityCoords`.
pub fn name(native: &NativeInfo) -> String {
  bridge::camel_case(native.name)
}

/// A parameter by the name the prototypes give it, moved off a word TypeScript keeps for itself.
pub fn parameter_name(name: &str) -> String {
  if RESERVED.contains(&name) {
    format!("{name}_")
  } else {
    name.to_owned()
  }
}

/// `inventoryId` is `InventoryId`. `object` is not `Object`, which is JavaScript's own.
fn type_name(ty: &str) -> String {
  if ty == "object" {
    return "GameObject".to_owned();
  }
  let mut characters = ty.chars();
  characters
    .next()
    .map(|first| first.to_ascii_uppercase())
    .into_iter()
    .chain(characters)
    .collect()
}

/// `(entity: Entity | null, alive: boolean): Vector3`. `None` for a command that takes a raw pointer, which a
/// script cannot call.
pub fn signature(native: &NativeInfo) -> Option<String> {
  let mut taken = Vec::new();
  let mut written = Vec::new();
  for parameter in native.params {
    let maybe = |ty: String| {
      if parameter.nullable && !ty.ends_with("| null") {
        format!("{ty} | null")
      } else {
        ty
      }
    };
    match parameter.param {
      Param::Value(kind) => taken.push((parameter.name, maybe(taken_type(kind)), !parameter.nullable)),
      Param::Text => taken.push((parameter.name, maybe("string".to_owned()), !parameter.nullable)),
      Param::Pointer if parameter.nullable => taken.push((parameter.name, "null".to_owned(), false)),
      Param::Pointer => return None,
      Param::Reference { pointee, access, .. } => {
        if access != Access::Out {
          let ty = taken_type(pointee);
          let ty = if ty.ends_with("| null") {
            ty
          } else {
            format!("{ty} | null")
          };
          taken.push((parameter.name, ty, false));
        }
        if access != Access::In {
          written.push(given_type(pointee));
        }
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
    .map(|(index, (name, ty, _))| {
      format!(
        "{}{}: {ty}",
        parameter_name(name),
        if index < required { "" } else { "?" }
      )
    })
    .collect();

  // The result, then what the command writes through references: one value as it is, several as an array.
  let mut given: Vec<String> = native.ret.map(given_type).into_iter().chain(written).collect();
  let gives = match given.len() {
    0 => "void".to_owned(),
    1 => given.remove(0),
    _ => format!("[{}]", given.join(", ")),
  };
  Some(format!("({}): {gives}", params.join(", ")))
}

fn given_type(kind: Value) -> String {
  match kind {
    Value::Bool => "boolean".to_owned(),
    Value::Int { bits: 64, .. } | Value::Hash { wide: true } | Value::Raw => "bigint".to_owned(),
    Value::Int { .. } | Value::Float | Value::Hash { wide: false } => "number".to_owned(),
    Value::Vector2 => "Vector2".to_owned(),
    Value::Vector3 => "Vector3".to_owned(),
    Value::Vector4 => "Vector4".to_owned(),
    Value::KeyedRecordState => "KeyedRecordState".to_owned(),
    Value::Opaque { name, cells: 2.. } => format!("{} | null", type_name(name)),
    Value::Opaque { name, .. } => type_name(name),
  }
}

/// A script may pass a little more than it gets back: either kind of number where the game wants a whole one.
fn taken_type(kind: Value) -> String {
  match kind {
    Value::Hash { wide: false } => "number | bigint".to_owned(),
    Value::Int { bits: 64, .. } | Value::Hash { wide: true } | Value::Raw => "bigint | number".to_owned(),
    _ => given_type(kind),
  }
}
