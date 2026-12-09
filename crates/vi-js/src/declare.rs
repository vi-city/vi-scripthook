//! How a command looks to a script, in TypeScript's notation: its name on `natives`, what it takes and what it
//! gives. Written from the same signatures, by the same rules, as `bridge` passes values by.

use std::collections::BTreeMap;

use vi_natives::{
  NativeInfo, Parameter,
  signature::{Access, Param, TaskOf, TaskResult, Value},
};

use crate::bridge;

const BUILTIN_TYPES: &str = "\
type Vector2 = { x: number; y: number };
type Vector3 = { x: number; y: number; z: number };
/** Four numbers: a quaternion is one. */
type Vector4 = { x: number; y: number; z: number; w: number };
type KeyedRecordState = { first: number; second: number; flags: number };
type ScopedPlacement = { position: Vector3; heading: number };
type VolumeComponent30Data = { position: Vector3; key: number; status: boolean };
declare const __gameType: unique symbol;
/**
 * What tells a value of one of the game's types from a plain string, and from a value of another type. It is there
 * for the editor only: when a script runs, the value is the string a command gave.
 */
type GameType<Name extends string> = { readonly [__gameType]: { readonly [Key in Name]: true } };
";

/// What a script may pass an async command after its own values: the signal that cancels its task.
pub const SIGNAL: &str = "signal";

const MANAGED_TASK: &str = "/** The task of an async command called by its name and `_raw`. */
interface ManagedTask {
  /** Below 5 while the task has not ended, 5 once it has, 6 cancelled, 7 faulted; `null` once it cannot be read. */
  readonly status: number | null;
  /** The first cells of the task's result, zero past what its type has room for. */
  cells(count: number): bigint[];
}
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

/// The type a type of the prototypes extends: a ped is an entity.
fn extended(ty: &str) -> Option<&'static str> {
  let found = vi_natives::SUBTYPES.iter().find(|(narrower, _)| *narrower == ty);
  found.map(|(_, wider)| *wider)
}

/// The types the signatures of `natives` name: built-in types, and a type for every type of the prototypes that a
/// script only carries from one command to another. Each is a string the editor tells from the others, and takes
/// for the type it extends: a `Ped` is passed where an `Entity` is taken, a `Vehicle` is not passed for a `Ped`.
pub fn types<'a>(natives: impl IntoIterator<Item = &'a NativeInfo>) -> String {
  let mut carried = BTreeMap::new();
  let mut has_ped_interaction_task = false;
  let mut note_opaque = |name, cells| {
    // A type is declared with the types it extends, which its own declaration names.
    let mut ty = Some(name);
    while let Some(name) = ty {
      carried.insert(type_name(name), (name, cells));
      ty = extended(name);
    }
  };
  let mut note = |value| match value {
    Value::Opaque { name, cells } => note_opaque(name, cells),
    Value::PedInteractionTask => {
      has_ped_interaction_task = true;
      note_opaque("entity", 2);
      note_opaque("guid128", 2);
    }
    _ => {}
  };
  let mut has_tasks = false;
  for native in natives {
    // An async command gives a promise or a task object, and never what the prototypes say it returns.
    match native.task {
      Some(of) => {
        has_tasks = true;
        if let TaskResult::Value { value, .. } = of.result() {
          note(value);
        }
      }
      None => native.ret.into_iter().for_each(&mut note),
    }
    for parameter in native.params {
      match parameter.param {
        Param::Value(value) | Param::Reference { pointee: value, .. } => note(value),
        Param::Text | Param::Pointer => {}
      }
    }
  }
  let mut text = String::from(BUILTIN_TYPES);
  if has_tasks {
    text.push_str(MANAGED_TASK);
  }
  if has_ped_interaction_task {
    text.push_str("type PedInteractionTask = { entity: Entity | null; guid: Guid128 | null; stateValue: number };\n");
  }
  for (alias, (name, cells)) in carried {
    let digits = u32::from(cells) * 16;
    let none = if cells >= 2 {
      " `null` is one that is all zero."
    } else {
      ""
    };
    let (also, base) = match extended(name) {
      Some(wider) => (format!(" Taken wherever `{}` is.", type_name(wider)), type_name(wider)),
      None => (String::new(), "string".to_owned()),
    };
    text.push_str(&format!(
      "/** `{name}`: {digits} hex digits, as a command gave it.{none}{also} */\n\
       type {alias} = {base} & GameType<\"{name}\">;\n"
    ));
  }
  text
}

/// `GET_ENTITY_COORDS` is `natives.getEntityCoords`.
pub fn name(native: &NativeInfo) -> String {
  bridge::camel_case(native.name)
}

/// The other names the command has on `natives`: `PLAYER_PED_ID` is `natives.playerPedId`.
pub fn aliases(native: &NativeInfo) -> Vec<String> {
  native.aliases.iter().map(|alias| bridge::camel_case(alias)).collect()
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

/// What a script passes for a parameter: its name, its type, and whether it must be there.
type Taken = (String, String, bool);

/// What a script passes for the parameters, and the types of what the command writes through them. `None` where
/// one is a raw pointer, which a script cannot pass.
fn passed<'a>(parameters: impl IntoIterator<Item = &'a Parameter>) -> Option<(Vec<Taken>, Vec<String>)> {
  let mut taken = Vec::new();
  let mut written = Vec::new();
  for parameter in parameters {
    let name = parameter_name(parameter.name);
    let maybe = |ty: String| {
      if parameter.nullable && !ty.ends_with("| null") {
        format!("{ty} | null")
      } else {
        ty
      }
    };
    match parameter.param {
      // A token may always be `null`.
      Param::Value(Value::CancellationToken) => taken.push((name, taken_type(Value::CancellationToken), false)),
      Param::Value(kind) => taken.push((name, maybe(taken_type(kind)), !parameter.nullable)),
      Param::Text => taken.push((name, maybe("string".to_owned()), !parameter.nullable)),
      Param::Pointer if parameter.nullable => taken.push((name, "null".to_owned(), false)),
      Param::Pointer => return None,
      Param::Reference { pointee, access, .. } => {
        if access != Access::Out {
          let ty = taken_type(pointee);
          let ty = if ty.ends_with("| null") {
            ty
          } else {
            format!("{ty} | null")
          };
          taken.push((name, ty, false));
        }
        if access != Access::In {
          written.push(given_type(pointee));
        }
      }
    }
  }
  Some((taken, written))
}

/// `entity: Entity | null, alive?: boolean`. An argument may be left out only when none that must be there comes
/// after it.
fn listed(taken: &[Taken]) -> String {
  let required = taken
    .iter()
    .rposition(|(_, _, required)| *required)
    .map_or(0, |last| last + 1);
  let listed: Vec<String> = taken
    .iter()
    .enumerate()
    .map(|(index, (name, ty, _))| format!("{name}{}: {ty}", if index < required { "" } else { "?" }))
    .collect();
  listed.join(", ")
}

/// The parameters of a command a script passes a value for in its plain call: all of them, but for an async
/// command, whose token and index of the task's type it does not pass.
pub fn own_parameters(native: &NativeInfo) -> Vec<&'static Parameter> {
  let (last, before) = match (native.task, native.params.split_last()) {
    (Some(_), Some(split)) => split,
    _ => return native.params.iter().collect(),
  };
  let token = Param::Value(Value::CancellationToken);
  let own = before.iter().filter(|parameter| parameter.param != token);
  // An async command has its token before the index, which is last: what is not so is passed as it is.
  if own.clone().count() + 1 == before.len() {
    own.collect()
  } else {
    before.iter().chain([last]).collect()
  }
}

/// What a promise of an async command's task gives, by what the task is of.
pub fn task_type(of: TaskOf) -> String {
  match of.result() {
    TaskResult::Nothing => "void".to_owned(),
    TaskResult::Value { value, .. } => given_type(value),
    TaskResult::Boxed => "bigint[] | null".to_owned(),
  }
}

/// `(entity: Entity | null, alive: boolean): Vector3`. `None` for a command that takes a raw pointer, which a
/// script cannot call. An async command takes a signal after its own values, and gives a promise.
pub fn signature(native: &NativeInfo) -> Option<String> {
  let (mut taken, written) = passed(own_parameters(native))?;
  if let Some(of) = native.task {
    taken.push((SIGNAL.to_owned(), "AbortSignal | null".to_owned(), false));
    return Some(format!("({}): Promise<{}>", listed(&taken), task_type(of)));
  }
  // The result, then what the command writes through references: one value as it is, several as an array.
  let mut given: Vec<String> = native.ret.map(given_type).into_iter().chain(written).collect();
  let gives = match given.len() {
    0 => "void".to_owned(),
    1 => given.remove(0),
    _ => format!("[{}]", given.join(", ")),
  };
  Some(format!("({}): {gives}", listed(&taken)))
}

/// An async command under its name and `_raw`: `(…, cancellationToken: AbortSignal | null, taskTypeIndex:
/// number): ManagedTask`. `None` for a command that is not async.
pub fn raw_signature(native: &NativeInfo) -> Option<String> {
  native.task?;
  let (taken, _) = passed(native.params)?;
  Some(format!("({}): ManagedTask", listed(&taken)))
}

/// The name an async command's raw function has: `clonePedAsync_raw` for `clonePedAsync`.
pub fn raw_name(name: &str) -> String {
  format!("{name}{}", bridge::RAW)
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
    Value::ScopedPlacement => "ScopedPlacement".to_owned(),
    Value::VolumeComponent30Data => "VolumeComponent30Data".to_owned(),
    Value::PedInteractionTask => "PedInteractionTask".to_owned(),
    Value::CancellationToken => "AbortSignal | null".to_owned(),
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
