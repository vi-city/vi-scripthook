//! What a script may import, and from where.
//!
//! A module is named by its path from the scripts folder, with `/`: `racing/main.js`, `racing/ui/hud.js`. A script
//! imports the files of its own folder by a relative path (`./ui/hud.js`), and other scripts by name
//! (`script:racing`), whose module is made here: a function for each function the other script's `main.js` exports,
//! which calls it there (`exchange`).

use std::{fs, path::PathBuf, sync::Weak};

use rquickjs::{
  Ctx, Error, Module,
  loader::{ImportAttributes, Loader, Resolver},
  module::Declared,
};

use crate::scripts::Registry;

pub const SCRIPT_PREFIX: &str = "script:";

/// The resolver and the loader of one script's engine.
#[derive(Clone)]
pub struct Modules {
  /// The script's own folder, by its module name prefix (`racing/`), and where it is. `None` for a script that has
  /// no folder: one file, or code given as text.
  pub folder: Option<(String, PathBuf)>,
  pub registry: Weak<Registry>,
}

impl Resolver for Modules {
  fn resolve<'js>(
    &mut self,
    _ctx: &Ctx<'js>,
    base: &str,
    name: &str,
    _attributes: Option<ImportAttributes<'js>>,
  ) -> rquickjs::Result<String> {
    let refuse = |why: &str| Error::new_resolving_message(base, name, why);
    if name.starts_with(SCRIPT_PREFIX) {
      return Ok(name.to_owned());
    }
    if !(name.starts_with("./") || name.starts_with("../")) {
      return Err(refuse(
        "a script imports the files of its own folder by a path that starts with ./ or ../, and other scripts as \
         script:<name>",
      ));
    }
    let Some((prefix, _)) = &self.folder else {
      return Err(refuse(
        "only a script that is a folder has files to import; this one imports other scripts only, as script:<name>",
      ));
    };
    if !name.ends_with(".js") {
      return Err(refuse("a module is a .js file, named with its ending"));
    }
    let resolved = join(base, name).ok_or_else(|| refuse("the path leads out of the scripts folder"))?;
    if resolved.starts_with(prefix.as_str()) {
      Ok(resolved)
    } else {
      Err(refuse(
        "a script imports only the files of its own folder; another script is imported as script:<name>",
      ))
    }
  }
}

/// `name` relative to the folder of the module `base`, with `.` and `..` worked out. `None` above the top.
fn join(base: &str, name: &str) -> Option<String> {
  let mut parts: Vec<&str> = base.split('/').collect();
  parts.pop();
  for part in name.split('/') {
    match part {
      "" | "." => {}
      ".." => {
        parts.pop()?;
      }
      part => parts.push(part),
    }
  }
  Some(parts.join("/"))
}

impl Loader for Modules {
  fn load<'js>(
    &mut self,
    ctx: &Ctx<'js>,
    name: &str,
    _attributes: Option<ImportAttributes<'js>>,
  ) -> rquickjs::Result<Module<'js, Declared>> {
    let source = match name.strip_prefix(SCRIPT_PREFIX) {
      Some(script) => {
        let registry = self.registry.upgrade().ok_or_else(|| Error::new_loading(name))?;
        let exports = Registry::exports_of(&registry, script).map_err(|why| Error::new_loading_message(name, why))?;
        proxy(script, &exports)
      }
      None => {
        let (_, dir) = self.folder.as_ref().ok_or_else(|| Error::new_loading(name))?;
        // `dir` is the script's folder, and module names start from the scripts folder above it.
        let path = dir.parent().unwrap_or(dir).join(name);
        fs::read_to_string(&path).map_err(|error| Error::new_loading_message(name, error.to_string()))?
      }
    };
    Module::declare(ctx.clone(), name, source)
  }
}

/// The module `script:<script>`: one function for each of `exports`, which calls the one of that name there.
fn proxy(script: &str, exports: &[String]) -> String {
  let quoted = |text: &str| serde_json::to_string(text).expect("a string is JSON");
  let mut source = String::from("const call = globalThis.__viCall;\n");
  for (index, export) in exports.iter().enumerate() {
    source.push_str(&format!(
      "const e{index} = (...args) => call({}, {}, ...args);\nexport {{ e{index} as {} }};\n",
      quoted(script),
      quoted(export),
      quoted(export),
    ));
  }
  source
}
