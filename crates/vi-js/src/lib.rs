#![doc = include_str!("../README.md")]

mod bridge;
mod console;
mod marshal;
mod timers;

use std::{
  cell::{Cell, RefCell},
  fmt, fs, io,
  path::Path,
  rc::Rc,
  time::{Duration, Instant},
};

use rquickjs::{CatchResultExt, Context, Ctx, Exception, Persistent, Promise, Runtime, Value, context::EvalOptions};
use tracing::{error, info};

/// What the engine's own functions share with it.
struct Shared {
  /// The time of the tick that is running, which `wait` counts from.
  now: Cell<Instant>,
  /// When the script code that is running must stop.
  deadline: Cell<Option<Instant>>,
  timers: RefCell<Vec<(Instant, Persistent<rquickjs::Function<'static>>)>>,
}

pub struct Engine {
  context: Context,
  shared: Rc<Shared>,
  budget: Duration,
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
    let shared = Rc::new(Shared {
      now: Cell::new(Instant::now()),
      deadline: Cell::new(None),
      timers: RefCell::new(Vec::new()),
    });

    let watched = shared.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
      watched
        .deadline
        .get()
        .is_some_and(|deadline| Instant::now() >= deadline)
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
        timers::install(&ctx, shared.clone())?;
        bridge::install(&ctx)
      })
      .map_err(start)?;
    Ok(Self {
      context,
      shared,
      budget,
    })
  }

  /// Loads the script `source` under `name` and runs it to its first `await`.
  pub fn run(&self, name: &str, source: &str, now: Instant) -> Result<(), ScriptError> {
    self.enter(now, |ctx| {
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

  /// Runs every `.js` file of `dir`, in name order. Returns how many loaded; the others are logged.
  pub fn run_dir(&self, dir: &Path, now: Instant) -> io::Result<usize> {
    let mut scripts: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    scripts.retain(|entry| entry.path().extension().is_some_and(|extension| extension == "js"));
    scripts.sort_by_key(fs::DirEntry::file_name);
    let mut loaded = 0;
    for script in scripts {
      let name = script.file_name().to_string_lossy().into_owned();
      match self.run(&name, &fs::read_to_string(script.path())?, now) {
        Ok(()) => {
          info!(script = %name, "script loaded");
          loaded += 1;
        }
        Err(error) => error!(script = %name, %error, "script not loaded"),
      }
    }
    Ok(loaded)
  }

  /// Gives the scripts their turn: resolves the waits that are due at `now`, and runs what that wakes.
  pub fn tick(&self, now: Instant) {
    self.enter(now, |ctx| {
      timers::fire(ctx, &self.shared, now);
      drain(ctx);
    });
  }

  fn enter<R>(&self, now: Instant, run: impl FnOnce(&Ctx<'_>) -> R) -> R {
    self.shared.now.set(now);
    self.shared.deadline.set(Some(Instant::now() + self.budget));
    let result = self.context.with(|ctx| run(&ctx));
    self.shared.deadline.set(None);
    result
  }
}

impl Drop for Engine {
  fn drop(&mut self) {
    // The saved functions belong to the runtime and must go before it does.
    self.shared.timers.borrow_mut().clear();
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
