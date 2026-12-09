//! The game has no command a script must call to yield, so the tick rides on the game's own scripts: a hook on the
//! function every call of a command goes through (`vi_core::vm::dispatch`) runs the original, then the tick, in the
//! first call of each frame. The tick is the JavaScript engine's turn.
//!
//! Where that function is not found (another build), the hook is on the handler of `GET_LOCAL_PLAYER_PED` instead.
//! Known issue of that one: a frame in which no script of the game calls it has no tick, about one in seven in the
//! world on build 1.0.2.1.
//!
//! `unsafe`: the game calls the detour, and the tick calls the game's commands.

#![allow(unsafe_code)]

use std::{
  collections::HashMap,
  ffi::c_void,
  fmt, mem,
  panic::{self, AssertUnwindSafe},
  path::{Path, PathBuf},
  sync::{
    OnceLock,
    atomic::{AtomicI32, Ordering},
  },
  thread::{self, ThreadId},
  time::{Duration, Instant},
};

use minhook::{MH_STATUS, MinHook};
use parking_lot::Mutex;
use tracing::{error, info, warn};
use vi_core::call::{CallContext, Handler};
use vi_js::{Engine, Folders};
use vi_link::{Answer, Evaluation};
use vi_natives::commands;
use vi_process::input;

use crate::{
  config, context,
  controls::Controls,
  handlers::{self, RegisterError},
  link::{self, Inbox, Reply, Work},
  tasks,
};

const TICK_COMMAND: &str = "GET_LOCAL_PLAYER_PED";
/// How long the scripts may run in one tick before the engine stops them. A frame is 16 to 33 ms.
/// Pressed in the game's window, it stops every script and loads the scripts folder again.
/// How many results of code whose request stopped waiting are kept for a `Result`.
const LATE_KEPT: usize = 16;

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
      InstallError::Hook(status) => write!(f, "the tick's hook cannot be made: {status:?}"),
      InstallError::Natives(error) => error.fmt(f),
      InstallError::AlreadyInstalled => f.write_str("the tick is installed already"),
    }
  }
}

impl std::error::Error for InstallError {}

/// Where the tick rides, as found in the game's image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
  /// The function every call of a command goes through, and the frame counter it is compared with: a tick in every
  /// frame in which any script calls any command.
  Dispatch { rva: u32, counter: u32 },
  /// The handler of `GET_LOCAL_PLAYER_PED`: a tick only in the frames in which a script calls it.
  Command,
}

/// `u32 (vm*, u32 method, u64* args, u64* ret, i32 argc)`, as `vi_core::vm::DISPATCH` says.
type Dispatch = unsafe extern "win64" fn(*mut c_void, u32, *mut u64, *mut u64, i32) -> u32;

#[derive(Clone, Copy)]
enum Original {
  Dispatch {
    call: Dispatch,
    /// The address of the game's frame counter.
    counter: usize,
  },
  Command(Handler),
}

/// What the scripts are run by, from the settings file.
pub struct Settings {
  /// The scripthook's folder, where its settings are: the folders of scripts are read from them again at every
  /// reload.
  pub home: PathBuf,
  /// The folders of scripts as the settings had them at the start.
  pub folders: Folders,
  /// The key that reloads every script, if any.
  pub reload_key: Option<u16>,
  /// How long a script may run in one tick before the engine stops it: a script that never yields would otherwise
  /// freeze the game.
  pub budget: Duration,
}

struct Ticker {
  original: Original,
  /// The frame a thread has set out to tick, so that the others go on without taking the lock.
  claimed: AtomicI32,
  settings: Settings,
  state: Mutex<State>,
}

static TICKER: OnceLock<Ticker> = OnceLock::new();

/// Starts the tick in the game image at `base`, whose native handlers are `handlers` (RVA by hash), riding on
/// `source`. The scripts of `settings` are loaded in the first tick, and the link's jobs are done in the ticks.
/// Returns the address of the function it hooked.
pub fn install(
  base: usize,
  handlers: &HashMap<u64, u32>,
  source: Source,
  settings: Settings,
  inbox: Inbox,
) -> Result<usize, InstallError> {
  if TICKER.get().is_some() {
    return Err(InstallError::AlreadyInstalled);
  }
  let mut addresses: HashMap<u64, usize> = handlers
    .iter()
    .map(|(&hash, &rva)| (hash, base + rva as usize))
    .collect();
  let (target, detour) = match source {
    Source::Dispatch { rva, .. } => (base + rva as usize, on_dispatch as Dispatch as usize),
    Source::Command => {
      let command = vi_natives::NATIVES.iter().find(|native| native.name == TICK_COMMAND);
      let rva = command.and_then(|command| handlers.get(&command.hash));
      (
        base + *rva.ok_or(InstallError::NoTickCommand)? as usize,
        on_tick_command as Handler as usize,
      )
    }
  };

  // The hook is created first and enabled last: what the detour needs is in place before a call can reach it.
  // SAFETY: the target is the function `source` names, of the signature the detour has.
  let trampoline =
    unsafe { MinHook::create_hook(target as *mut c_void, detour as *mut c_void) }.map_err(InstallError::Hook)? as usize;
  let original = match source {
    Source::Dispatch { counter, .. } => Original::Dispatch {
      // SAFETY: the trampoline has the signature of the function it continues.
      call: unsafe { mem::transmute::<usize, Dispatch>(trampoline) },
      counter: base + counter as usize,
    },
    Source::Command => {
      // The scripthook's own calls of the command go to the original, not back into the hook.
      if let Some(command) = vi_natives::NATIVES.iter().find(|native| native.name == TICK_COMMAND) {
        addresses.insert(command.hash, trampoline);
      }
      // SAFETY: the trampoline has the signature of the handler it continues.
      Original::Command(unsafe { mem::transmute::<usize, Handler>(trampoline) })
    }
  };
  // SAFETY: these are the handlers the scan found in the image at `base`, and a trampoline runs the one it was made
  // from. The scripthook calls handlers directly, never through the dispatch function, so its calls do not come
  // back into the hook.
  unsafe { handlers::register(addresses) }.map_err(InstallError::Natives)?;

  let ticker = Ticker {
    original,
    claimed: AtomicI32::new(i32::MIN),
    state: Mutex::new(State::new(inbox, settings.folders.clone(), base)),
    settings,
  };
  TICKER.set(ticker).map_err(|_| InstallError::AlreadyInstalled)?;
  // SAFETY: the hook was created above, and the ticker its detour uses is set.
  unsafe { MinHook::enable_hook(target as *mut c_void) }.map_err(InstallError::Hook)?;
  Ok(target)
}

/// Every call of a command of every script of the game comes through here: it must stay cheap until a frame
/// changes.
unsafe extern "win64" fn on_dispatch(vm: *mut c_void, method: u32, args: *mut u64, ret: *mut u64, argc: i32) -> u32 {
  // Set before the hook was enabled, so it is there for every call that arrives.
  let Some(ticker) = TICKER.get() else { return 0 };
  let Original::Dispatch { call, counter } = ticker.original else {
    return 0;
  };
  // SAFETY: the game's own call, passed on untouched.
  let result = unsafe { call(vm, method, args, ret, argc) };
  // SAFETY: the counter is a 32-bit number in the data of the game's image, which stays mapped for the process's
  // life; the game writes it once a frame, between the frames' scripts.
  let frame = unsafe { (counter as *const i32).read_volatile() };
  if ticker.claimed.load(Ordering::Relaxed) != frame && ticker.claimed.swap(frame, Ordering::AcqRel) != frame {
    ticker.on_script_thread();
  }
  result
}

unsafe extern "win64" fn on_tick_command(context: *mut CallContext) {
  // Set before the hook was enabled, so it is there for every call that arrives.
  let Some(ticker) = TICKER.get() else { return };
  let Original::Command(original) = ticker.original else {
    return;
  };
  // SAFETY: the context is the game's own, for this very command, passed on untouched.
  unsafe { original(context) };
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
    if panic::catch_unwind(AssertUnwindSafe(|| state.advance(&self.settings))).is_err() {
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
  /// What code the link started came to after its request stopped waiting, until a `Result` asks for it; the
  /// newest `LATE_KEPT`.
  late: Vec<(u32, Evaluation)>,
  /// The folders the scripts were last loaded from.
  folders: Folders,
  /// The keyboard and the mouse, as the scripts are told of them each tick.
  controls: Controls,
  /// The managed tasks the scripts' commands returned, looked at each tick.
  tasks: tasks::Watch,
  /// The game's scripts the ticks have run inside.
  scripts: context::Seen,
}

impl State {
  fn new(inbox: Inbox, folders: Folders, image: usize) -> Self {
    Self {
      folders,
      failed: false,
      frame: None,
      started: false,
      engine: None,
      threads: Vec::new(),
      reload_key_down: false,
      inbox,
      evals: Vec::new(),
      late: Vec::new(),
      controls: Controls::default(),
      tasks: tasks::Watch::new(image),
      scripts: context::Seen::default(),
    }
  }

  /// The game runs its scripts on several threads, and the first call of a command in a frame comes from any of
  /// them. The tick is whichever comes first.
  fn advance(&mut self, settings: &Settings) {
    // SAFETY: this is a thread of the game running a script: it has just called a command.
    let frame = unsafe { commands::get_frame_count() };
    if self.frame == Some(frame) {
      return;
    }
    self.frame = Some(frame);
    self.note_thread(frame);
    let now = Instant::now();
    vi_js::keys::set_frame(self.controls.frame(now));
    if !self.started {
      self.started = true;
      self.restart_scripts(settings);
    } else if self.reload_pressed(settings.reload_key) {
      info!("reloading the scripts");
      self.restart_scripts(settings);
    } else if let Some(engine) = &self.engine {
      engine.tick(now);
    }
    self.inbox.note_tick(frame);
    self.do_jobs(settings);
    self.finish_evals();
    crate::ui::flush();
    let seen = self.tasks.look(now);
    self.tasks.report(&seen);
    self.scripts.note(context::Script::current());
  }

  /// The engine that goes takes every script with it: what they held, and what they were waiting for.
  fn restart_scripts(&mut self, settings: &Settings) -> Vec<String> {
    for (id, reply) in std::mem::take(&mut self.evals) {
      self.tell(id, reply, Evaluation::Stopped);
    }
    self.read_folders(&settings.home);
    let (engine, loaded) = start_scripts(settings.budget, &self.folders);
    self.engine = engine;
    self.inbox.note_scripts(&loaded);
    loaded
  }

  /// Takes the folders of scripts from the settings as they are now, so that one added there is loaded by a reload,
  /// with the game running. Settings that are wrong leave the folders of before.
  fn read_folders(&mut self, home: &Path) {
    match config::load(home) {
      config::Loaded::Read(config) | config::Loaded::Written(config) => self.folders = config.folders(home),
      config::Loaded::Defaults(error) => error!(%error, "the folders of scripts stay as they were"),
    }
    self.inbox.note_folders(&self.folders);
  }

  fn do_jobs(&mut self, settings: &Settings) {
    while let Some((work, reply)) = self.inbox.next_job() {
      match work {
        Work::Reload => {
          info!("reloading the scripts, asked over the link");
          let scripts = self.restart_scripts(settings);
          reply.send(match self.engine {
            Some(_) => Answer::Reload { scripts },
            None => no_engine(),
          });
        }
        Work::Eval { source, name } => self.start_eval(&source, name.as_deref(), reply),
        Work::Stop(run) => self.stop_run(run, reply),
        Work::Result(run) => reply.send(self.result_of(run)),
        Work::Runs => reply.send(match &self.engine {
          Some(engine) => link::runs(engine.runs()),
          None => no_engine(),
        }),
        Work::ReloadScript(name) => self.change_script(&name, true, reply),
        Work::Unload(name) => self.change_script(&name, false, reply),
        Work::Costs { series, after, detail } => reply.send(match &self.engine {
          Some(engine) => link::costs(engine.costs(series, after, detail.as_deref(), Instant::now())),
          None => no_engine(),
        }),
      }
    }
  }

  /// Loads the script `name` again (`load`), or takes it out; the others go on.
  fn change_script(&mut self, name: &str, load: bool, reply: Reply) {
    let Some(engine) = &self.engine else {
      reply.send(no_engine());
      return;
    };
    if load {
      info!(script = %name, "reloading a script, asked over the link");
      if let Err(error) = engine.reload_script(name, Instant::now()) {
        // Under the target of what scripts write, so that it shows with their lines.
        error!(target: "script", script = %name, "not loaded: {error}");
      }
    } else if engine.unload(name) {
      info!(script = %name, "script unloaded, asked over the link");
    }
    let scripts = engine.loaded();
    self.inbox.note_scripts(&scripts);
    reply.send(Answer::Reload { scripts });
  }

  /// Stops the code run on request under the number `run`, and tells who still waits for what it comes to.
  fn stop_run(&mut self, run: u32, reply: Reply) {
    let Some(engine) = &self.engine else {
      reply.send(no_engine());
      return;
    };
    let stopped = engine.stop_run(run);
    if let Some(at) = self.evals.iter().position(|(id, _)| *id == run) {
      let (_, waiting) = self.evals.swap_remove(at);
      self.tell(run, waiting, Evaluation::Stopped);
    }
    info!(run, stopped, "stopping code run on request, asked over the link");
    reply.send(Answer::Stop { stopped });
  }

  fn start_eval(&mut self, source: &str, name: Option<&str>, reply: Reply) {
    let Some(engine) = &self.engine else {
      reply.send(no_engine());
      return;
    };
    match engine.eval(source, name, Instant::now()) {
      Ok(id) => {
        reply.started(id);
        self.evals.push((id, reply));
      }
      Err(error) => reply.send(Answer::Eval(Evaluation::Rejected {
        reason: error.to_string(),
      })),
    }
  }

  fn finish_evals(&mut self) {
    let Some(engine) = &self.engine else { return };
    let mut running = Vec::new();
    let mut finished = Vec::new();
    for (id, reply) in self.evals.drain(..) {
      match engine.eval_result(id) {
        Some(Ok(value)) => finished.push((id, reply, Evaluation::Returned { value })),
        Some(Err(error)) => finished.push((id, reply, Evaluation::Threw { error })),
        None => running.push((id, reply)),
      }
    }
    self.evals = running;
    for (id, reply, evaluation) in finished {
      self.tell(id, reply, evaluation);
    }
  }

  /// Tells the request of the code `id` what it came to, or keeps that for a `Result` if it stopped waiting.
  fn tell(&mut self, id: u32, reply: Reply, evaluation: Evaluation) {
    if let Some(Answer::Eval(evaluation)) = reply.try_send(Answer::Eval(evaluation)) {
      info!(
        run = id,
        ?evaluation,
        "code run on request finished after its request stopped waiting"
      );
      self.late.push((id, evaluation));
      if self.late.len() > LATE_KEPT {
        self.late.remove(0);
      }
    }
  }

  /// What the code `run` came to, once; still running, or no such run to tell of.
  fn result_of(&mut self, run: u32) -> Answer {
    if let Some(at) = self.late.iter().position(|(id, _)| *id == run) {
      return Answer::Eval(self.late.remove(at).1);
    }
    if self.evals.iter().any(|(id, _)| *id == run) {
      return Answer::Eval(Evaluation::Running { run: Some(run) });
    }
    Answer::Refused {
      reason: format!("there is no result of run {run} to tell: it was told already, or is too old to be kept"),
    }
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
  fn reload_pressed(&mut self, key: Option<u16>) -> bool {
    let down = key.is_some_and(input::is_key_down) && input::has_foreground_window();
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

/// The engine and the scripts it loaded, or no engine once the reason is logged.
fn start_scripts(budget: Duration, folders: &Folders) -> (Option<Engine>, Vec<String>) {
  match Engine::new(budget) {
    Ok(engine) => {
      let loaded = load_scripts(&engine, folders);
      (Some(engine), loaded)
    }
    Err(error) => {
      error!(%error, "scripts will not run");
      (None, Vec::new())
    }
  }
}

fn load_scripts(engine: &Engine, folders: &Folders) -> Vec<String> {
  match engine.run_folders(folders, Instant::now()) {
    Ok(loaded) => {
      info!(
        loaded = loaded.len(),
        folders = folders.folders.len(),
        "scripts started"
      );
      loaded
    }
    Err(error) => {
      let dir = folders.off_dir.display();
      warn!(%error, %dir, "the list of the scripts turned off could not be read: none is loaded");
      Vec::new()
    }
  }
}
