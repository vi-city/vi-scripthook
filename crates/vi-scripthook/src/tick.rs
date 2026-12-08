//! The game has no command a script must call to yield, so the tick rides on one the game's own scripts call every
//! frame: a hook on the handler of `PLAYER_PED_ID` runs the original, then the tick, once a frame. The tick is the
//! JavaScript engine's turn.
//!
//! `unsafe`: the game calls the detour, and the tick calls the game's commands.

#![allow(unsafe_code)]

use std::{
  collections::HashMap,
  ffi::c_void,
  fmt, mem,
  panic::{self, AssertUnwindSafe},
  path::{Path, PathBuf},
  sync::OnceLock,
  thread::{self, ThreadId},
  time::{Duration, Instant},
};

use minhook::{MH_STATUS, MinHook};
use parking_lot::Mutex;
use tracing::{error, info, warn};
use vi_core::call::{CallContext, Handler};
use vi_js::Engine;
use vi_link::{Answer, Evaluation};
use vi_natives::misc;
use vi_process::input;

use crate::{
  handlers::{self, RegisterError},
  link::{Inbox, Reply, Work},
};

const TICK_COMMAND: &str = "PLAYER_PED_ID";
/// How long the scripts may run in one tick before the engine stops them. A frame is 16 to 33 ms.
const SCRIPT_BUDGET: Duration = Duration::from_millis(200);
/// Pressed in the game's window, it stops every script and loads the scripts folder again.
const RELOAD_KEY: u16 = input::VK_F11;

#[derive(Debug)]
pub enum InstallError {
  /// The game image has no handler for the command the tick rides on.
  NoTickCommand,
  Hook(MH_STATUS),
  Natives(RegisterError),
  AlreadyInstalled,
}

impl fmt::Display for InstallError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      InstallError::NoTickCommand => write!(f, "the game has no handler for {TICK_COMMAND}"),
      InstallError::Hook(status) => write!(f, "{TICK_COMMAND} cannot be hooked: {status:?}"),
      InstallError::Natives(error) => error.fmt(f),
      InstallError::AlreadyInstalled => f.write_str("the tick is installed already"),
    }
  }
}

impl std::error::Error for InstallError {}

struct Ticker {
  original: Handler,
  scripts_dir: PathBuf,
  state: Mutex<State>,
}

static TICKER: OnceLock<Ticker> = OnceLock::new();

/// Starts the tick in the game image at `base`, whose native handlers are `handlers` (RVA by hash). The scripts of
/// `scripts_dir` are loaded in the first tick, and the link's jobs are done in the ticks. Returns the address of the
/// handler it hooked.
pub fn install(
  base: usize,
  handlers: &HashMap<u64, u32>,
  scripts_dir: PathBuf,
  inbox: Inbox,
) -> Result<usize, InstallError> {
  if TICKER.get().is_some() {
    return Err(InstallError::AlreadyInstalled);
  }
  let command = vi_natives::NATIVES.iter().find(|native| native.name == TICK_COMMAND);
  let rva = command.and_then(|command| handlers.get(&command.hash).map(|&rva| (command.hash, rva)));
  let (hash, rva) = rva.ok_or(InstallError::NoTickCommand)?;
  let target = (base + rva as usize) as *mut c_void;
  let detour = on_tick_command as Handler as *mut c_void;

  // The hook is created first and enabled last: what the detour needs is in place before a call can reach it.
  // SAFETY: the target is a function of the game with a handler's signature, which the detour has too.
  let trampoline = unsafe { MinHook::create_hook(target, detour) }.map_err(InstallError::Hook)? as usize;

  let mut addresses: HashMap<u64, usize> = handlers
    .iter()
    .map(|(&hash, &rva)| (hash, base + rva as usize))
    .collect();
  // The scripthook's own calls of the command go to the original, not back into the hook.
  addresses.insert(hash, trampoline);
  // SAFETY: these are the handlers the scan found in the image at `base`, and the trampoline runs the one it was
  // made from.
  unsafe { handlers::register(addresses) }.map_err(InstallError::Natives)?;

  // SAFETY: the trampoline has the signature of the handler it continues.
  let original = unsafe { mem::transmute::<usize, Handler>(trampoline) };
  let ticker = Ticker {
    original,
    scripts_dir,
    state: Mutex::new(State::new(inbox)),
  };
  TICKER.set(ticker).map_err(|_| InstallError::AlreadyInstalled)?;
  // SAFETY: the hook was created above, and the ticker its detour uses is set.
  unsafe { MinHook::enable_hook(target) }.map_err(InstallError::Hook)?;
  Ok(target as usize)
}

unsafe extern "win64" fn on_tick_command(context: *mut CallContext) {
  // Set before the hook was enabled, so it is there for every call that arrives.
  let Some(ticker) = TICKER.get() else { return };
  // SAFETY: the context is the game's own, for this very command, passed on untouched.
  unsafe { (ticker.original)(context) };
  ticker.on_script_thread();
}

impl Ticker {
  fn on_script_thread(&self) {
    // Taken already when two of the game's threads arrive at once: one tick at a time is enough.
    let Some(mut state) = self.state.try_lock() else { return };
    if state.failed {
      return;
    }
    // A panic must not unwind into the game, which called this through the hook.
    if panic::catch_unwind(AssertUnwindSafe(|| state.advance(&self.scripts_dir))).is_err() {
      state.failed = true;
      error!("the tick panicked: it will not run again");
    }
  }
}

struct State {
  /// A tick panicked and may have left this half-changed.
  failed: bool,
  frame: Option<i32>,
  /// Whether the first tick has tried to start the scripts.
  started: bool,
  engine: Option<Engine>,
  /// The game's threads that have ticked so far.
  threads: Vec<ThreadId>,
  reload_key_down: bool,
  inbox: Inbox,
  /// The code the link started that has not finished, by the engine's number for it.
  evals: Vec<(u32, Reply)>,
}

impl State {
  fn new(inbox: Inbox) -> Self {
    Self {
      failed: false,
      frame: None,
      started: false,
      engine: None,
      threads: Vec::new(),
      reload_key_down: false,
      inbox,
      evals: Vec::new(),
    }
  }

  /// The game runs its scripts on several threads, and the first call of the tick command in a frame comes from
  /// any of them. The tick is whichever comes first.
  fn advance(&mut self, scripts_dir: &Path) {
    // SAFETY: this is a thread of the game running a script: it has just called the tick command.
    let frame = unsafe { misc::get_frame_count() };
    if self.frame == Some(frame) {
      return;
    }
    self.frame = Some(frame);
    self.note_thread(frame);
    if !self.started {
      self.started = true;
      self.restart_scripts(scripts_dir);
    } else if self.reload_pressed() {
      info!("reloading the scripts");
      self.restart_scripts(scripts_dir);
    } else if let Some(engine) = &self.engine {
      engine.tick(Instant::now());
    }
    self.inbox.note_tick(frame);
    self.do_jobs(scripts_dir);
    self.finish_evals();
  }

  /// The engine that goes takes every script with it: what they held, and what they were waiting for.
  fn restart_scripts(&mut self, scripts_dir: &Path) -> Vec<String> {
    for (_, reply) in self.evals.drain(..) {
      reply.send(Answer::Eval(Evaluation::Stopped));
    }
    let (engine, loaded) = start_scripts(scripts_dir);
    self.engine = engine;
    self.inbox.note_scripts(&loaded);
    loaded
  }

  fn do_jobs(&mut self, scripts_dir: &Path) {
    while let Some((work, reply)) = self.inbox.next_job() {
      match work {
        Work::Reload => {
          info!("reloading the scripts, asked over the link");
          let scripts = self.restart_scripts(scripts_dir);
          reply.send(match self.engine {
            Some(_) => Answer::Reload { scripts },
            None => no_engine(),
          });
        }
        Work::Eval(source) => self.start_eval(&source, reply),
      }
    }
  }

  fn start_eval(&mut self, source: &str, reply: Reply) {
    let Some(engine) = &self.engine else {
      reply.send(no_engine());
      return;
    };
    match engine.eval(source, Instant::now()) {
      Ok(id) => self.evals.push((id, reply)),
      Err(error) => reply.send(Answer::Eval(Evaluation::Rejected {
        reason: error.to_string(),
      })),
    }
  }

  fn finish_evals(&mut self) {
    let Some(engine) = &self.engine else { return };
    let mut running = Vec::new();
    for (id, reply) in self.evals.drain(..) {
      match engine.eval_result(id) {
        Some(Ok(value)) => reply.send(Answer::Eval(Evaluation::Returned { value })),
        Some(Err(error)) => reply.send(Answer::Eval(Evaluation::Threw { error })),
        None => running.push((id, reply)),
      }
    }
    self.evals = running;
  }

  fn note_thread(&mut self, frame: i32) {
    let thread = thread::current().id();
    if !self.threads.contains(&thread) {
      self.threads.push(thread);
      info!(
        ?thread,
        frame,
        threads = self.threads.len(),
        "first tick on this script thread"
      );
    }
  }
}

impl State {
  /// Whether the reload key went down since the last tick, with the game's window in front.
  fn reload_pressed(&mut self) -> bool {
    let down = input::is_key_down(RELOAD_KEY) && input::has_foreground_window();
    let pressed = down && !self.reload_key_down;
    self.reload_key_down = down;
    pressed
  }
}

fn no_engine() -> Answer {
  Answer::Refused {
    reason: "the script engine did not start: the log says why".to_owned(),
  }
}

/// The engine and the scripts of `dir` it loaded, or no engine once the reason is logged.
fn start_scripts(dir: &Path) -> (Option<Engine>, Vec<String>) {
  match Engine::new(SCRIPT_BUDGET) {
    Ok(engine) => {
      let loaded = load_scripts(&engine, dir);
      (Some(engine), loaded)
    }
    Err(error) => {
      error!(%error, "scripts will not run");
      (None, Vec::new())
    }
  }
}

fn load_scripts(engine: &Engine, dir: &Path) -> Vec<String> {
  if !dir.is_dir() {
    info!(dir = %dir.display(), "no scripts folder: nothing to run");
    return Vec::new();
  }
  match engine.run_dir(dir, Instant::now()) {
    Ok(loaded) => {
      info!(loaded = loaded.len(), dir = %dir.display(), "scripts started");
      loaded
    }
    Err(error) => {
      warn!(%error, dir = %dir.display(), "the scripts folder could not be read");
      Vec::new()
    }
  }
}
