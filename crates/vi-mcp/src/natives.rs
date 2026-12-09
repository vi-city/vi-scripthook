//! The game's commands, looked up in the signatures `vi-natives` carries as data. Needs no game.

use vi_js::declare;
use vi_natives::{
  NATIVES, NativeInfo,
  signature::{Access, Param, Value},
};

const DEFAULT_LIMIT: usize = 20;
const LARGEST_LIMIT: usize = 100;

/// The commands whose name contains every word of `query`, shortest names first: the plain command comes before
/// its variants.
pub fn search(query: &str, limit: Option<usize>) -> Result<String, String> {
  let words: Vec<String> = query.split_whitespace().map(str::to_ascii_uppercase).collect();
  if words.is_empty() {
    return Err("Give a `query`: words of a command's name.".to_owned());
  }
  let has = |name: &str| words.iter().all(|word| name.contains(word.as_str()));
  let is = |name: &str| words.len() == 1 && name.eq_ignore_ascii_case(&words[0]);
  // A command is found by any name it is known by: its own, or the one a GTA V native has.
  let named = |native: &NativeInfo| {
    has(native.name)
      || native.aliases.iter().any(|alias| has(alias))
      || is(&declare::name(native))
      || declare::aliases(native).iter().any(|alias| is(alias))
  };
  let mut found: Vec<&NativeInfo> = NATIVES.iter().filter(|native| named(native)).collect();
  if found.is_empty() {
    return Err(
      "No command matches. A query is words of a command's name (`entity coords`, `GET_ENTITY`): try fewer, or \
       other words for the same thing."
        .to_owned(),
    );
  }
  found.sort_by_key(|native| native.name.len());

  let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, LARGEST_LIMIT);
  let mut text = if found.len() > limit {
    format!(
      "{limit} of {} matching commands (a higher `limit` shows more):\n",
      found.len()
    )
  } else {
    format!("{} matching commands:\n", found.len())
  };
  for native in found.into_iter().take(limit) {
    text.push_str(&format!(
      "\n{}  [{:#018X}, {}]\n  {}\n",
      native.name,
      native.hash,
      confidence(native),
      call(native)
    ));
    if !native.aliases.is_empty() {
      text.push_str(&format!("  also called: {}\n", native.aliases.join(", ")));
    }
    if !native.comment.is_empty() {
      text.push_str(&format!("  {}\n", native.comment));
    }
  }
  Ok(text)
}

/// One command in full: by its name, by its name in a script, or by its hash.
pub fn describe(name: Option<&str>, hash: Option<&str>) -> Result<String, String> {
  let native = match (name, hash) {
    (Some(name), _) => by_name(name)
      .ok_or_else(|| format!("No command is named {name}. `search_natives` finds commands by words of their names."))?,
    (None, Some(hash)) => by_hash(hash)?,
    (None, None) => return Err("Give the command's `name` or its `hash`.".to_owned()),
  };
  let mut text = format!(
    "{}\nhash: {:#018X}\n{}\nin a script: {}\n",
    native.name,
    native.hash,
    confidence(native),
    call(native)
  );
  if !native.aliases.is_empty() {
    text.push_str(&format!(
      "also called: {} (the same command: a script may call it by that name too)\n",
      native.aliases.join(", ")
    ));
  }
  if !native.comment.is_empty() {
    text.push_str(&format!("what it does: {}\n", native.comment));
  }
  if !native.params.is_empty() {
    text.push_str("\nparameters, as the prototype has them:\n");
    for parameter in native.params {
      let zero = if parameter.nullable { "; may be null" } else { "" };
      text.push_str(&format!(
        "  {}: {}{zero}\n",
        parameter.name,
        param_words(parameter.param)
      ));
    }
  }
  text.push_str(&format!(
    "returns: {}\n",
    native.ret.map_or_else(|| "nothing".to_owned(), value_words)
  ));
  let written = native
    .params
    .iter()
    .filter(|parameter| {
      matches!(
        parameter.param,
        Param::ByteBufferOut { .. }
          | Param::Managed { .. }
          | Param::Reference {
            access: Access::Out | Access::InOut,
            ..
          }
      )
    })
    .count();
  text.push_str(match (native.ret, written) {
    (_, 0) => "",
    (None, 1) => "\nIn a script the call gives what the command writes through its reference.\n",
    _ => {
      "\nIn a script the call gives an array: the command's own result first, if it has one, then what each \
       reference the command writes holds after the call.\n"
    }
  });
  text.push_str(&format!(
    "\nThe types of a script's values:\n{}",
    declare::types([native])
  ));
  text.push_str(
    "\nThe signature was worked out from the game's handler and the scripts that call it: a lead that is usually \
     right, not a promise. Called with values the command does not expect, it can crash the game.\n",
  );
  Ok(text)
}

/// How sure the name is: the signature is worked out apart from it.
fn confidence(native: &NativeInfo) -> String {
  match native.confidence {
    Some(confidence) => format!("name confidence: {confidence} of 100"),
    None if native.name.starts_with("_0x") => "known only by its hash".to_owned(),
    None => "name confidence: not recorded".to_owned(),
  }
}

fn call(native: &NativeInfo) -> String {
  let name = declare::name(native);
  // An async command is there twice: the plain call gives a promise, with the type of the task worked out.
  if let (Some(signature), Some(raw)) = (declare::signature(native), declare::raw_signature(native)) {
    return format!(
      "natives.{name}{signature}\n  or, giving the task itself for a token and the index of its type: natives.{}{raw}",
      declare::raw_name(&name)
    );
  }
  match declare::signature(native) {
    Some(signature) => format!("natives.{}{signature}", declare::name(native)),
    None => format!(
      "natives.{} cannot be called from a script: it takes a raw pointer",
      declare::name(native)
    ),
  }
}

/// Names are compared without case, and a hash with or without the underscore before it.
fn same_name(name: &str, asked: &str) -> bool {
  name
    .trim_start_matches('_')
    .eq_ignore_ascii_case(asked.trim_start_matches('_'))
}

fn by_name(asked: &str) -> Option<&'static NativeInfo> {
  let asked = asked.trim().trim_start_matches("natives.");
  // An async command is also found by the name of its raw call.
  let asked = asked.strip_suffix("_raw").unwrap_or(asked);
  NATIVES.iter().find(|native| {
    same_name(native.name, asked)
      || declare::name(native) == asked
      || native.aliases.iter().any(|alias| same_name(alias, asked))
      || declare::aliases(native).iter().any(|alias| alias == asked)
  })
}

fn by_hash(asked: &str) -> Result<&'static NativeInfo, String> {
  let digits = asked.trim().trim_start_matches("0x").trim_start_matches("0X");
  let hash = u64::from_str_radix(digits, 16).map_err(|_| format!("{asked} is not a hash: expected hex digits"))?;
  NATIVES
    .iter()
    .find(|native| native.hash == hash)
    .ok_or_else(|| format!("No wrapped command has the hash {hash:#018X}."))
}

fn value_words(value: Value) -> String {
  match value {
    Value::Bool => "bool".to_owned(),
    Value::Int { bits, signed: true } => format!("int of {bits} bits"),
    Value::Int { bits, signed: false } => format!("unsigned int of {bits} bits"),
    Value::Float => "float".to_owned(),
    Value::Hash { wide: false } => "hash of 32 bits".to_owned(),
    Value::Hash { wide: true } => "hash of 64 bits".to_owned(),
    Value::Raw => "a cell the prototype does not type".to_owned(),
    Value::Vector2 => "vector2".to_owned(),
    Value::Vector3 => "vector3".to_owned(),
    Value::Vector4 => "vector4 or quaternion".to_owned(),
    Value::KeyedRecordState => "keyed record state: three unsigned 32-bit fields".to_owned(),
    Value::ScopedPlacement => "scoped placement { position, heading }".to_owned(),
    Value::VolumeComponent30Data => "volume component data { position, key, status }".to_owned(),
    Value::PedInteractionTask => "ped interaction task { entity, guid, stateValue }".to_owned(),
    Value::CancellationToken => "an AbortSignal that cancels the command's task when it aborts, or null".to_owned(),
    Value::InteractionTargetState => "interaction target { entity, relativePosition, position }".to_owned(),
    Value::KeyedRecordData => "keyed record { position, typeHash }".to_owned(),
    Value::ScriptContextSlotFlags => "script context flags { flags, groups, extraFlags }".to_owned(),
    Value::TaggedParameterRecord => "a tagged parameter kind and packed DWORD payload".to_owned(),
    Value::ScopedRecordQueryResult => "scoped query result { initialized, value, tag }".to_owned(),
    Value::KeyCodeInfo => "key-code record { key, codes }".to_owned(),
    Value::SharedState24 => "shared state with signed fields at byte offsets 0, 4 and 8".to_owned(),
    Value::SpatialContextPositions => "two Vector3 values { primary, secondary }".to_owned(),
    Value::CameraStateRecord => "eight float32 fields in a tuple".to_owned(),
    Value::SkyCameraSwitchParameters => "a sky-camera switch record with positions and options".to_owned(),
    Value::EventStartData => "an event-start record with a content GUID and event identifiers".to_owned(),
    Value::WorldSample => "a world sample with a position and angle in degrees".to_owned(),
    Value::EmergentEntryData => "an indexed emergent entry with position, heading and state".to_owned(),
    Value::ItemInteractionStartParameters => "item interaction parameters with a cached interaction ID".to_owned(),
    Value::Dwords { name, count } => format!("a {name} tuple of {count} 32-bit fields"),
    Value::UiQueueMessage => "UI queue message { eventHash, detail }".to_owned(),
    Value::Opaque { name, cells } => format!("{name}, {cells} cell(s) a script only carries"),
  }
}

fn param_words(param: Param) -> String {
  match param {
    Param::Value(value) => value_words(value),
    Param::Text => "a string".to_owned(),
    Param::ByteBufferOut { .. } => "an output byte buffer sized by another argument".to_owned(),
    Param::Managed {
      access: Access::InOut, ..
    } => "outfit counters updated in the result".to_owned(),
    Param::Managed { .. } => "copied managed record or null".to_owned(),
    Param::InputRecord(record) => format!("a {record:?} input record"),
    Param::ShapeTestEntityList => "an array of Entity handles to ignore".to_owned(),
    Param::EntityReference => "an Entity handle or null".to_owned(),
    Param::PackedHash32Array => "an array of 32-bit hashes".to_owned(),
    Param::SpecialAbilitySlot => "ability slot 0 or 1".to_owned(),
    Param::ScopedRecordSlot => "scoped record slot 0 or 1".to_owned(),
    Param::NetworkEntryIndex => "an unsigned 16-bit entry index".to_owned(),
    Param::AnimationData => {
      "animation dictionary and clip hashes, with optional timing, transforms and flags".to_owned()
    }
    Param::GpsRequest => {
      "a GPS slot and a position, blip, point list, or waypoint recording with optional assistance".to_owned()
    }
    Param::Pointer => "a raw pointer, which a script cannot pass".to_owned(),
    Param::Reference { pointee, access, .. } => {
      let how = match access {
        Access::In => "read by the command: a script passes the value",
        Access::Out => "written by the command: a script passes nothing for it",
        Access::InOut => "read and written by the command: a script passes the starting value",
      };
      format!("reference to {}, {how}", value_words(pointee))
    }
  }
}
