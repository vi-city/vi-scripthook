#![doc = include_str!("../README.md")]

mod abort;
mod bridge;
mod console;
pub mod declare;
mod eval;
mod exchange;
mod folders;
mod heap;
pub mod keys;
mod marshal;
mod math;
mod meter;
mod modules;
mod realm;
mod rejections;
mod scripts;
mod storage;
mod tasks;
mod timers;
mod token;
pub mod turned_off;
pub mod ui;

use std::{
  fmt, io,
  path::Path,
  sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
  },
  time::{Duration, Instant},
};

use rquickjs::{Ctx, Exception, Value};
use tracing::error;

pub use crate::{
  folders::{Folder, Folders, Listed, Listing},
  meter::{CommandCost, Costs, Run, ScriptCost, Timers},
};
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
  /// The number of the last run of code on request.
  runs: AtomicU32,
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
    Ok(Self {
      registry,
      snippets,
      runs: AtomicU32::new(0),
    })
  }

  /// Loads the script `source`, one file named `name`, in an engine of its own, and runs it to its first `await`.
  pub fn run(&self, name: &str, source: &str, now: Instant) -> Result<(), ScriptError> {
    self.registry.load(&Entry::text(name, source), now)
  }

  /// Runs every script of `dir`: each `.js` file, and each folder with a `main.js`, in name order but for the
  /// scripts another imports, which come before it. Returns the names of those loaded; the others are logged.
  pub fn run_dir(&self, dir: &Path, now: Instant) -> io::Result<Vec<String>> {
    self.run_folders(&Folders::one(dir), now)
  }

  /// Runs the scripts of several folders, as `run_dir` those of one: in the folders' order, the first folder to
  /// have a name keeping it.
  pub fn run_folders(&self, folders: &Folders, now: Instant) -> io::Result<Vec<String>> {
    scripts::load_all(&self.registry, folders, now)?;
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

  /// Loads the script `name` of the folders that were run again, from its files as they are now; or for the first
  /// time, as when it is turned on.
  pub fn reload_script(&self, name: &str, now: Instant) -> Result<(), ScriptError> {
    self.registry.reload(name, now)
  }

  /// Starts `source` in the engine of code run on request, and runs it to its first `await`: the body of an async
  /// function, or a single expression. `name` is what to call the run: a snippet's file, as a rule. Returns the
  /// run's number, to ask for its result and to stop it by. It may import a script with
  /// `await import("script:<name>")`.
  pub fn eval(&self, source: &str, name: Option<&str>, now: Instant) -> Result<u32, ScriptError> {
    let id = self.runs.fetch_add(1, Ordering::Relaxed) + 1;
    let deadline = Instant::now() + self.registry.budget();
    let start = |ctx: &Ctx<'_>| {
      eval::start(ctx, id, source, name).map_err(ScriptError)?;
      drain(ctx);
      Ok(id)
    };
    let turn = || {
      self
        .snippets
        .enter(self.registry.micros(now), false, Some(deadline), start)
    };
    self.registry.meter().turn(&run_name(id), turn).map_err(ScriptError)?
  }

  /// What the code started under `id` came to: its value as text, or what it threw. `None` while it is running, and
  /// once the result has been taken.
  pub fn eval_result(&self, id: u32) -> Option<Result<String, String>> {
    self.snippets.read(|ctx| eval::result(ctx, id))
  }

  /// Stops the run `id` of code on request: its timers go, so nothing wakes it again, and what its code comes to
  /// after that is dropped. Whether there was such a run, not over yet.
  pub fn stop_run(&self, id: u32) -> bool {
    match self.snippets.read(|ctx| eval::stop(ctx, id)) {
      Ok(stopped) => stopped,
      Err(error) => {
        error!(run = id, %error, "the run could not be stopped");
        false
      }
    }
  }

  /// The runs of code on request that are not over: the code has not finished, or a timer of it is still to come.
  pub fn runs(&self) -> Vec<Run> {
    let lasting = self.lasting().into_iter();
    lasting
      .map(|run| Run {
        id: run.id,
        name: run.name,
      })
      .collect()
  }

  fn lasting(&self) -> Vec<eval::Lasting> {
    match self.snippets.read(eval::lasting) {
      Ok(lasting) => lasting,
      Err(error) => {
        error!(%error, "the code run on request could not be listed");
        Vec::new()
      }
    }
  }

  /// Gives every script its turn: resolves its waits that are due at `now`, and runs what that wakes.
  pub fn tick(&self, now: Instant) {
    self.registry.meter().begin_tick(now);
    self.registry.tick(now);
    self.tick_runs(now);
    self.snippets.keep(now);
  }

  /// Gives each run of code on request whose timers are due its turn, a run at a time: each has a budget of its own,
  /// and is billed for its own time.
  fn tick_runs(&self, now: Instant) {
    let micros = self.registry.micros(now);
    let no_turn = |error: String| error!(target: "script", %error, "code run on request had no turn");
    let due = match self.snippets.enter(micros, false, None, timers::due) {
      Ok(Ok(due)) => due,
      Ok(Err(error)) => return no_turn(error.to_string()),
      Err(error) => return no_turn(error),
    };
    for run in due {
      let deadline = Instant::now() + self.registry.budget();
      let wake = |ctx: &Ctx<'_>| {
        if let Err(error) = timers::fire(ctx, run) {
          error!(target: "script", run, %error, "its timers could not be started");
        }
        drain(ctx);
      };
      let turn = || self.snippets.enter(micros, false, Some(deadline), wake);
      if let Err(error) = self.registry.meter().turn(&run_name(run), turn) {
        no_turn(error);
      }
    }
    // What a turn that was stopped at its budget left queued behind it.
    let deadline = Instant::now() + self.registry.budget();
    if let Err(error) = self.snippets.enter(micros, false, Some(deadline), drain) {
      no_turn(error);
    }
  }

  /// What the scripts cost: how long the turn of each took in every tick, and the commands it called; the same for
  /// each run of code on request that is not over. Asking starts the measuring, which goes on while this is asked
  /// and stops a few seconds after the last time.
  ///
  /// Of the measuring `series`, only what came after the tick `after` is told again; give zeros for all there is.
  /// `detail` names the script or the run whose commands are told one by one too.
  pub fn costs(&self, series: u64, after: u64, detail: Option<&str>, now: Instant) -> Costs {
    let mut realms = self.registry.realms();
    realms.sort_by(|a, b| a.name.cmp(&b.name));
    let lasting = self.lasting();
    let of_runs: Vec<String> = lasting.iter().map(|run| run_name(run.id)).collect();
    let of_scripts = realms.iter().map(|realm| realm.name.as_str());
    let names: Vec<&str> = of_scripts.chain(of_runs.iter().map(String::as_str)).collect();
    let mut told = self.registry.meter().tell(series, after, &names, detail, now);
    let mut runs = told.scripts.split_off(realms.len());
    for (cost, realm) in told.scripts.iter_mut().zip(&realms) {
      match realm.read(timers::count) {
        Ok(timers) => cost.timers = timers,
        Err(error) => error!(script = %realm.name, %error, "its timers could not be counted"),
      }
      cost.memory = Some(realm.memory());
    }
    for (cost, run) in runs.iter_mut().zip(lasting) {
      cost.timers = run.timers;
      cost.run = Some(Run {
        id: run.id,
        name: run.name,
      });
    }
    Costs {
      series: told.series,
      budget: self.registry.budget(),
      memory_limit: realm::MEMORY_LIMIT as u64,
      runs_memory: self.snippets.memory(),
      first_tick: told.first_tick,
      frames: told.frames,
      totals: told.totals,
      scripts: told.scripts,
      runs,
    }
  }
}

/// What the run `id` of code on request goes by among the costs, which no script can be named.
fn run_name(id: u32) -> String {
  format!("<run {id}>")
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
  if let Err(error) = rejections::report(ctx) {
    error!(target: "script", %error, "the rejections nothing took could not be reported");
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
