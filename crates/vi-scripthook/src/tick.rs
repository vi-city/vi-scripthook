//! The scripthook's tick: its turn to run on a script thread of the game, once a frame.
//!
//! The game has no command a script must call to yield, so the tick rides on one the game's own scripts call every
//! frame: `PLAYER_PED_ID`. A hook on its handler (MinHook's) runs the original and then, the first time in each
//! frame, the tick. That puts the tick where native commands may be called: on a thread of the game, inside a
//! script's own call.
//!
//! For now the tick reports what it reads through native commands, once a second.
//!
//! `unsafe` because the hook's detour is called by the game, and the tick calls the game's handlers.

#![allow(unsafe_code)]

use std::{
  collections::HashMap,
  ffi::c_void,
  fmt,
  panic::{self, AssertUnwindSafe},
  sync::OnceLock,
  thread,
  time::{Duration, Instant},
};

use minhook::{MH_STATUS, MinHook};
use parking_lot::Mutex;
use tracing::{error, info};
use vi_core::call::{CallContext, Handler};

use crate::commands::{Commands, MissingCommand, PLAYER_PED_ID};

const REPORT_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug)]
pub enum InstallError {
  Missing(MissingCommand),
  /// MinHook refused the hook; what it answered.
  Hook(MH_STATUS),
  AlreadyInstalled,
}

impl fmt::Display for InstallError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      InstallError::Missing(error) => error.fmt(f),
      InstallError::Hook(status) => write!(f, "PLAYER_PED_ID cannot be hooked: {status:?}"),
      InstallError::AlreadyInstalled => f.write_str("the tick is installed already"),
    }
  }
}

impl std::error::Error for InstallError {}

impl From<MissingCommand> for InstallError {
  fn from(error: MissingCommand) -> Self {
    InstallError::Missing(error)
  }
}

struct Ticker {
  commands: Commands,
  state: Mutex<State>,
}

static TICKER: OnceLock<Ticker> = OnceLock::new();

/// Starts the tick in the game image at `base`, whose native handlers are `natives` (RVA by hash). Returns the
/// address of the handler it hooked.
pub fn install(base: usize, natives: &HashMap<u64, u32>) -> Result<usize, InstallError> {
  if TICKER.get().is_some() {
    return Err(InstallError::AlreadyInstalled);
  }
  let address = |hash: u64| natives.get(&hash).map(|&rva| base + rva as usize);
  // SAFETY: these are the addresses of the handlers the scan found in the image loaded at `base`.
  let unhooked = unsafe { Commands::resolve(address) }?;
  let target = unhooked.player_ped_id_handler() as *mut c_void;
  let detour = on_player_ped_id as Handler as *mut c_void;

  // The hook is created first and enabled last: what the detour needs is in place before a call can reach it.
  // SAFETY: the target is a function of the game with a handler's signature, which the detour has too.
  let trampoline = unsafe { MinHook::create_hook(target, detour) }.map_err(InstallError::Hook)? as usize;
  // The detour's call of PLAYER_PED_ID, and the tick's own, go to the original, not back into the hook.
  let original = |hash| {
    if hash == PLAYER_PED_ID {
      Some(trampoline)
    } else {
      address(hash)
    }
  };
  // SAFETY: as above, and the trampoline runs the handler it was made from.
  let commands = unsafe { Commands::resolve(original) }?;

  let ticker = Ticker {
    commands,
    state: Mutex::new(State::default()),
  };
  TICKER.set(ticker).map_err(|_| InstallError::AlreadyInstalled)?;
  // SAFETY: the hook was created above, and the ticker its detour uses is set.
  unsafe { MinHook::enable_hook(target) }.map_err(InstallError::Hook)?;
  Ok(target as usize)
}

/// What the game calls in place of `PLAYER_PED_ID`'s handler.
unsafe extern "win64" fn on_player_ped_id(context: *mut CallContext) {
  // Set before the hook was activated, so it is there for every call that arrives.
  let Some(ticker) = TICKER.get() else { return };
  // SAFETY: the context is the game's own, for this very command, passed on untouched.
  unsafe { (ticker.commands.player_ped_id_handler())(context) };
  ticker.on_script_thread();
}

impl Ticker {
  /// Called on a thread of the game, inside a script's call of a native command.
  fn on_script_thread(&self) {
    // Taken already when two of the game's threads arrive at once: one tick at a time is enough.
    let Some(mut state) = self.state.try_lock() else { return };
    if state.failed {
      return;
    }
    // A panic must not unwind into the game, which called this through the hook.
    if panic::catch_unwind(AssertUnwindSafe(|| state.advance(&self.commands))).is_err() {
      state.failed = true;
      error!("the tick panicked: it will not run again");
    }
  }
}

#[derive(Default)]
struct State {
  /// A tick panicked. Its state may be half-changed, so there are no more.
  failed: bool,
  /// The last frame a tick ran in.
  frame: Option<i32>,
  /// Calls of `PLAYER_PED_ID` and ticks since the last report.
  calls: u32,
  ticks: u32,
  reported: Option<Instant>,
}

impl State {
  fn advance(&mut self, commands: &Commands) {
    self.calls += 1;
    // SAFETY: this is a thread of the game running a script: it has just called PLAYER_PED_ID.
    let frame = unsafe { commands.frame_count() };
    if self.frame == Some(frame) {
      return;
    }
    if self.frame.is_none() {
      info!(thread = ?thread::current().id(), frame, "first tick on a script thread");
    }
    self.frame = Some(frame);
    self.ticks += 1;
    if self.reported.is_none_or(|at| at.elapsed() >= REPORT_INTERVAL) {
      self.report(commands, frame);
    }
  }

  fn report(&mut self, commands: &Commands, frame: i32) {
    // SAFETY: as in `advance`. A reference `PLAYER_PED_ID` has just returned names a live entity.
    let (clock, player, position) = unsafe {
      let player = commands.player_ped();
      let position = (!player.is_null()).then(|| commands.entity_coords(player));
      (commands.clock(), player, position)
    };
    let position = position.map_or_else(
      || "none".to_owned(),
      |at| format!("{:.2} {:.2} {:.2}", at.x, at.y, at.z),
    );
    info!(
      frame,
      ticks = self.ticks,
      calls = self.calls,
      clock = format_args!("{:02}:{:02}:{:02}", clock.hours, clock.minutes, clock.seconds),
      player = format_args!("{:016X}:{:016X}", player.0[0], player.0[1]),
      %position,
      "tick"
    );
    self.calls = 0;
    self.ticks = 0;
    self.reported = Some(Instant::now());
  }
}
