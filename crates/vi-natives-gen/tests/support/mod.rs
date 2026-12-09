//! What the tests of the generator build their inputs with.

#![allow(dead_code, reason = "each test binary uses some of these")]

use vi_natives_gen::{GenerateError, GeneratedFile, Inputs, layout::Layouts, prototypes::Parameter};

/// The source for the prototypes, with the names and the aliases a test has for them.
pub fn generate(
  prototypes: &str,
  names: Option<&str>,
  aliases: Option<&str>,
) -> Result<Vec<GeneratedFile>, GenerateError> {
  vi_natives_gen::generate(&Inputs {
    names,
    aliases,
    ..Inputs::new(prototypes)
  })
}

/// A parameter as `name: type`, with `in`, `out` or `inout` before the type of a reference and `?` after one that
/// may be zero: `groundZ: out float32`, `text: vmString?`.
pub fn parameter(text: &str) -> String {
  let (name, ty) = text.split_once(": ").expect("a parameter is `name: type`");
  let (ty, nullable) = match ty.strip_suffix('?') {
    Some(ty) => (ty, true),
    None => (ty, false),
  };
  let (direction, ty) = match ty.split_once(' ') {
    Some((direction, ty)) => (format!(r#", "direction": "{direction}""#), ty),
    None => (String::new(), ty),
  };
  let nullable = if nullable { r#", "nullable": true"# } else { "" };
  format!(r#"{{ "name": "{name}", "type": "{ty}"{direction}{nullable} }}"#)
}

pub fn native(name: Option<&str>, parameters: &[&str], result: &str) -> String {
  let parameters: Vec<String> = parameters.iter().map(|text| parameter(text)).collect();
  let name = name.map_or_else(String::new, |name| format!(r#""name": "{name}", "#));
  format!(
    r#"{{ "rva": "0x04468310", {name}"parameters": [{}], "result": "{result}",
         "return_comment": "What it gives.", "evidence": "Seen in a script." }}"#,
    parameters.join(", ")
  )
}

pub fn prototypes(natives: &[(&str, String)]) -> String {
  let natives: Vec<String> = natives
    .iter()
    .map(|(hash, native)| format!(r#""{hash}": {native}"#))
    .collect();
  format!(
    r#"{{ "build": {{ "version": "1.0.2.1" }}, "natives": {{ {} }} }}"#,
    natives.join(", ")
  )
}

pub fn file<'a>(files: &'a [GeneratedFile], name: &str) -> &'a str {
  &files
    .iter()
    .find(|file| file.name == name)
    .expect("the file is generated")
    .source
}

pub fn taken(text: &str) -> Parameter {
  let parsed: Parameter = serde_json::from_str(&parameter(text)).expect("the parameter is valid");
  parsed
}

pub fn layouts() -> Layouts {
  Layouts::load().expect("the generator's own table is valid")
}
