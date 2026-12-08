//! The game's commands, looked up in the signatures `vi-natives` carries as data. Needs no game.

use vi_js::declare;
use vi_natives::{
  NATIVES, NativeInfo,
  signature::{Access, Param, Pointee, Value},
};

const DEFAULT_LIMIT: usize = 20;
const LARGEST_LIMIT: usize = 100;

/// The commands whose catalog name contains every word of `query`, shortest names first: the plain command comes
/// before its variants.
pub fn search(query: &str, namespace: Option<&str>, limit: Option<usize>) -> Result<String, String> {
  let words: Vec<String> = query.split_whitespace().map(str::to_ascii_uppercase).collect();
  if words.is_empty() && namespace.is_none() {
    return Err("Give a `query` (words of a command's name) or a `namespace`.".to_owned());
  }
  let in_namespace = |native: &NativeInfo| namespace.is_none_or(|wanted| same_name(native.namespace, wanted));
  let named = |native: &NativeInfo| {
    words.iter().all(|word| native.name.contains(word.as_str()))
      || (words.len() == 1 && declare::name(native).eq_ignore_ascii_case(&words[0]))
  };
  let mut found: Vec<&NativeInfo> = NATIVES
    .iter()
    .filter(|native| in_namespace(native) && named(native))
    .collect();
  if found.is_empty() {
    return Err(format!(
      "No command matches. A query is words of the catalog's name (`entity coords`, `GET_ENTITY`); the namespaces \
       are: {}.",
      namespaces().join(", ")
    ));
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
      "\n{}  [{}, {:#018X}, catalog confidence: {}]\n  {}\n",
      native.name,
      native.namespace,
      native.hash,
      native.confidence,
      call(native)
    ));
  }
  Ok(text)
}

/// One command in full: by its catalog name, by its name in a script, or by its hash.
pub fn describe(name: Option<&str>, hash: Option<&str>) -> Result<String, String> {
  let native = match (name, hash) {
    (Some(name), _) => by_name(name)
      .ok_or_else(|| format!("No command is named {name}. `search_natives` finds commands by words of their names."))?,
    (None, Some(hash)) => by_hash(hash)?,
    (None, None) => return Err("Give the command's `name` or its `hash`.".to_owned()),
  };
  let mut text = format!(
    "{}\nnamespace: {}\nhash: {:#018X}\ncatalog confidence: {}\nin a script: {}\n",
    native.name,
    native.namespace,
    native.hash,
    native.confidence,
    call(native)
  );
  if !native.params.is_empty() {
    text.push_str("\nparameters, as the catalog has them:\n");
    for (name, param) in native.params {
      text.push_str(&format!("  {name}: {}\n", param_words(*param)));
    }
  }
  text.push_str(&format!("returns: {}\n", native.ret.map_or("nothing", value_words)));
  if native
    .params
    .iter()
    .any(|(_, param)| matches!(param, Param::Reference { .. }))
  {
    text.push_str(
      "\nIn a script the call gives an array: the command's own result first, if it has one, then what each \
       pointer parameter holds after the call.\n",
    );
  }
  text.push_str(&format!("\nThe types of a script's values:\n{}", declare::TYPES));
  text.push_str(
    "\nThe signature is the catalog's, a lead and not a fact. Called with values the command does not expect, it \
     can crash the game.\n",
  );
  Ok(text)
}

fn call(native: &NativeInfo) -> String {
  match declare::signature(native) {
    Some(signature) => format!("natives.{}{signature}", declare::name(native)),
    None => format!(
      "natives.{} cannot be called from a script: it takes a raw pointer",
      declare::name(native)
    ),
  }
}

fn namespaces() -> Vec<&'static str> {
  let mut namespaces: Vec<&str> = NATIVES.iter().map(|native| native.namespace).collect();
  namespaces.dedup();
  namespaces
}

/// Names are compared without case and without the underscore the catalog puts before a name it is unsure of.
fn same_name(catalog: &str, asked: &str) -> bool {
  catalog
    .trim_start_matches('_')
    .eq_ignore_ascii_case(asked.trim_start_matches('_'))
}

fn by_name(asked: &str) -> Option<&'static NativeInfo> {
  let asked = asked.trim().trim_start_matches("natives.");
  NATIVES
    .iter()
    .find(|native| same_name(native.name, asked) || declare::name(native) == asked)
}

fn by_hash(asked: &str) -> Result<&'static NativeInfo, String> {
  let digits = asked.trim().trim_start_matches("0x").trim_start_matches("0X");
  let hash = u64::from_str_radix(digits, 16).map_err(|_| format!("{asked} is not a hash: expected hex digits"))?;
  NATIVES
    .iter()
    .find(|native| native.hash == hash)
    .ok_or_else(|| format!("No wrapped command has the hash {hash:#018X}."))
}

fn value_words(value: Value) -> &'static str {
  match value {
    Value::Int { wide: false } => "int",
    Value::Int { wide: true } => "int of 64 bits",
    Value::Float => "float",
    Value::Bool => "BOOL",
    Value::Hash { wide: false } => "Hash of 32 bits",
    Value::Hash { wide: true } => "Hash of 64 bits",
    Value::Raw => "a value the catalog does not type",
    Value::Vector3 => "Vector3",
    Value::Entity => "an entity",
    Value::Handle => "a handle",
  }
}

fn pointee_words(pointee: Pointee) -> &'static str {
  match pointee {
    Pointee::Vector3 => "Vector3",
    Pointee::Float => "float",
    Pointee::Int => "int",
    Pointee::Bool32 | Pointee::Bool8 => "BOOL",
    Pointee::Hash32 => "Hash of 32 bits",
    Pointee::Hash64 => "Hash of 64 bits",
  }
}

fn param_words(param: Param) -> String {
  match param {
    Param::Value(value) => value_words(value).to_owned(),
    Param::Text => "a string".to_owned(),
    Param::Pointer => "a raw pointer, which a script cannot pass".to_owned(),
    Param::Reference { pointee, access } => {
      let how = match access {
        Access::Out => "written by the command (checked): a script passes nothing for it",
        Access::InOut => "read and written by the command (checked): a script passes the starting value",
        Access::Unchecked => {
          "nobody has checked whether the command reads or writes it: a script passes the starting value, or \
           nothing for zero"
        }
      };
      format!("pointer to {}, {how}", pointee_words(pointee))
    }
  }
}
