//! The game has no command a script must call to yield, so the tick rides on one the game's own scripts call every
//! frame: a hook on the handler of `PLAYER_PED_ID` runs the original, then the tick, once a frame.
//!
//! `unsafe`: the game calls the detour, and the tick calls the game's commands.

#![allow(unsafe_code)]

use std::{
  collections::HashMap,
  ffi::c_void,
  fmt, mem,
  panic::{self, AssertUnwindSafe},
  sync::OnceLock,
  thread,
  time::{Duration, Instant},
};

use minhook::{MH_STATUS, MinHook};
use parking_lot::Mutex;
use tracing::{error, info};
use vi_core::call::{CallContext, Handler};
use vi_natives::{Ped, clock, entity, misc, player};

use crate::handlers::{self, RegisterError};

const TICK_COMMAND: &str = "PLAYER_PED_ID";
const REPORT_INTERVAL: Duration = Duration::from_secs(1);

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
  state: Mutex<State>,
}

static TICKER: OnceLock<Ticker> = OnceLock::new();

/// Starts the tick in the game image at `base`, whose native handlers are `handlers` (RVA by hash). Returns the
/// address of the handler it hooked.
pub fn install(base: usize, handlers: &HashMap<u64, u32>) -> Result<usize, InstallError> {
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
    state: Mutex::new(State::default()),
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
    if panic::catch_unwind(AssertUnwindSafe(|| state.advance())).is_err() {
      state.failed = true;
      error!("the tick panicked: it will not run again");
    }
  }
}

#[derive(Default)]
struct State {
  /// A tick panicked and may have left this half-changed.
  failed: bool,
  frame: Option<i32>,
  calls: u32,
  ticks: u32,
  reported: Option<Instant>,
}

impl State {
  fn advance(&mut self) {
    self.calls += 1;
    // SAFETY: this is a thread of the game running a script: it has just called the tick command.
    let frame = unsafe { misc::get_frame_count() };
    if self.frame == Some(frame) {
      return;
    }
    if self.frame.is_none() {
      info!(thread = ?thread::current().id(), frame, "first tick on a script thread");
    }
    self.frame = Some(frame);
    self.ticks += 1;
    if self.reported.is_none_or(|at| at.elapsed() >= REPORT_INTERVAL) {
      self.report(frame);
    }
  }

  fn report(&mut self, frame: i32) {
    // SAFETY: as in `advance`, and the ped is the one the game has just named as the player's.
    let (hours, minutes, seconds, player, position) = unsafe {
      let player = player::player_ped_id();
      let position = player.map(|ped| entity::get_entity_coords(ped.into(), true));
      (
        clock::get_clock_hours(),
        clock::get_clock_minutes(),
        clock::get_clock_seconds(),
        player,
        position,
      )
    };
    let player = player
      .map(Ped::to_cells)
      .map_or_else(|| "none".to_owned(), |[a, b]| format!("{a:016X}:{b:016X}"));
    let position = position.map_or_else(
      || "none".to_owned(),
      |at| format!("{:.2} {:.2} {:.2}", at.x, at.y, at.z),
    );
    info!(
      frame,
      ticks = self.ticks,
      calls = self.calls,
      clock = format_args!("{hours:02}:{minutes:02}:{seconds:02}"),
      %player,
      %position,
      "tick"
    );
    self.calls = 0;
    self.ticks = 0;
    self.reported = Some(Instant::now());
  }
}
