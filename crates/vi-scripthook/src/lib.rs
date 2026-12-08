#![cfg(windows)]

mod entry;
mod handlers;
mod image;
mod link;
mod logging;
mod mcp;
mod tick;

use std::{
  collections::HashMap,
  panic,
  path::{Path, PathBuf},
  thread,
  time::{Duration, Instant},
};

use tracing::{error, info, warn};
use vi_core::{natives, vm};
use vi_process::module;

use crate::{image::GameImage, link::Inbox};

const LOG_FILE: &str = "vi_scripthook.log";
/// The folder of scripts, beside this DLL.
const SCRIPTS_DIR: &str = "scripts";

const GAME_IMAGE_TIMEOUT: Duration = Duration::from_secs(120);
const GAME_IMAGE_POLL: Duration = Duration::from_millis(100);

fn start(module: usize) {
  // Without a log there is no way to report anything, a failure to open it included; carry on regardless.
  let own_path = module::path(module);
  let _ = own_path
    .as_ref()
    .map(|path| logging::init(&path.with_file_name(LOG_FILE)));
  panic::set_hook(Box::new(|info| error!("panic: {info}")));
  let scripts_dir = own_path
    .as_ref()
    .map_or_else(|| PathBuf::from(SCRIPTS_DIR), |path| path.with_file_name(SCRIPTS_DIR));
  // A panic must not take the thread, and with it the process, down: the hook above has logged it.
  let _ = panic::catch_unwind(|| run(scripts_dir, own_path.as_deref()));
}

fn run(scripts_dir: PathBuf, own_path: Option<&Path>) {
  info!(version = env!("CARGO_PKG_VERSION"), host = %path_text(module::path(0)), "scripthook loaded");
  let inbox = link::start(&scripts_dir);
  if let Some(own_path) = own_path {
    mcp::start(own_path);
  }

  let Some(game) = wait_for_game() else {
    let waited_s = GAME_IMAGE_TIMEOUT.as_secs();
    warn!(waited_s, "no game image: nothing to do in this process");
    return;
  };
  info!(base = format_args!("{:#X}", game.base), file = %path_text(module::path(game.base)), "game image found");
  describe_build(&game);
  inbox.note_build(game.build.map(|build| build.version));
  if let Some(natives) = scan_natives(&game) {
    start_tick(&game, &natives, scripts_dir, inbox);
  }
}

fn start_tick(game: &GameImage, natives: &HashMap<u64, u32>, scripts_dir: PathBuf, inbox: Inbox) {
  let source = tick_source(game, natives);
  match tick::install(game.base, natives, source, scripts_dir, inbox) {
    Ok(address) => {
      info!(
        address = format_args!("{address:#X}"),
        ?source,
        wrappers = vi_natives::NATIVES.len(),
        "tick hook installed"
      );
    }
    Err(error) => error!(%error, "tick hook not installed"),
  }
}

/// The function every command call goes through, found by its code; where it is not, `PLAYER_PED_ID`.
fn tick_source(game: &GameImage, natives: &HashMap<u64, u32>) -> tick::Source {
  let counter = natives
    .get(&vm::GET_FRAME_COUNT)
    .ok_or(vm::VmError::NotFound)
    .and_then(|&handler| vm::frame_counter(&game.view, handler));
  match (vm::dispatch(&game.view), counter) {
    (Ok(rva), Ok(counter)) => tick::Source::Dispatch { rva, counter },
    (dispatch, counter) => {
      let dispatch = dispatch.err().map(|error| error.to_string());
      let counter = counter.err().map(|error| error.to_string());
      warn!(
        ?dispatch,
        ?counter,
        "the tick rides on PLAYER_PED_ID: it misses the frames in which no script calls it"
      );
      tick::Source::Command
    }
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
