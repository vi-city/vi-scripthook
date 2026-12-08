//! The scripthook: a DLL in the process that runs the game.
//!
//! It finds the game's image and the native handlers in it, then runs a tick on the game's script thread, and
//! reports through `tracing` to `vi_scripthook.log` beside itself.

#![cfg(windows)]

mod commands;
mod entry;
mod image;
mod logging;
mod tick;

use std::{
  collections::HashMap,
  panic,
  path::PathBuf,
  thread,
  time::{Duration, Instant},
};

use tracing::{error, info, warn};
use vi_core::natives;
use vi_process::module;

use crate::image::GameImage;

const LOG_FILE: &str = "vi_scripthook.log";

/// How long to wait for larp to load the game. It does so within a second of starting; a process that never does (one
/// of larp's other commands) is left alone after this.
const GAME_IMAGE_TIMEOUT: Duration = Duration::from_secs(120);
const GAME_IMAGE_POLL: Duration = Duration::from_millis(100);

/// The scripthook's own thread, started when the DLL is loaded. `module` is this DLL.
fn start(module: usize) {
  // Without a log there is no way to report anything, a failure to open it included; carry on regardless.
  let _ = module::path(module).map(|path| logging::init(&path.with_file_name(LOG_FILE)));
  panic::set_hook(Box::new(|info| error!("panic: {info}")));
  // A panic must not take the thread, and with it the process, down: the hook above has logged it.
  let _ = panic::catch_unwind(run);
}

fn run() {
  info!(version = env!("CARGO_PKG_VERSION"), host = %path_text(module::path(0)), "scripthook loaded");

  let Some(game) = wait_for_game() else {
    let waited_s = GAME_IMAGE_TIMEOUT.as_secs();
    warn!(waited_s, "no game image: nothing to do in this process");
    return;
  };
  info!(base = format_args!("{:#X}", game.base), file = %path_text(module::path(game.base)), "game image found");
  describe_build(&game);
  if let Some(natives) = scan_natives(&game) {
    start_tick(&game, &natives);
  }
}

fn start_tick(game: &GameImage, natives: &HashMap<u64, u32>) {
  match tick::install(game.base, natives) {
    Ok(address) => info!(address = format_args!("{address:#X}"), "tick hook installed"),
    Err(error) => error!(%error, "tick hook not installed"),
  }
}

fn wait_for_game() -> Option<GameImage> {
  let deadline = Instant::now() + GAME_IMAGE_TIMEOUT;
  loop {
    if let Some(game) = image::find() {
      return Some(game);
    }
    if Instant::now() >= deadline {
      return None;
    }
    thread::sleep(GAME_IMAGE_POLL);
  }
}

fn describe_build(game: &GameImage) {
  let headers = game.view.headers();
  info!(
    version = game.build.map_or("unknown", |build| build.version),
    stamp = format_args!("{:#010X}", headers.time_date_stamp),
    image_size = format_args!("{:#X}", headers.size_of_image),
    "game build"
  );
  if game.build.is_none() {
    warn!("the scripthook has not been checked against this game build");
  }
  if let Some(pdb) = game.view.pdb_info() {
    info!(signature = %pdb.signature(), path = pdb.path, "game pdb");
  }
}

/// The game's native handlers, RVA by hash. `None` once the reason is logged.
fn scan_natives(game: &GameImage) -> Option<HashMap<u64, u32>> {
  let started = Instant::now();
  let scan = match natives::scan(&game.view) {
    Ok(scan) => scan,
    Err(error) => {
      error!(%error, "native scan failed");
      return None;
    }
  };
  info!(
    handlers = scan.entries.len(),
    functions = scan.functions_examined,
    fingerprint = format_args!("{:016X}", scan.fingerprint()),
    elapsed_ms = started.elapsed().as_millis() as u64,
    "natives scanned"
  );
  match scan.by_hash() {
    Ok(natives) => Some(natives),
    Err(hash) => {
      error!(
        hash = format_args!("{hash:#018X}"),
        "native scan failed: two handlers report one hash"
      );
      None
    }
  }
}

fn path_text(path: Option<PathBuf>) -> String {
  path.map_or_else(|| "?".to_owned(), |path| path.display().to_string())
}
