//! A stand-in for a system DLL that `larp.exe` loads from its own folder first: it forwards every export to the
//! system's copy (`build.rs`) and loads the scripthook.

#![cfg(windows)]

mod entry;

use std::{fs, path::Path};

use vi_process::module;

const SCRIPTHOOK: &str = "vi_scripthook.dll";
const LOG: &str = "vi_loader.log";

fn load_scripthook(loader: usize) {
  let Some(own_dir) = module::path(loader).and_then(|path| path.parent().map(Path::to_owned)) else {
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

fn report(dir: &Path, line: &str) {
  // This file is the loader's only voice: when it cannot be written, there is nowhere left to say so.
  let _ = fs::write(dir.join(LOG), format!("{line}\r\n"));
}
