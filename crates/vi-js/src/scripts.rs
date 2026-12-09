//! The scripts that are loaded, each in an engine of its own, and what passes between them.

use std::{
  fs, io,
  path::PathBuf,
  sync::Arc,
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use rquickjs::{CatchResultExt, Ctx, Function, Module, Object, Value, object::Property};
use tracing::{error, info, warn};

use crate::{
  ScriptError, describe, drain,
  exchange::Copied,
  folders::{Folders, Listed},
  meter::Meter,
  modules::Modules,
  realm::Realm,
  storage,
};

/// The file of a script that is a folder, the one that runs.
pub const MAIN: &str = "main.js";
/// Where a script keeps what its `main.js` exports, for other scripts to call.
const EXPORTS: &str = "__viExports";

/// A script as found: a `.js` file of the scripts folder, or a folder of it with `main.js` in it.
pub struct Entry {
  /// The file's name (`hello.js`) or the folder's (`racing`).
  pub name: String,
  /// The name of the module that runs: `hello.js`, `racing/main.js`.
  module: String,
  source: String,
  /// For a folder, its module name prefix (`racing/`) and where it is.
  folder: Option<(String, PathBuf)>,
}

impl Entry {
  /// A script of one file, given as text.
  pub fn text(name: &str, source: &str) -> Self {
    Self {
      name: name.to_owned(),
      module: name.to_owned(),
      source: source.to_owned(),
      folder: None,
    }
  }
}

/// The script `listed`, read from its folder.
fn entry_of(listed: &Listed) -> io::Result<Entry> {
  let name = listed.name.clone();
  let path = listed.dir.join(&name);
  if !path.is_dir() {
    return Ok(Entry {
      module: name.clone(),
      source: fs::read_to_string(&path)?,
      folder: None,
      name,
    });
  }
  Ok(Entry {
    module: format!("{name}/{MAIN}"),
    source: fs::read_to_string(path.join(MAIN))?,
    folder: Some((format!("{name}/"), path)),
    name,
  })
}

pub struct Registry {
  budget: Duration,
  /// The scripts count time from here.
  started: Instant,
  /// The folders the scripts are of, once they are run: where a script that another imports is found if it is not
  /// loaded yet.
  folders: Mutex<Option<Folders>>,
  loaded: Mutex<Vec<Arc<Realm>>>,
  /// The scripts being loaded, outermost first: one that imports another of them imports in a circle.
  loading: Mutex<Vec<String>>,
  meter: Meter,
}

impl Registry {
  pub fn new(budget: Duration) -> Arc<Self> {
    Arc::new(Self {
      budget,
      started: Instant::now(),
      folders: Mutex::new(None),
      loaded: Mutex::new(Vec::new()),
      loading: Mutex::new(Vec::new()),
      meter: Meter::default(),
    })
  }

  pub fn micros(&self, now: Instant) -> u64 {
    now.saturating_duration_since(self.started).as_micros() as u64
  }

  pub fn budget(&self) -> Duration {
    self.budget
  }

  pub fn meter(&self) -> &Meter {
    &self.meter
  }

  pub fn set_folders(&self, folders: &Folders) {
    *self.folders.lock() = Some(folders.clone());
    let dirs: Vec<PathBuf> = folders.folders.iter().map(|folder| folder.dir.clone()).collect();
    crate::ui::folders_are(&dirs);
  }

  /// The database the scripts' `localStorage` is kept in, once the scripts are of folders.
  pub fn storage_file(&self) -> Option<PathBuf> {
    let folders = self.folders.lock();
    folders.as_ref().map(|folders| folders.off_dir.join(storage::FILE))
  }

  pub fn names(&self) -> Vec<String> {
    self.loaded.lock().iter().map(|realm| realm.name.clone()).collect()
  }

  pub fn realms(&self) -> Vec<Arc<Realm>> {
    self.loaded.lock().clone()
  }

  /// Takes the script `name` out, with all it held and was waiting for. Scripts that import it fail to call it
  /// until it is loaded again. Whether it was loaded.
  pub fn unload(&self, name: &str) -> bool {
    let mut loaded = self.loaded.lock();
    let before = loaded.len();
    loaded.retain(|realm| realm.name != name);
    before != loaded.len()
  }

  /// Loads the script `name` of the scripts folder again, from its files as they are now.
  pub fn reload(self: &Arc<Self>, name: &str, now: Instant) -> Result<(), ScriptError> {
    self.unload(name);
    let entry = self.entry(name).map_err(ScriptError)?;
    self.load(&entry, now)
  }

  /// The loaded script `name`: a folder of that name, or else a file of that name with `.js`.
  fn find(&self, name: &str) -> Option<Arc<Realm>> {
    let loaded = self.loaded.lock();
    let named = |wanted: &str| loaded.iter().find(|realm| realm.name == wanted).cloned();
    named(name).or_else(|| named(&format!("{name}.js")))
  }

  /// Loads `entry` in an engine of its own and runs it to its first `await`, with the scripts it imports before
  /// it. A script that is loaded already is left as it is.
  pub fn load(self: &Arc<Self>, entry: &Entry, now: Instant) -> Result<(), ScriptError> {
    if self.find(&entry.name).is_some() {
      return Ok(());
    }
    {
      let mut loading = self.loading.lock();
      if loading.contains(&entry.name) {
        let circle = [loading.as_slice(), std::slice::from_ref(&entry.name)]
          .concat()
          .join(" -> ");
        return Err(ScriptError(format!(
          "the scripts import each other in a circle: {circle}"
        )));
      }
      loading.push(entry.name.clone());
    }
    let loaded = self.start(entry, now);
    self.loading.lock().retain(|name| *name != entry.name);
    let realm = loaded.map_err(ScriptError)?;
    info!(script = %entry.name, "script loaded");
    self.loaded.lock().push(Arc::new(realm));
    Ok(())
  }

  fn start(self: &Arc<Self>, entry: &Entry, now: Instant) -> Result<Realm, String> {
    let modules = Modules {
      folder: entry.folder.clone(),
      registry: Arc::downgrade(self),
    };
    let realm = Realm::new(&entry.name, modules, Arc::downgrade(self), false)?;
    let deadline = Instant::now() + self.budget;
    realm.enter(self.micros(now), false, Some(deadline), |ctx| {
      run_module(ctx, &entry.module, &entry.source)
    })??;
    Ok(realm)
  }

  /// The names of the functions the script `name` exports, which is loaded first if it is not yet.
  pub fn exports_of(self: &Arc<Self>, name: &str) -> Result<Vec<String>, String> {
    if self.find(name).is_none() {
      let entry = self.entry(name)?;
      self
        .load(&entry, Instant::now())
        .map_err(|error| format!("{name} did not load: {error}"))?;
    }
    let realm = self.find(name).ok_or_else(|| format!("{name} did not load"))?;
    realm.enter(self.micros(Instant::now()), false, None, function_names)?
  }

  /// The script `name` of the folders, not loaded yet.
  fn entry(&self, name: &str) -> Result<Entry, String> {
    let folders = self
      .folders
      .lock()
      .clone()
      .ok_or_else(|| format!("there is no script {name}"))?;
    let wanted = format!("{name}.js");
    let off = folders
      .off()
      .map_err(|error| format!("{}: {error}", folders.off_dir.display()))?;
    if off.iter().any(|listed| *listed == name || *listed == wanted) {
      return Err(format!("{name} is turned off"));
    }
    let listed = folders
      .scripts()
      .scripts
      .into_iter()
      .find(|listed| listed.shadowed_by.is_none() && (listed.name == name || listed.name == wanted))
      .ok_or_else(|| format!("there is no script {name} in {}", shown(&folders)))?;
    entry_of(&listed).map_err(|error| format!("{}: {error}", listed.dir.display()))
  }

  /// Calls the function `export` of the script `name` with `args`, inside that script, and stops it at `deadline`:
  /// the caller's, whose time it takes.
  pub fn call(
    self: &Arc<Self>,
    name: &str,
    export: &str,
    args: Vec<Copied>,
    deadline: Option<Instant>,
  ) -> Result<Copied, String> {
    let realm = self.find(name).ok_or_else(|| format!("{name} is not loaded"))?;
    let called = format!("{name}.{export}");
    realm.enter(self.micros(Instant::now()), false, deadline, |ctx| {
      let exports: Object<'_> = ctx.globals().get(EXPORTS).map_err(|error| error.to_string())?;
      let function: Option<Function<'_>> = exports.get(export).ok();
      let function = function.ok_or_else(|| format!("{name} exports no function {export} (any more)"))?;
      let args = args
        .into_iter()
        .map(|arg| arg.into_value(ctx))
        .collect::<rquickjs::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
      let returned: Value<'_> = function
        .call((rquickjs::function::Rest(args),))
        .catch(ctx)
        .map_err(|caught| format!("{called} threw: {caught}"))?;
      Copied::of(&returned).map_err(|why| format!("{called} returned {why}"))
    })?
  }

  /// Gives each script its turn: resolves its waits that are due at `now`, and runs what that wakes.
  pub fn tick(&self, now: Instant) {
    for realm in self.realms() {
      let deadline = Instant::now() + self.budget;
      let turn = || realm.enter(self.micros(now), true, Some(deadline), drain);
      if let Err(error) = self.meter.turn(&realm.name, turn) {
        error!(target: "script", script = %realm.name, %error, "no turn");
      }
      realm.keep(now);
    }
  }
}

/// Runs the module `name` as a script's own, to its first `await`, and keeps what it exports for other scripts.
fn run_module(ctx: &Ctx<'_>, name: &str, source: &str) -> Result<(), String> {
  let declared = Module::declare(ctx.clone(), name, source)
    .catch(ctx)
    .map_err(|caught| caught.to_string())?;
  let (module, loaded) = declared.eval().catch(ctx).map_err(|caught| caught.to_string())?;
  let exports = module.namespace().map_err(|error| error.to_string())?;
  ctx
    .globals()
    .prop(EXPORTS, Property::from(exports))
    .map_err(|error| error.to_string())?;
  drain(ctx);
  // A script that threw before its first `await` has failed to load; one that is waiting has not.
  match loaded.result::<Value<'_>>() {
    Some(Err(_)) => Err(describe(ctx, ctx.catch())),
    _ => Ok(()),
  }
}

/// The names of the functions the script exports.
fn function_names(ctx: &Ctx<'_>) -> Result<Vec<String>, String> {
  let exports: Object<'_> = ctx.globals().get(EXPORTS).map_err(|error| error.to_string())?;
  let mut names = Vec::new();
  for key in exports.keys::<String>() {
    let key = key.map_err(|error| error.to_string())?;
    // An export a script has not reached yet (after an `await`) is not one to offer.
    if exports.get::<_, Value<'_>>(&key).is_ok_and(|value| value.is_function()) {
      names.push(key);
    }
  }
  Ok(names)
}

/// The folders, as an error names them.
fn shown(folders: &Folders) -> String {
  let dirs: Vec<String> = folders
    .folders
    .iter()
    .map(|folder| folder.dir.display().to_string())
    .collect();
  dirs.join(", ")
}

/// Loads every script of `folders` that is not turned off, each with the scripts it imports, and logs what did not
/// load and why: a folder that is not there, a name an earlier folder has, a script that failed. `Err` when the
/// list of the scripts turned off cannot be read: nothing is loaded then, rather than what was turned off.
pub fn load_all(registry: &Arc<Registry>, folders: &Folders, now: Instant) -> io::Result<()> {
  registry.set_folders(folders);
  let off = folders.off()?;
  let listing = folders.scripts();
  for (dir, error) in &listing.unread {
    if error.kind() == io::ErrorKind::NotFound {
      info!(dir = %dir.display(), "no such scripts folder: nothing to run from it");
    } else {
      warn!(dir = %dir.display(), %error, "a scripts folder could not be read");
    }
  }
  for listed in listing.scripts.iter().filter(|listed| !off.contains(&listed.name)) {
    load_listed(registry, listed, now);
  }
  Ok(())
}

/// Loads one script of the folders, or logs why not, under the target of what scripts write, so that it shows with
/// their lines.
fn load_listed(registry: &Arc<Registry>, listed: &Listed, now: Instant) {
  let name = &listed.name;
  if let Some(first) = &listed.shadowed_by {
    let (dir, first) = (listed.dir.display(), first.display());
    warn!(
      target: "script", script = %name,
      "not loaded from {dir}: {first} has a script of this name, which is the one loaded"
    );
    return;
  }
  let loaded = entry_of(listed)
    .map_err(|error| ScriptError(error.to_string()))
    .and_then(|entry| registry.load(&entry, now));
  if let Err(error) = loaded {
    error!(target: "script", script = %name, "not loaded: {error}");
  }
}
