use std::{
  sync::{Arc, Weak},
  time::Instant,
};

use parking_lot::Mutex;
use rquickjs::{Context, Ctx, Runtime};
use tracing::error;

use crate::{
  abort, bridge, console, eval,
  exchange::{self, Inside},
  heap::{Counting, Held},
  keys, math,
  modules::Modules,
  rejections,
  scripts::Registry,
  storage::{self, Storage},
  timers, ui,
};

/// How much memory one script's engine may take. Past it, what allocates throws, and only that script fails.
pub(crate) const MEMORY_LIMIT: usize = 64 << 20;

/// One script's engine: a QuickJS runtime and context of its own, so that scripts share nothing but the game.
///
/// It may be used from any thread, by one at a time: the game runs its scripts on several, and the tick comes on
/// whichever of them is first in a frame.
pub struct Realm {
  pub name: String,
  context: Context,
  /// When the code that is running must stop, for the interrupt handler to read.
  deadline: Arc<Mutex<Option<Instant>>>,
  held: Held,
  storage: Storage,
  /// The script's documents, closed with it.
  _documents: ui::Documents,
  // Dropped after the context, which holds on to it too.
  _runtime: Runtime,
}

impl Realm {
  /// `snippets` also gives it code run on request (`eval`).
  pub fn new(name: &str, modules: Modules, registry: Weak<Registry>, snippets: bool) -> Result<Self, String> {
    let held = Held::default();
    let runtime = Runtime::new_with_alloc(Counting::new(held.clone())).map_err(|error| error.to_string())?;
    let deadline = Arc::new(Mutex::new(None::<Instant>));
    let watched = deadline.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
      watched.lock().is_some_and(|deadline| Instant::now() >= deadline)
    })));
    let script = name.to_owned();
    runtime.set_host_promise_rejection_tracker(Some(Box::new(move |ctx, promise, reason, is_handled| {
      if rejections::told(&ctx, promise, reason.clone(), is_handled).is_ok() {
        return;
      }
      // It could not be kept for later, as when the script is out of time or memory. What that threw is not the
      // engine's to find when this returns, and the rejection is not lost.
      ctx.catch();
      if !is_handled {
        error!(target: "script", script = %script, "{}", crate::describe(&ctx, reason));
      }
    })));
    let folder = modules.folder.as_ref().map(|(_, folder)| folder.clone());
    runtime.set_loader(modules.clone(), modules);

    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let caller = deadline.clone();
    let storage = Storage::new(name, snippets, registry.clone());
    let documents = context
      .with(|ctx| {
        console::install(&ctx, name)?;
        rejections::install(&ctx, name)?;
        timers::install(&ctx)?;
        abort::install(&ctx)?;
        math::install(&ctx)?;
        keys::install(&ctx)?;
        let documents = ui::install(&ctx, folder)?;
        storage::install(&ctx, &storage)?;
        if snippets {
          eval::install(&ctx)?;
        }
        bridge::install(&ctx)?;
        exchange::install(&ctx, registry, caller)?;
        Ok::<_, rquickjs::Error>(documents)
      })
      .map_err(|error| error.to_string())?;
    // Set once the engine is made: the commands' functions are 2 MB of it, alike in every script.
    runtime.set_memory_limit(MEMORY_LIMIT);
    Ok(Self {
      name: name.to_owned(),
      context,
      deadline,
      held,
      storage,
      _documents: documents,
      _runtime: runtime,
    })
  }

  /// Runs `run` inside, with the script told the time (`micros` since the engine started) and stopped at
  /// `deadline`. `wake` also resolves the waits that are due. `Err` when this thread is inside it already: a script
  /// that waits on a call cannot be called back.
  pub fn enter<R>(
    &self,
    micros: u64,
    wake: bool,
    deadline: Option<Instant>,
    run: impl FnOnce(&Ctx<'_>) -> R,
  ) -> Result<R, String> {
    let _inside = Inside::enter(&self.name)?;
    let before = std::mem::replace(&mut *self.deadline.lock(), deadline);
    let result = self.context.with(|ctx| {
      if let Err(error) = timers::advance(&ctx, micros, wake) {
        error!(target: "script", script = %self.name, %error, "the waits could not be resolved");
      }
      run(&ctx)
    });
    *self.deadline.lock() = before;
    Ok(result)
  }

  /// Saves what the script has changed in its `localStorage`, a second at least after the last time.
  pub fn keep(&self, now: Instant) {
    if let Err(error) = self.storage.keep(now) {
      error!(target: "script", script = %self.name, %error, "what it keeps in localStorage could not be saved");
    }
  }

  /// The bytes the script's engine holds: what it has asked of the heap and not given back.
  pub fn memory(&self) -> u64 {
    self.held.bytes()
  }

  /// Reads what the script holds, with nothing of it run.
  pub fn read<R>(&self, read: impl FnOnce(&Ctx<'_>) -> R) -> R {
    self.context.with(|ctx| read(&ctx))
  }
}
