//! The scripthook: a DLL in the process that runs the game.
//!
//! So far it finds the game's image and the native handlers in it, and writes
//! what it found to `vi_scripthook.log` beside itself.

#![cfg(windows)]

mod image;
mod logging;
mod memory;

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::panic;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tracing::{error, info, warn};
use vi_core::natives;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

use crate::image::GameImage;

const LOG_FILE: &str = "vi_scripthook.log";

/// How long to wait for larp to load the game. It does so within a second of
/// starting; a process that never does (one of larp's other commands) is left
/// alone after this.
const GAME_IMAGE_TIMEOUT: Duration = Duration::from_secs(120);
const GAME_IMAGE_POLL: Duration = Duration::from_millis(100);

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // Nothing here may run under the loader lock, which DllMain holds.
        let module = module as usize;
        thread::spawn(move || start(module));
    }
    1
}

fn start(module: usize) {
    let log_path = module_path(module).map(|path| path.with_file_name(LOG_FILE));
    // Without a log there is no way to report anything; carry on regardless.
    let _ = log_path.map(|path| logging::init(&path));
    panic::set_hook(Box::new(|info| error!("panic: {info}")));
    // A panic must not unwind into the thread's foreign caller.
    let _ = panic::catch_unwind(run);
}

fn run() {
    let host = module_path(0).map_or_else(|| "?".to_owned(), |path| path.display().to_string());
    info!(version = env!("CARGO_PKG_VERSION"), %host, "scripthook loaded");

    let Some(game) = wait_for_game() else {
        let waited_s = GAME_IMAGE_TIMEOUT.as_secs();
        warn!(waited_s, "no game image: nothing to do in this process");
        return;
    };
    let file =
        module_path(game.base).map_or_else(|| "?".to_owned(), |path| path.display().to_string());
    let headers = game.view.headers();
    info!(base = format_args!("{:#X}", game.base), %file, "game image found");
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

    let started = Instant::now();
    match natives::scan(&game.view) {
        Ok(scan) => {
            info!(
                handlers = scan.entries.len(),
                functions = scan.functions_examined,
                fingerprint = format_args!("{:016X}", scan.fingerprint()),
                elapsed_ms = started.elapsed().as_millis() as u64,
                "natives scanned"
            );
            if let Err(hash) = scan.by_hash() {
                error!(
                    hash = format_args!("{hash:#018X}"),
                    "two handlers report one hash"
                );
            }
        }
        Err(error) => error!(%error, "native scan failed"),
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

/// The file a module was loaded from. `0` is the process's program.
fn module_path(module: usize) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: the buffer is writable for the length passed.
    let len =
        unsafe { GetModuleFileNameW(module as HMODULE, buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;
    (len != 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}
