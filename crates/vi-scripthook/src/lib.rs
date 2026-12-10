#![cfg(windows)]

mod animation_command;
mod animation_component;
mod animation_record;
pub mod config;
pub mod context;
mod controls;
mod emergent_entry;
mod entry;
mod gps_request;
mod handlers;
pub mod host;
mod image;
mod link;
mod logging;
pub mod managed;
mod managed_text;
mod mcp;
mod native_scope;
mod network_group_text;
pub mod own;
pub mod pool;
mod scoped_event;
mod script_field;
mod script_lock;
mod script_table;
pub mod sources;
mod spatial_record_query;
pub mod task_types;
pub mod tasks;
mod tick;
mod ui;

use std::{
  collections::HashMap,
  panic,
  path::{Path, PathBuf},
  thread,
  time::{Duration, Instant},
};

use tracing::{error, info, warn};
use vi_core::{
  natives,
  places::{Managed, Programs},
  vm,
};
use vi_process::{input, module};

use crate::{image::GameImage, link::Inbox};

const GAME_IMAGE_TIMEOUT: Duration = Duration::from_secs(120);
const GAME_IMAGE_POLL: Duration = Duration::from_millis(100);

fn start(module: usize) {
  let own_path = module::path(module);
  // The settings and the files they name are beside this DLL.
  let dir = own_path
    .as_deref()
    .and_then(Path::parent)
    .map_or_else(PathBuf::new, Path::to_path_buf);
  let loaded = config::load(&dir);
  let config = loaded.config();
  // Without a log there is no way to report anything, a failure to open it included; carry on regardless.
  let log = dir.join(&config.log.file);
  let _ = logging::init(&log, config.log.level);
  panic::set_hook(Box::new(|info| error!("panic: {info}")));
  let file = dir.join(config::FILE);
  match &loaded {
    config::Loaded::Read(_) => info!(file = %file.display(), "settings read"),
    config::Loaded::Written(_) => info!(file = %file.display(), "no settings: written with the defaults"),
    config::Loaded::Defaults(error) => error!(%error, "the default settings are used"),
  }
  let settings = tick::Settings {
    folders: config.folders(&dir),
    home: dir.clone(),
    // `Config::parse` refuses a key that is none.
    reload_key: config.reload_key().ok().flatten().map(input::function_key),
    budget: config.budget(),
  };
  // A panic must not take the thread, and with it the process, down: the hook above has logged it.
  let log_dir = log.parent().map_or_else(|| dir.clone(), Path::to_path_buf);
  let _ = panic::catch_unwind(|| run(settings, &config, own_path.as_deref(), &log_dir));
}

fn run(settings: tick::Settings, config: &config::Config, own_path: Option<&Path>, log_dir: &Path) {
  info!(version = env!("CARGO_PKG_VERSION"), host = %path_text(module::path(0)), "scripthook loaded");
  let inbox = link::start(&settings.folders, &config.link.pipe);
  start_mcp(own_path, config, log_dir);
  start_ui(config);

  let Some(game) = wait_for_game() else {
    let waited_s = GAME_IMAGE_TIMEOUT.as_secs();
    warn!(waited_s, "no game image: nothing to do in this process");
    return;
  };
  info!(base = format_args!("{:#X}", game.base), file = %path_text(module::path(game.base)), "game image found");
  describe_build(&game);
  inbox.note_build(game.build.map(|build| build.version));
  if let Some(natives) = scan_natives(&game) {
    start_tick(&game, &natives, settings, inbox);
  }
}

fn start_ui(config: &config::Config) {
  if config.ui.enabled {
    ui::start();
  } else {
    info!("the scripts' documents are turned off in the settings");
  }
}

fn start_mcp(own_path: Option<&Path>, config: &config::Config, log_dir: &Path) {
  match own_path {
    Some(own_path) if config.mcp.enabled => mcp::start(own_path, config.mcp.port, &config.link.pipe, log_dir),
    Some(_) => info!("the MCP server is turned off in the settings"),
    None => {}
  }
}

fn start_tick(game: &GameImage, natives: &HashMap<u64, u32>, settings: tick::Settings, inbox: Inbox) {
  register_native_bridges(game, natives);
  if let Err(error) = vi_js::keys::set_namer(input::key_named) {
    warn!(%error, "the scripts name the keys as before");
  }
  let Some(source) = tick_source(game, natives) else {
    return;
  };
  match tick::install(game.base, natives, source, settings, inbox) {
    Ok(address) => {
      info!(
        address = format_args!("{address:#X}"),
        counter = format_args!("{:#X}", source.counter),
        wrappers = vi_natives::NATIVES.len(),
        "tick hook installed"
      );
    }
    Err(error) => error!(%error, "tick hook not installed: the scripts do not run"),
  }
}

fn register_native_bridges(game: &GameImage, natives: &HashMap<u64, u32>) {
  handlers::register_entity_resolver(game.base, &game.view);
  native_scope::register(game.base, &game.view);
  animation_component::register(
    game.base,
    &game.view,
    [
      vi_natives::animation_component::APPLY_VECTORS,
      vi_natives::animation_component::APPLY_FLOAT_PAIRS,
    ]
    .map(|hash| natives.get(&hash).copied()),
  );
  animation_command::register(
    game.base,
    &game.view,
    [
      vi_natives::animation_command::CREATE_SOURCE,
      vi_natives::animation_command::CREATE_DIRECTION,
      vi_natives::animation_command::CREATE_EXTENDED,
    ]
    .map(|hash| natives.get(&hash).copied()),
  );
  animation_record::register(
    game.base,
    &game.view,
    natives
      .get(&vi_natives::animation_record::CREATE_ANIMATION_RECORD)
      .copied(),
  );
  gps_request::register(
    game.base,
    &game.view,
    natives.get(&vi_natives::APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS).copied(),
  );
  emergent_entry::register(
    game.base,
    &game.view,
    natives.get(&vi_natives::INDEXED_EMERGENT_ENTRY).copied(),
  );
  scoped_event::register(
    game.base,
    &game.view,
    [
      vi_natives::scoped_event::ADVANCE_EVENT_CURSOR,
      vi_natives::scoped_event::PREPARE_EVENT_LIST,
    ]
    .map(|hash| natives.get(&hash).copied()),
    natives.get(&vi_natives::scoped_event::DISPATCH_SCOPED_EVENT).copied(),
    natives.get(&vi_natives::scoped_event::ENQUEUE_TYPED_EVENT).copied(),
    natives
      .get(&vi_natives::scoped_event::TRIGGER_NETWORK_SCRIPT_EVENT)
      .copied(),
  );
  script_field::register(
    game.base,
    &game.view,
    [
      vi_natives::script_field::SUBMIT_SCRIPT_FIELD_REFERENCE,
      vi_natives::script_field::REGISTER_UI_DATA_PROVIDER,
      vi_natives::script_field::SUBMIT_UI_FIELD_REFERENCE,
      vi_natives::script_field::SUBMIT_UI_FIELD_REFERENCE_MODE_2,
      vi_natives::script_field::SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE,
    ]
    .map(|hash| natives.get(&hash).copied()),
  );
  script_table::register(
    game.base,
    &game.view,
    natives.get(&vi_natives::script_table::COPY_SCRIPT_TABLE_ENTRY).copied(),
    natives
      .get(&vi_natives::script_table::COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE)
      .copied(),
  );
  spatial_record_query::register(
    game.base,
    &game.view,
    natives.get(&vi_natives::SUBMIT_SPATIAL_RECORD_QUERY).copied(),
  );
}

/// What the tick takes of the game's image, all found by its code: the function its hook is on, the frame
/// counter, and where the game keeps its programs and what makes objects of its VM. `None`, with the log told
/// why, where the scripts cannot be run.
fn tick_source(game: &GameImage, natives: &HashMap<u64, u32>) -> Option<tick::Source> {
  let places = Programs::find(&game.view).and_then(|programs| Ok((programs, Managed::find(&game.view)?)));
  let (programs, managed) = match places {
    Ok(places) => places,
    Err(error) => {
      error!(%error, "the scripts do not run: the game's code is not as expected");
      return None;
    }
  };
  if game.build.is_none() {
    // The places were found, and the layouts read at them are those of the builds that are known.
    warn!("this build of the game is not one the scripthook was checked against");
  }
  let counter = natives
    .get(&vm::GET_FRAME_COUNT)
    .ok_or(vm::VmError::NotFound)
    .and_then(|&handler| vm::frame_counter(&game.view, handler));
  match (vm::dispatch(&game.view), counter) {
    (Ok(dispatch), Ok(counter)) => Some(tick::Source {
      dispatch,
      counter,
      size_of_image: game.view.headers().size_of_image,
      programs,
      managed,
    }),
    (dispatch, counter) => {
      let dispatch = dispatch.err().map(|error| error.to_string());
      let counter = counter.err().map(|error| error.to_string());
      error!(
        ?dispatch,
        ?counter,
        "the scripts do not run: the game's script VM is not as expected"
      );
      None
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
