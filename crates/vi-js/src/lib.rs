#![doc = include_str!("../README.md")]

mod bridge;
mod console;
pub mod declare;
mod eval;
mod marshal;
mod timers;

use std::{
  fmt, fs, io,
  path::Path,
  sync::Arc,
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use rquickjs::{CatchResultExt, Context, Ctx, Exception, Promise, Runtime, Value, context::EvalOptions};
use tracing::{error, info};

/// The engine may be used from any thread, by one at a time: the game runs its scripts on several, and the tick
/// comes on whichever of them is first in a frame.
pub struct Engine {
  context: Context,
  /// When the script code that is running must stop, for the interrupt handler to read.
  deadline: Arc<Mutex<Option<Instant>>>,
  budget: Duration,
  /// The scripts count time from here.
  started: Instant,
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
  /// `budget` is how long scripts may run in one tick before the engine stops them: a script that never yields
  /// would otherwise freeze the game.
  pub fn new(budget: Duration) -> Result<Self, EngineError> {
    let start = |error: rquickjs::Error| EngineError(error.to_string());
    let runtime = Runtime::new().map_err(start)?;
    let deadline = Arc::new(Mutex::new(None::<Instant>));

    let watched = deadline.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
      watched.lock().is_some_and(|deadline| Instant::now() >= deadline)
    })));
    runtime.set_host_promise_rejection_tracker(Some(Box::new(|ctx, _promise, reason, is_handled| {
      if !is_handled {
        error!(target: "script", "{}", describe(&ctx, reason));
      }
    })));

    let context = Context::full(&runtime).map_err(start)?;
    context
      .with(|ctx| {
        console::install(&ctx)?;
        timers::install(&ctx)?;
        eval::install(&ctx)?;
        bridge::install(&ctx)
      })
      .map_err(start)?;
    Ok(Self {
      context,
      deadline,
      budget,
      started: Instant::now(),
    })
  }

  /// Loads the script `source` under `name` and runs it to its first `await`.
  pub fn run(&self, name: &str, source: &str, now: Instant) -> Result<(), ScriptError> {
    self.enter(now, false, |ctx| {
      let mut options = EvalOptions::default();
      options.global = false;
      options.promise = true;
      options.filename = Some(name.to_owned());
      let loaded: Promise<'_> = ctx
        .eval_with_options(source, options)
        .catch(ctx)
        .map_err(|caught| ScriptError(caught.to_string()))?;
      drain(ctx);
      // A script that threw before its first `await` has failed to load; one that is waiting has not.
      match loaded.result::<Value<'_>>() {
        Some(Err(_)) => Err(ScriptError(describe(ctx, ctx.catch()))),
        _ => Ok(()),
      }
    })
  }

  /// Runs every `.js` file of `dir`, in name order. Returns the names of those that loaded; the others are logged.
  pub fn run_dir(&self, dir: &Path, now: Instant) -> io::Result<Vec<String>> {
    let mut scripts: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    scripts.retain(|entry| entry.path().extension().is_some_and(|extension| extension == "js"));
    scripts.sort_by_key(fs::DirEntry::file_name);
    let mut loaded = Vec::new();
    for script in scripts {
      let name = script.file_name().to_string_lossy().into_owned();
      match self.run(&name, &fs::read_to_string(script.path())?, now) {
        Ok(()) => {
          info!(script = %name, "script loaded");
          loaded.push(name);
        }
        Err(error) => error!(script = %name, %error, "script not loaded"),
      }
    }
    Ok(loaded)
  }

  /// Starts `source` beside the scripts and runs it to its first `await`: the body of an async function, or a single
  /// expression. Returns the number to ask for its result by.
  pub fn eval(&self, source: &str, now: Instant) -> Result<u32, ScriptError> {
    self.enter(now, false, |ctx| {
      let id = eval::start(ctx, source).map_err(ScriptError)?;
      drain(ctx);
      Ok(id)
    })
  }

  /// What the code started under `id` came to: its value as text, or what it threw. `None` while it is running, and
  /// once the result has been taken.
  pub fn eval_result(&self, id: u32) -> Option<Result<String, String>> {
    self.context.with(|ctx| eval::result(&ctx, id))
  }

  /// Gives the scripts their turn: resolves the waits that are due at `now`, and runs what that wakes.
  pub fn tick(&self, now: Instant) {
    self.enter(now, true, drain);
  }

  /// Runs `run` in the engine, with the scripts told the time. `wake` also resolves the waits that are due.
  fn enter<R>(&self, now: Instant, wake: bool, run: impl FnOnce(&Ctx<'_>) -> R) -> R {
    *self.deadline.lock() = Some(Instant::now() + self.budget);
    let time = now.saturating_duration_since(self.started).as_micros() as u64;
    let result = self.context.with(|ctx| {
      if let Err(error) = timers::advance(&ctx, time, wake) {
        error!(target: "script", %error, "the waits could not be resolved");
      }
      run(&ctx)
    });
    *self.deadline.lock() = None;
    result
  }
}

/// Runs everything that is ready to run: the continuations of promises that have settled.
///
/// Known limit: it stops at the first failure, which is how a script that outran the tick's time ends. Whatever was
/// queued behind it runs in the next tick; going on here would stop those scripts too, the time being spent.
fn drain(ctx: &Ctx<'_>) {
  if let Err(error) = ctx.drain_jobs() {
    error!(target: "script", "{error}");
  }
}

/// A thrown value as text: an error's message and stack, anything else as a string.
fn describe<'js>(ctx: &Ctx<'js>, thrown: Value<'js>) -> String {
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
