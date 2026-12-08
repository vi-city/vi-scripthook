//! Turns the native catalog into the Rust source of `vi-natives`: one `unsafe fn` per command, in a file per
//! namespace. A command the catalog knows only by its hash is the function `_0x…`, that hash in small letters.

pub mod catalog;
mod emit;
pub mod kind;
pub mod names;

use std::{collections::HashSet, fmt};

use catalog::{CatalogError, Native, Patch, Patches, Value};
pub use emit::GeneratedFile;
use emit::Wrapper;
use kind::KindError;

#[derive(Debug, PartialEq, Eq)]
pub enum GenerateError {
  Catalog(CatalogError),
  Patches(CatalogError),
  /// A value of the command is of a kind the generator cannot pass.
  Kind {
    command: String,
    error: KindError,
  },
  /// Two commands of one namespace come out under one function name.
  SameName {
    namespace: String,
    function: String,
  },
}

impl fmt::Display for GenerateError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      GenerateError::Catalog(error) => write!(f, "the catalog: {error}"),
      GenerateError::Patches(error) => write!(f, "the patches: {error}"),
      GenerateError::Kind { command, error } => write!(f, "{command}: {error}"),
      GenerateError::SameName { namespace, function } => {
        write!(f, "two commands of {namespace} would both be the function `{function}`")
      }
    }
  }
}

impl std::error::Error for GenerateError {}

#[derive(Debug, PartialEq, Eq)]
pub struct Generated {
  pub files: Vec<GeneratedFile>,
  /// The commands left without a wrapper, by hash: see [`generate`].
  pub skipped: Vec<(u64, KindError)>,
}

/// The source for the commands of `catalog` (the text of `natives.json`), corrected by `patches` (the text of
/// `native-patches.json`).
///
/// A value the generator cannot pass stops the generation when its command has a name: someone has looked at that
/// command, so the generator is what is behind. A command known only by its hash is skipped instead, and reported:
/// its signature is the catalog's guess, and some of those describe nothing that can be passed.
pub fn generate(catalog: &str, patches: Option<&str>) -> Result<Generated, GenerateError> {
  let natives = catalog::parse(catalog).map_err(GenerateError::Catalog)?;
  let patches = patches
    .map(catalog::parse_patches)
    .transpose()
    .map_err(GenerateError::Patches)?
    .unwrap_or_default();

  let mut wrappers = Vec::new();
  let mut taken = HashSet::new();
  let mut skipped = Vec::new();
  for native in &natives {
    let wrapper = match wrapper(native, &patches) {
      Ok(wrapper) => wrapper,
      Err(GenerateError::Kind { error, .. }) if !native.is_named() => {
        skipped.push((native.hash, error));
        continue;
      }
      Err(error) => return Err(error),
    };
    if !taken.insert((native.namespace.clone(), wrapper.function.clone())) {
      return Err(GenerateError::SameName {
        namespace: wrapper.namespace,
        function: wrapper.function,
      });
    }
    wrappers.push(wrapper);
  }
  // `emit` wants one run per namespace; the sort is stable, so commands keep the catalog's order within it.
  wrappers.sort_by(|a, b| a.namespace.cmp(&b.namespace));
  Ok(Generated {
    files: emit::emit(&wrappers, names::module),
    skipped,
  })
}

fn wrapper(native: &Native, patches: &Patches) -> Result<Wrapper, GenerateError> {
  let kind = |error| GenerateError::Kind {
    command: native.name.clone(),
    error,
  };
  let patch = |param: &Value| patches.get(&native.hash)?.get(&param.name);
  let names = names::parameters(native.params.iter().map(|param| match patch(param) {
    Some(Patch::Value { name: Some(name), .. }) => name.as_str(),
    _ => param.name.as_str(),
  }));
  let params = native
    .params
    .iter()
    .zip(names)
    .map(|(param, name)| Ok((name, kind::param(param, patch(param)).map_err(kind)?)))
    .collect::<Result<_, GenerateError>>()?;
  Ok(Wrapper {
    hash: native.hash,
    namespace: native.namespace.clone(),
    command: native.name.clone(),
    confidence: native.confidence.clone(),
    function: function_name(native),
    params,
    ret: kind::ret(&native.ret).map_err(kind)?,
  })
}

fn function_name(native: &Native) -> String {
  if native.is_named() {
    names::function(&native.name)
  } else {
    format!("_0x{:016x}", native.hash)
  }
}
