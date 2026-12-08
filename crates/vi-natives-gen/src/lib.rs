//! Turns the native catalog into the Rust source of `vi-natives`: one `unsafe fn` per named command, in a file per
//! namespace.

pub mod catalog;
mod emit;
pub mod kind;
pub mod names;

use std::{collections::HashSet, fmt};

use catalog::{CatalogError, Native, Patches};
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

/// The source for the named commands of `catalog` (the text of `natives.json`), corrected by `patches` (the text of
/// `native-patches.json`).
pub fn generate(catalog: &str, patches: Option<&str>) -> Result<Vec<GeneratedFile>, GenerateError> {
  let natives = catalog::parse(catalog).map_err(GenerateError::Catalog)?;
  let patches = patches
    .map(catalog::parse_patches)
    .transpose()
    .map_err(GenerateError::Patches)?
    .unwrap_or_default();

  let mut wrappers = Vec::new();
  let mut taken = HashSet::new();
  for native in natives.iter().filter(|native| native.is_named()) {
    let wrapper = wrapper(native, &patches)?;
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
  Ok(emit::emit(&wrappers, names::module))
}

fn wrapper(native: &Native, patches: &Patches) -> Result<Wrapper, GenerateError> {
  let kind = |error| GenerateError::Kind {
    command: native.name.clone(),
    error,
  };
  let patched = patches.get(&native.hash);
  let names = names::parameters(native.params.iter().map(|param| param.name.as_str()));
  let params = native
    .params
    .iter()
    .zip(names)
    .map(|(param, name)| {
      let patch = patched.and_then(|patched| patched.get(&param.name)).copied();
      Ok((name, kind::param(param, patch).map_err(kind)?))
    })
    .collect::<Result<_, GenerateError>>()?;
  Ok(Wrapper {
    hash: native.hash,
    namespace: native.namespace.clone(),
    command: native.name.clone(),
    confidence: native.confidence.clone(),
    function: names::function(&native.name),
    params,
    ret: kind::ret(&native.ret).map_err(kind)?,
  })
}
