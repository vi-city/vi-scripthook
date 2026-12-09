//! Turns the native prototypes of vi-decompiler into the Rust source of `vi-natives`: one `unsafe fn` per command,
//! and a type per type the prototypes name. A command known only by its hash is the function `_0x…`, that hash in
//! small letters.

mod emit;
pub mod kind;
pub mod layout;
pub mod names;
pub mod prototypes;

use std::{collections::HashSet, fmt};

pub use emit::GeneratedFile;
use emit::{Passed, Wrapper};
use kind::KindError;
use layout::{LayoutError, Layouts};
use prototypes::{Alias, Aliases, InputError, Prototype};

#[derive(Debug, PartialEq, Eq)]
pub enum GenerateError {
  Prototypes(InputError),
  Names(InputError),
  Layouts(LayoutError),
  /// The name table names a command the prototypes do not have.
  NoPrototype {
    hash: u64,
    name: String,
  },
  /// A value of the command is of a kind the generator cannot pass.
  Kind {
    command: String,
    error: KindError,
  },
  /// Two commands come out under one function name.
  SameName {
    function: String,
  },
}

impl fmt::Display for GenerateError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      GenerateError::Prototypes(error) => write!(f, "the prototypes: {error}"),
      GenerateError::Names(error) => write!(f, "the names: {error}"),
      GenerateError::Layouts(error) => write!(f, "{error}"),
      GenerateError::NoPrototype { hash, name } => {
        write!(
          f,
          "the names have {name} for 0x{hash:016X}, which the prototypes do not have"
        )
      }
      GenerateError::Kind { command, error } => write!(f, "{command}: {error}"),
      GenerateError::SameName { function } => write!(f, "two commands would both be the function `{function}`"),
    }
  }
}

impl std::error::Error for GenerateError {}

/// The source for the commands of `prototypes` (the text of `native-prototypes.json`), named and scored by `names`
/// (the text of `native-names.tsv`) where it has them. A type the generator does not know stops the generation:
/// every prototype is one somebody has worked out, so the generator is what is behind.
pub fn generate(prototypes: &str, names: Option<&str>) -> Result<Vec<GeneratedFile>, GenerateError> {
  let prototypes = prototypes::parse(prototypes).map_err(GenerateError::Prototypes)?;
  let aliases = names
    .map(prototypes::parse_aliases)
    .transpose()
    .map_err(GenerateError::Names)?
    .unwrap_or_default();
  let layouts = Layouts::load().map_err(GenerateError::Layouts)?;
  unknown_alias(&prototypes, &aliases)?;

  let mut wrappers = prototypes
    .iter()
    .map(|prototype| wrapper(prototype, aliases.get(&prototype.hash), &layouts))
    .collect::<Result<Vec<_>, _>>()?;
  wrappers.sort_by(|a, b| a.function.cmp(&b.function));
  let mut taken = HashSet::new();
  if let Some(twice) = wrappers.iter().find(|wrapper| !taken.insert(&wrapper.function)) {
    return Err(GenerateError::SameName {
      function: twice.function.clone(),
    });
  }
  Ok(emit::emit(&wrappers, &layouts))
}

fn unknown_alias(prototypes: &[Prototype], aliases: &Aliases) -> Result<(), GenerateError> {
  let known: HashSet<u64> = prototypes.iter().map(|prototype| prototype.hash).collect();
  // The lowest of them, so the same one is reported every time.
  match aliases
    .iter()
    .filter(|(hash, _)| !known.contains(hash))
    .min_by_key(|(hash, _)| **hash)
  {
    Some((hash, alias)) => Err(GenerateError::NoPrototype {
      hash: *hash,
      name: alias.name.clone(),
    }),
    None => Ok(()),
  }
}

fn wrapper(prototype: &Prototype, alias: Option<&Alias>, layouts: &Layouts) -> Result<Wrapper, GenerateError> {
  // The name table is the later word on a name, as it is in vi-decompiler.
  let name = alias.map(|alias| &alias.name).or(prototype.name.as_ref());
  let command = name.map_or_else(|| format!("_0x{:016X}", prototype.hash), Clone::clone);
  let kind = |error| GenerateError::Kind {
    command: command.clone(),
    error,
  };
  let labels = names::labels(prototype.parameters.iter().map(|parameter| parameter.name.as_str()));
  let identifiers = names::parameters(prototype.parameters.iter().map(|parameter| parameter.name.as_str()));
  let params = prototype
    .parameters
    .iter()
    .zip(identifiers.into_iter().zip(labels))
    .map(|(parameter, (name, label))| {
      Ok(Passed {
        name,
        label,
        param: kind::param(layouts, parameter).map_err(kind)?,
        nullable: parameter.nullable,
      })
    })
    .collect::<Result<_, GenerateError>>()?;
  Ok(Wrapper {
    hash: prototype.hash,
    function: match name {
      Some(name) => names::function(name),
      None => format!("_0x{:016x}", prototype.hash),
    },
    named: name.is_some(),
    confidence: alias.and_then(|alias| alias.confidence),
    comment: prototype.comment.clone(),
    params,
    ret: kind::ret(layouts, &prototype.result).map_err(kind)?,
    command,
  })
}
