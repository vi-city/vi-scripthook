//! The way into the process.
//!
//! `larp.exe` imports a few system DLLs that Windows looks for beside the program first. Built under one of their
//! names and put in `Larp\bin`, this DLL forwards every call to the system's copy (`build.rs`, `entry.rs`) and loads
//! the scripthook. It does nothing else, so it rarely needs to change.

#![cfg(windows)]

mod entry;

use std::{fs, path::Path};

use vi_process::module;

const SCRIPTHOOK: &str = "vi_scripthook.dll";
const LOG: &str = "vi_loader.log";

/// Loads the scripthook: `Larp\bin\<proxy>.dll` loads `Larp\mods\vi_scripthook.dll`, or a copy beside itself.
fn load_scripthook(loader: usize) {
  let Some(own_dir) = module::path(loader).and_then(|path| path.parent().map(Path::to_owned)) else {
    // Without its own path the loader knows of no folder to look in or to report to.
    return;
  };
  let candidates = [
    own_dir.join("..").join("mods").join(SCRIPTHOOK),
    own_dir.join(SCRIPTHOOK),
  ];
  let Some(scripthook) = candidates.iter().find(|path| path.exists()) else {
    report(
      &own_dir,
      &format!("no {SCRIPTHOOK} in ..\\mods or beside the loader: only passing calls through"),
    );
    return;
  };
  let outcome = match module::load(scripthook) {
    Ok(_) => format!("loaded {}", scripthook.display()),
    Err(error) => error.to_string(),
  };
  report(scripthook.parent().unwrap_or(&own_dir), &outcome);
}

/// One line saying what the loader did, replacing the last run's.
fn report(dir: &Path, line: &str) {
  // This file is the loader's only voice: when it cannot be written, there is nowhere left to say so.
  let _ = fs::write(dir.join(LOG), format!("{line}\r\n"));
}
