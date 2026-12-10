//! The tick is the JavaScript engine's turn, once a frame. It comes from a script of the scripthook's own: the game
//! runs the scripthook's thread (`own`) with its other script threads, and that thread's program (`host`) calls
//! the function here each frame, as it would call a command of the game.
//!
//! A program calls a command by where its handler is past the image's base, in 32 bits, so a jump to that
//! function is placed within them (`vi_core::program::jump`).
//!
//! The thread is started from a script thread of the game, and so is found one: a hook on the function the VM's
//! calls of its own types' methods go through (`vi_core::vm::dispatch`) looks, while the scripthook's thread has
//! not called for a while, for a call made inside a thread of the game's pool (`pool`). That is all the hook does.
//!
//! `unsafe`: the game calls the detour and the scripthook's function, and the tick calls the game's commands.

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
use vi_core::{
  call::{CallContext, Handler},
  places::{Managed, Programs},
  program::{self, Calls},
};
use vi_js::{Engine, Folders};
use vi_link::{Answer, Evaluation};
use vi_natives::{TaskHost, commands};
use vi_process::{code, input, memory::PAGE};

use crate::{
  config,
  context::Script,
  controls::Controls,
  handlers::{self, RegisterError},
  host::Host,
  link::{self, Inbox, Reply, Work},
  managed,
  own::Own,
  pool::Pool,
  sources, task_types, tasks,
};

/// The command by which a script names the function its thread is called with each frame.
const EACH_FRAME: u64 = 0x0DBE_8AFE_E93E_1FA1;
/// `SET_THIS_SCRIPT_CAN_BE_PAUSED`.
const CAN_BE_PAUSED: u64 = 0x8609_15E7_CDEA_C891;
/// How many frames the scripthook's thread may go without calling before a call from the game's pool is looked
/// for, to see to the thread: two seconds or so.
const STALE: u32 = 120;
/// How many results of code whose request stopped waiting are kept for a `Result`.
const LATE_KEPT: usize = 16;

#[derive(Debug)]
pub enum InstallError {
  /// The game's image has no handler for a command the scripthook's program calls: its hash.
  NoCommand(u64),
  /// Nothing within 32 bits past the image's base is free for the jump to the scripthook's function.
  NoRoom,
  Hook(MH_STATUS),
  Natives(RegisterError),
  AlreadyInstalled,
}

impl fmt::Display for InstallError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      InstallError::NoCommand(hash) => write!(f, "the game has no handler for the command {hash:#018X}"),
      InstallError::NoRoom => f.write_str("no memory is free near the game's image for the scripts' call"),
      InstallError::Hook(status) => write!(f, "the hook cannot be made: {status:?}"),
      InstallError::Natives(error) => error.fmt(f),
      InstallError::AlreadyInstalled => f.write_str("the tick is installed already"),
    }
  }
}

impl std::error::Error for InstallError {}

/// What the tick takes of the game's image, by RVA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
  /// The function the VM's calls of its own types' methods go through.
  pub dispatch: u32,
  /// The game's frame counter.
  pub counter: u32,
  /// How large the image is: the jump to the scripthook's function is placed past it.
  pub size_of_image: u32,
  /// Where the game keeps its programs.
  pub programs: Programs,
  /// Where the game has what makes and holds objects of its VM.
  pub managed: Managed,
}

/// `u32 (vm*, u32 method, u64* args, u64* ret, i32 argc)`, as `vi_core::vm::DISPATCH` says.
type Dispatch = unsafe extern "win64" fn(*mut c_void, u32, *mut u64, *mut u64, i32) -> u32;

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
  /// The game's function the hook is on.
  dispatch: Dispatch,
  /// The address of the game's frame counter.
  counter: usize,
  /// The last frame in which the scripthook's thread called, or was seen to.
  called: AtomicI32,
  pool: Pool,
  settings: Settings,
  state: Mutex<State>,
}

static TICKER: OnceLock<Ticker> = OnceLock::new();

/// Starts the tick in the game image at `base`, whose native handlers are `handlers` (RVA by hash). The scripts of
/// `settings` are loaded in the first tick, and the link's jobs are done in the ticks. Returns the address of the
/// function it hooked.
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
  let handler = |hash: u64| handlers.get(&hash).copied().ok_or(InstallError::NoCommand(hash));
  // Within what a program's 32 bits reach past the base, and past the image itself.
  let reach = base + source.size_of_image as usize..base + u32::MAX as usize - PAGE;
  let jump = program::jump(on_own_call as Handler as usize as u64);
  let tick = code::place(&jump, reach).ok_or(InstallError::NoRoom)?;
  let calls = Calls {
    can_be_paused: handler(CAN_BE_PAUSED)?,
    each_frame: handler(EACH_FRAME)?,
    tick: u32::try_from(tick - base).map_err(|_| InstallError::NoRoom)?,
  };
  // SAFETY: the places are those of the build the image at `base` was told to be, and the handlers those the scan
  // found in it.
  let own = unsafe {
    let host = Host::new(base, source.programs, calls);
    Own::new(base + source.programs.thread_by_number as usize, host)
  };

  // SAFETY: the places are those of the build the image at `base` was told to be.
  if !unsafe { managed::set(base, source.managed) } || !sources::install() || !hold_tasks(base, &source) {
    return Err(InstallError::AlreadyInstalled);
  }

  let target = base + source.dispatch as usize;
  // The hook is created first and enabled last: what the detour needs is in place before a call can reach it.
  // SAFETY: the target is the function `source` names, of the signature the detour has.
  let trampoline = unsafe { MinHook::create_hook(target as *mut c_void, on_dispatch as Dispatch as *mut c_void) }
    .map_err(InstallError::Hook)? as usize;
  let addresses = handlers
    .iter()
    .map(|(&hash, &rva)| (hash, base + rva as usize))
    .collect();
  // SAFETY: these are the handlers the scan found in the image at `base`. The scripthook calls handlers directly,
  // as a program of the game does.
  unsafe { handlers::register(addresses) }.map_err(InstallError::Natives)?;

  let ticker = Ticker {
    // SAFETY: the trampoline has the signature of the function it continues.
    dispatch: unsafe { mem::transmute::<usize, Dispatch>(trampoline) },
    counter: base + source.counter as usize,
    called: AtomicI32::new(i32::MIN),
    pool: Pool::default(),
    state: Mutex::new(State::new(inbox, settings.folders.clone(), own)),
    settings,
  };
  TICKER.set(ticker).map_err(|_| InstallError::AlreadyInstalled)?;
  // SAFETY: the hook was created above, and the ticker its detour uses is set.
  unsafe { MinHook::enable_hook(target as *mut c_void) }.map_err(InstallError::Hook)?;
  Ok(target)
}

/// Has the wrappers' tasks held here, and their types named by the scripthook's own script. Once.
fn hold_tasks(base: usize, source: &Source) -> bool {
  let host = TaskHost {
    adopt: tasks::adopt,
    type_index: task_types::index,
    type_of: task_types::of,
  };
  tasks::set_image(base..base + source.size_of_image as usize) && vi_natives::set_tasks(host).is_ok()
}

/// Every call of a method of the VM's own types by every script of the game comes through here: it must stay
/// cheap while the scripthook's thread calls.
unsafe extern "win64" fn on_dispatch(vm: *mut c_void, method: u32, args: *mut u64, ret: *mut u64, argc: i32) -> u32 {
  // Set before the hook was enabled, so it is there for every call that arrives.
  let Some(ticker) = TICKER.get() else { return 0 };
  // SAFETY: the game's own call, passed on untouched.
  let result = unsafe { (ticker.dispatch)(vm, method, args, ret, argc) };
  let frame = ticker.frame();
  if frame.wrapping_sub(ticker.called.load(Ordering::Relaxed)).unsigned_abs() > STALE {
    // SAFETY: the context is the one the game's own call was just made with, and its thread is at +8 (`context`).
    let thread = unsafe { ((vm as usize + 8) as *const usize).read() };
    if let Some(script) = ticker.pool.caller(vm as usize, thread) {
      // Not looked for again until as many frames have passed.
      ticker.called.store(frame, Ordering::Relaxed);
      ticker.turn(|state, _| state.see_to_own(script));
    }
  }
  result
}

/// What the scripthook's program calls each frame, as a command of the game: it takes nothing and returns nothing.
unsafe extern "win64" fn on_own_call(_: *mut CallContext) {
  let Some(ticker) = TICKER.get() else { return };
  ticker.called.store(ticker.frame(), Ordering::Relaxed);
  crate::native_scope::during_tick(|| ticker.turn(State::advance));
}

impl Ticker {
  fn frame(&self) -> i32 {
    // SAFETY: the counter is a 32-bit number in the data of the game's image, which stays mapped for the process's
    // life; the game writes it once a frame, between the frames' scripts.
    unsafe { (self.counter as *const i32).read_volatile() }
  }

  fn turn(&self, turn: impl FnOnce(&mut State, &Settings)) {
    // Taken already when two of the game's threads arrive at once: they do not wait for each other.
    let Some(mut state) = self.state.try_lock() else { return };
    if state.failed {
      return;
    }
    // A panic must not unwind into the game, which called this.
    if panic::catch_unwind(AssertUnwindSafe(|| turn(&mut state, &self.settings))).is_err() {
      state.failed = true;
      error!("the tick panicked: it will not run again");
    }
  }
}

struct State {
  /// A tick panicked and may have left this half-changed.
  failed: bool,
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
  /// The managed tasks the scripts' commands returned that have not ended, looked at each tick.
  tasks: tasks::Watch,
  /// The scripthook's script thread, which calls the tick.
  own: Own,
}

impl State {
  fn new(inbox: Inbox, folders: Folders, own: Own) -> Self {
    Self {
      folders,
      failed: false,
      started: false,
      engine: None,
      threads: Vec::new(),
      reload_key_down: false,
      inbox,
      evals: Vec::new(),
      late: Vec::new(),
      controls: Controls::default(),
      tasks: tasks::Watch::default(),
      own,
    }
  }

  /// Sees that the scripthook's thread is there, from a call made by `around`, a script of the game's pool.
  fn see_to_own(&mut self, around: Script) {
    self.own.keep(around);
  }

  /// One call of the scripthook's thread, which the game makes once each time it runs its script threads: also
  /// while it is paused, when its frame counter stands still.
  fn advance(&mut self, settings: &Settings) {
    crate::scoped_event::reset_prepared_list();
    // SAFETY: this is a thread of the game running a script: the scripthook's own, which has just called this.
    let frame = unsafe { commands::get_frame_count() };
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
    tasks::Watch::report(&self.tasks.look(now));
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
