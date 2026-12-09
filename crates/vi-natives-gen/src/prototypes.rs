//! The two files of vi-decompiler the wrappers are generated from: `native-prototypes.json`, what every command
//! takes and returns, and `native-names.tsv`, how sure each command's name is.

use std::{
  collections::{BTreeMap, HashMap},
  fmt,
};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prototype {
  pub hash: u64,
  /// `None` for a command known only by its hash.
  pub name: Option<String>,
  pub parameters: Vec<Parameter>,
  pub result: String,
  /// What the command returns or does, in a sentence.
  pub comment: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Parameter {
  pub name: String,
  #[serde(rename = "type")]
  pub ty: String,
  /// With a direction, the cell is the address of a value of the type, not the value.
  pub direction: Option<Direction>,
  /// The command takes zero for the reference: no string, no object, no address.
  #[serde(default)]
  pub nullable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
  In,
  Out,
  InOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
  pub name: String,
  /// The evidence for what the name says, from 0 to 100. An older table has none.
  pub confidence: Option<u8>,
}

pub type Aliases = HashMap<u64, Alias>;

#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
  Json(String),
  Entry { entry: String, problem: &'static str },
}

impl fmt::Display for InputError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      InputError::Json(error) => write!(f, "not valid JSON: {error}"),
      InputError::Entry { entry, problem } => write!(f, "{entry}: {problem}"),
    }
  }
}

impl std::error::Error for InputError {}

fn entry(entry: &str, problem: &'static str) -> InputError {
  InputError::Entry {
    entry: entry.to_owned(),
    problem,
  }
}

fn hash(text: &str) -> Option<u64> {
  u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

#[derive(Deserialize)]
struct File {
  natives: BTreeMap<String, Row>,
}

#[derive(Deserialize)]
struct Row {
  name: Option<String>,
  parameters: Vec<Parameter>,
  result: String,
  return_comment: String,
}

/// The prototypes of `text`, by hash.
pub fn parse(text: &str) -> Result<Vec<Prototype>, InputError> {
  let file: File =
    serde_json::from_str(text.trim_start_matches('\u{FEFF}')).map_err(|error| InputError::Json(error.to_string()))?;
  let mut prototypes = file
    .natives
    .into_iter()
    .map(|(key, row)| {
      Ok(Prototype {
        hash: hash(&key).ok_or_else(|| entry(&key, "is not keyed by a 0x hash"))?,
        name: row.name,
        parameters: row.parameters,
        result: row.result,
        // One line: it goes into a comment and into a line of the table.
        comment: row.return_comment.split_whitespace().collect::<Vec<_>>().join(" "),
      })
    })
    .collect::<Result<Vec<_>, InputError>>()?;
  prototypes.sort_by_key(|prototype| prototype.hash);
  Ok(prototypes)
}

/// The rows of a name table: `hash<TAB>name<TAB>confidence`, the confidence left out in an older one. A line that
/// starts with `#` is a comment.
pub fn parse_aliases(text: &str) -> Result<Aliases, InputError> {
  let mut aliases = Aliases::new();
  for row in text.trim_start_matches('\u{FEFF}').lines() {
    if row.trim().is_empty() || row.starts_with('#') {
      continue;
    }
    let mut fields = row.split('\t');
    let key = fields.next().unwrap_or_default();
    let name = fields
      .next()
      .filter(|name| !name.is_empty())
      .ok_or_else(|| entry(key, "has no name"))?;
    let confidence = fields
      .next()
      .map(|score| score.trim().parse::<u8>().ok().filter(|score| *score <= 100))
      .map(|score| score.ok_or_else(|| entry(key, "has a confidence that is not a number from 0 to 100")))
      .transpose()?;
    let alias = Alias {
      name: name.to_owned(),
      confidence,
    };
    let hash = hash(key).ok_or_else(|| entry(key, "is not a 0x hash"))?;
    if aliases.insert(hash, alias).is_some() {
      return Err(entry(key, "is named twice"));
    }
  }
  Ok(aliases)
}
