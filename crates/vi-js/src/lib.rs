#![doc = include_str!("../README.md")]

mod bridge;
mod console;
pub mod declare;
mod eval;
mod exchange;
mod marshal;
mod modules;
mod realm;
mod scripts;
mod timers;
pub mod turned_off;

use std::{
  fmt, io,
  path::Path,
  sync::Arc,
  time::{Duration, Instant},
};

use rquickjs::{Ctx, Exception, Value};
use tracing::error;

use crate::{
  modules::Modules,
  realm::Realm,
  scripts::{Entry, Registry},
};

/// The scripts, each in an engine of its own (`realm`), and an engine for code run on request (`eval`).
///
/// It may be used from any thread, by one at a time: the game runs its scripts on several, and the tick comes on
/// whichever of them is first in a frame.
pub struct Engine {
  registry: Arc<Registry>,
  snippets: Realm,
}

/// The engine could not be set up.
#[derive(Debug)]
pub struct EngineError(String);

impl fmt::Display for EngineError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "the script engine did not start: {}", self.0)
  }
}

impl std::error::Error for EngineError {}

/// A script did not load: it does not parse, or its first run threw.
#[derive(Debug, PartialEq, Eq)]
pub struct ScriptError(pub String);

impl fmt::Display for ScriptError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl std::error::Error for ScriptError {}

impl Engine {
  /// `budget` is how long each script may run in one tick before the engine stops it: a script that never yields
  /// would otherwise freeze the game.
  pub fn new(budget: Duration) -> Result<Self, EngineError> {
    let registry = Registry::new(budget);
    let modules = Modules {
      folder: None,
      registry: Arc::downgrade(&registry),
    };
    let snippets = Realm::new(SNIPPETS, modules, Arc::downgrade(&registry), true).map_err(EngineError)?;
    Ok(Self { registry, snippets })
  }

  /// Loads the script `source`, one file named `name`, in an engine of its own, and runs it to its first `await`.
  pub fn run(&self, name: &str, source: &str, now: Instant) -> Result<(), ScriptError> {
    self.registry.load(&Entry::text(name, source), now)
  }

  /// Runs every script of `dir`: each `.js` file, and each folder with a `main.js`, in name order but for the
  /// scripts another imports, which come before it. Returns the names of those loaded; the others are logged.
  pub fn run_dir(&self, dir: &Path, now: Instant) -> io::Result<Vec<String>> {
    scripts::load_dir(&self.registry, dir, now)?;
    Ok(self.loaded())
  }

  /// The names of the scripts loaded, in name order.
  pub fn loaded(&self) -> Vec<String> {
    let mut loaded = self.registry.names();
    loaded.sort();
    loaded
  }

  /// Stops the script `name` and takes it out, with all it held. Whether it was loaded.
  pub fn unload(&self, name: &str) -> bool {
    self.registry.unload(name)
  }

  /// Loads the script `name` of the folder `run_dir` ran again, from its files as they are now; or for the first
  /// time, as when it is turned on.
  pub fn reload_script(&self, name: &str, now: Instant) -> Result<(), ScriptError> {
    self.registry.reload(name, now)
  }

  /// Starts `source` in the engine of code run on request, and runs it to its first `await`: the body of an async
  /// function, or a single expression. Returns the number to ask for its result by. It may import a script with
  /// `await import("script:<name>")`.
  pub fn eval(&self, source: &str, now: Instant) -> Result<u32, ScriptError> {
    let deadline = Instant::now() + self.registry.budget();
    self
      .snippets
      .enter(self.registry.micros(now), false, Some(deadline), |ctx| {
        let id = eval::start(ctx, source).map_err(ScriptError)?;
        drain(ctx);
        Ok(id)
      })
      .map_err(ScriptError)?
  }

  /// What the code started under `id` came to: its value as text, or what it threw. `None` while it is running, and
  /// once the result has been taken.
  pub fn eval_result(&self, id: u32) -> Option<Result<String, String>> {
    self.snippets.read(|ctx| eval::result(ctx, id))
  }

  /// Gives every script its turn: resolves its waits that are due at `now`, and runs what that wakes.
  pub fn tick(&self, now: Instant) {
    self.registry.tick(now);
    let deadline = Instant::now() + self.registry.budget();
    if let Err(error) = self
      .snippets
      .enter(self.registry.micros(now), true, Some(deadline), drain)
    {
      error!(target: "script", %error, "code run on request had no turn");
    }
  }
}

/// The name the engine of code run on request goes by, which no file can have.
const SNIPPETS: &str = "<run on request>";

/// Runs everything that is ready to run: the continuations of promises that have settled.
///
/// Known limit: it stops at the first failure, which is how a script that outran the tick's time ends. Whatever was
/// queued behind it runs in the next tick; going on here would stop those scripts too, the time being spent.
pub(crate) fn drain(ctx: &Ctx<'_>) {
  if let Err(error) = ctx.drain_jobs() {
    error!(target: "script", "{error}");
  }
}

/// A thrown value as text: an error's message and stack, anything else as a string.
pub(crate) fn describe<'js>(ctx: &Ctx<'js>, thrown: Value<'js>) -> String {
  let exception = thrown.as_object().cloned().and_then(Exception::from_object);
  match exception {
    Some(exception) => {
      let message = exception.message().unwrap_or_default();
      let stack = exception.stack().unwrap_or_default();
      format!("{message}\n{stack}").trim_end().to_owned()
    }
    None => match ctx.json_stringify(thrown) {
      Ok(Some(text)) => text
        .to_string()
        .unwrap_or_else(|_| "a value that is not text".to_owned()),
      _ => "a value that cannot be shown".to_owned(),
    },
  }
}
