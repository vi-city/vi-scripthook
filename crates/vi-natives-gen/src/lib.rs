//! Turns the native prototypes of vi-decompiler into the Rust source of `vi-natives`: one `unsafe fn` per command,
//! and a type per type the prototypes name. A command known only by its hash is the function `_0x…`, that hash in
//! small letters.

mod emit;
pub mod family;
pub mod kind;
pub mod layout;
pub mod names;
pub mod prototypes;
pub mod tasks;

use std::{collections::HashSet, fmt};

pub use emit::GeneratedFile;
use emit::{Passed, Wrapper};
use family::{Families, FamilyError};
use kind::{KindError, Param, Plain};
use layout::{LayoutError, Layouts};
use prototypes::{InputError, Name, Prototype};
use tasks::Task;

#[derive(Debug, PartialEq, Eq)]
pub enum GenerateError {
  Prototypes(InputError),
  Names(InputError),
  Aliases(InputError),
  Subtypes(InputError),
  Tasks(InputError),
  Family(FamilyError),
  Layouts(LayoutError),
  /// The name table or the alias table names a command the prototypes do not have.
  NoPrototype {
    hash: u64,
    name: String,
  },
  /// A value of the command is of a kind the generator cannot pass.
  Kind {
    command: String,
    error: KindError,
  },
  /// The command returns a task, and the table of tasks does not say what of.
  NoTask {
    command: String,
  },
  /// The table of tasks has the command, which is not one that returns a task for a token and a type's index, the
  /// index last.
  NotAsync {
    command: String,
  },
  /// Two commands come out under one function name, by their names or their aliases.
  SameName {
    function: String,
  },
}

impl fmt::Display for GenerateError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      GenerateError::Prototypes(error) => write!(f, "the prototypes: {error}"),
      GenerateError::Names(error) => write!(f, "the names: {error}"),
      GenerateError::Aliases(error) => write!(f, "the aliases: {error}"),
      GenerateError::Subtypes(error) => write!(f, "the subtypes: {error}"),
      GenerateError::Tasks(error) => write!(f, "the tasks: {error}"),
      GenerateError::Family(error) => write!(f, "the subtypes: {error}"),
      GenerateError::Layouts(error) => write!(f, "{error}"),
      GenerateError::NoPrototype { hash, name } => {
        write!(
          f,
          "the tables have {name} for 0x{hash:016X}, which the prototypes do not have"
        )
      }
      GenerateError::Kind { command, error } => write!(f, "{command}: {error}"),
      GenerateError::NoTask { command } => {
        write!(
          f,
          "{command} returns a task, and the table of tasks does not say what of"
        )
      }
      GenerateError::NotAsync { command } => write!(
        f,
        "the table of tasks has {command}, which does not return a task for a token and a type's index"
      ),
      GenerateError::SameName { function } => write!(f, "two commands would both be the function `{function}`"),
    }
  }
}

impl std::error::Error for GenerateError {}

/// The files of vi-decompiler the source is generated from, as text. Only the prototypes must be there.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
  /// `native-prototypes.json`: what every command takes and returns.
  pub prototypes: &'a str,
  /// `native-names.tsv`: the commands' names, and how sure each is.
  pub names: Option<&'a str>,
  /// `native-aliases.tsv`: the other names a command is known by.
  pub aliases: Option<&'a str>,
  /// `native-subtypes.tsv`: the types that are another type with more known of it.
  pub subtypes: Option<&'a str>,
  /// `native-tasks.tsv`: what the task of each async command is of. With it, every command that returns a task
  /// must be there.
  pub tasks: Option<&'a str>,
}

impl<'a> Inputs<'a> {
  pub fn new(prototypes: &'a str) -> Self {
    Self {
      prototypes,
      names: None,
      aliases: None,
      subtypes: None,
      tasks: None,
    }
  }
}

/// The source for the commands of the prototypes. A type the generator does not know stops the generation: every
/// prototype is one somebody has worked out, so the generator is what is behind.
pub fn generate(inputs: &Inputs<'_>) -> Result<Vec<GeneratedFile>, GenerateError> {
  let prototypes = prototypes::parse(inputs.prototypes).map_err(GenerateError::Prototypes)?;
  let names = inputs
    .names
    .map(prototypes::parse_names)
    .transpose()
    .map_err(GenerateError::Names)?
    .unwrap_or_default();
  let aliases = inputs
    .aliases
    .map(prototypes::parse_aliases)
    .transpose()
    .map_err(GenerateError::Aliases)?
    .unwrap_or_default();
  let subtypes = inputs
    .subtypes
    .map(prototypes::parse_subtypes)
    .transpose()
    .map_err(GenerateError::Subtypes)?
    .unwrap_or_default();
  let tasks = inputs
    .tasks
    .map(tasks::parse)
    .transpose()
    .map_err(GenerateError::Tasks)?;
  let layouts = Layouts::load().map_err(GenerateError::Layouts)?;
  let families = Families::new(&subtypes, &layouts).map_err(GenerateError::Family)?;
  let named = names.iter().map(|(hash, name)| (*hash, name.name.as_str()));
  let with_tasks = tasks.iter().flatten().map(|row| (row.hash, row.command.as_str()));
  no_stray_names(
    &prototypes,
    named
      .chain(aliases.iter().map(|(hash, alias)| (*hash, alias.as_str())))
      .chain(with_tasks),
  )?;

  let mut wrappers = prototypes
    .iter()
    .map(|prototype| {
      let also = aliases.iter().filter(|(hash, _)| *hash == prototype.hash);
      let also = also.map(|(_, alias)| alias.clone()).collect();
      let mut wrapper = wrapper(prototype, names.get(&prototype.hash), also, &layouts, &families)?;
      if let Some(tasks) = &tasks {
        wrapper.task = task_of(prototype, &wrapper.command, tasks)?;
      }
      Ok(wrapper)
    })
    .collect::<Result<Vec<_>, _>>()?;
  wrappers.sort_by(|a, b| a.function.cmp(&b.function));
  // A script calls a command by any of its names, so none may be another's.
  let mut taken = HashSet::new();
  for wrapper in &wrappers {
    let also = wrapper.aliases.iter().map(|alias| names::function(alias));
    if let Some(function) = std::iter::once(wrapper.function.clone())
      .chain(also)
      .find(|function| !taken.insert(function.clone()))
    {
      return Err(GenerateError::SameName { function });
    }
  }
  Ok(emit::emit(&wrappers, &layouts, &families))
}

/// Every name and alias is of a command the prototypes have.
fn no_stray_names<'a>(
  prototypes: &[Prototype],
  named: impl Iterator<Item = (u64, &'a str)>,
) -> Result<(), GenerateError> {
  let known: HashSet<u64> = prototypes.iter().map(|prototype| prototype.hash).collect();
  // The lowest of them, so the same one is reported every time.
  match named.filter(|(hash, _)| !known.contains(hash)).min() {
    Some((hash, name)) => Err(GenerateError::NoPrototype {
      hash,
      name: name.to_owned(),
    }),
    None => Ok(()),
  }
}

/// What the table of tasks says the command's task is of: every command that returns a task is there, and only
/// those that take a token for it and the index of its type, the index last.
fn task_of(prototype: &Prototype, command: &str, tasks: &[tasks::Row]) -> Result<Option<Task>, GenerateError> {
  let command = || command.to_owned();
  let returns_task = prototype.result == "managedTask";
  let Some(row) = tasks.iter().find(|row| row.hash == prototype.hash) else {
    return if returns_task {
      Err(GenerateError::NoTask { command: command() })
    } else {
      Ok(None)
    };
  };
  let taken = |ty: &str| {
    let of_type = prototype.parameters.iter().filter(|parameter| parameter.ty == ty);
    of_type.filter(|parameter| parameter.direction.is_none()).count()
  };
  let index_last = prototype.parameters.last().is_some_and(|last| last.ty == "typeIndex");
  if returns_task && index_last && taken("typeIndex") == 1 && taken("managedCancellationToken") == 1 {
    Ok(Some(row.task))
  } else {
    Err(GenerateError::NotAsync { command: command() })
  }
}

fn wrapper(
  prototype: &Prototype,
  named: Option<&Name>,
  aliases: Vec<String>,
  layouts: &Layouts,
  families: &Families,
) -> Result<Wrapper, GenerateError> {
  // The name table is the later word on a name, as it is in vi-decompiler.
  let name = named.map(|named| &named.name).or(prototype.name.as_ref());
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
      let param = kind::param(layouts, parameter, &prototype.parameters).map_err(kind)?;
      Ok(Passed {
        name,
        label,
        param,
        nullable: parameter.nullable,
        widened: matches!(param, Param::Plain(Plain::Opaque { name, .. }) if families.is_extended(name)),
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
    confidence: named.and_then(|named| named.confidence),
    aliases,
    comment: prototype.comment.clone(),
    params,
    ret: kind::ret(layouts, &prototype.result).map_err(kind)?,
    task: None,
    command,
  })
}
