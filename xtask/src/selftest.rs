use std::{
  ffi::CString,
  fs,
  path::{Path, PathBuf},
  thread,
  time::{Duration, Instant},
};

use vi_core::{
  natives::{self, NativeScan},
  pe::ImageView,
};
use vi_process::module;

use crate::{Options, install, workspace_root};

const LOG_TIMEOUT: Duration = Duration::from_secs(30);
const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const FINAL_EVENTS: [&str; 5] = [
  "tick hook installed",
  "tick hook not installed",
  "native scan failed",
  "no game image",
  "panic",
];

/// Known limit: nothing calls the hooked handler outside the game, so the tick itself is not exercised here.
pub fn run(options: &Options<'_>) -> Result<(), String> {
  let exe = options.path("--exe", "game_scarlett_master.exe");
  let proxy = install::proxy(options)?;

  let built = install::build(proxy)?;
  let stage = workspace_root().join("target").join("selftest");
  if stage.exists() {
    fs::remove_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;
  }
  let installed = install::install(&built, &stage, proxy)?;
  let expected = scan_file(&exe)?;

  let game = module::map_image(&exe).map_err(|error| error.to_string())?;
  println!("game image mapped at {game:#X}");
  let loader = module::load(&installed.loader).map_err(|error| error.to_string())?;
  check_forwarders(loader, proxy)?;

  let log_path = installed.scripthook.with_file_name("vi_scripthook.log");
  let log = wait_for_log(&log_path)?;
  println!("--- {}", log_path.display());
  print!("{log}");
  println!("---");
  check_log(&log, game, &expected)?;
  println!("selftest passed: the scripthook found the image and its handlers, and hooked the tick");
  Ok(())
}

fn scan_file(exe: &Path) -> Result<NativeScan, String> {
  let data = fs::read(exe).map_err(|error| format!("{}: {error}", exe.display()))?;
  let image = ImageView::from_file(&data).map_err(|error| format!("{}: {error}", exe.display()))?;
  natives::scan(&image).map_err(|error| error.to_string())
}

fn check_log(log: &str, game: usize, expected: &NativeScan) -> Result<(), String> {
  let tick_rva = expected
    .entries
    .iter()
    .find(|entry| entry.hash == PLAYER_PED_ID)
    .ok_or("the scan of the file finds no PLAYER_PED_ID handler")?
    .rva;
  let wanted = [
    format!("base={game:#X}"),
    format!("handlers={}", expected.entries.len()),
    format!("fingerprint={:016X}", expected.fingerprint()),
    format!("tick hook installed address={:#X}", game + tick_rva as usize),
  ];
  match wanted.iter().find(|text| !log.contains(text.as_str())) {
    Some(missing) => Err(format!("the scripthook's log does not say \"{missing}\"")),
    None => Ok(()),
  }
}

fn check_forwarders(loader: usize, proxy: &str) -> Result<(), String> {
  let system_root = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
  let system_path = PathBuf::from(system_root).join("System32").join(format!("{proxy}.dll"));
  let system = module::load(&system_path).map_err(|error| error.to_string())?;
  let data = fs::read(&system_path).map_err(|error| format!("{}: {error}", system_path.display()))?;
  let image = ImageView::from_file(&data).map_err(|error| format!("{}: {error}", system_path.display()))?;

  let mut checked = 0;
  for export in image.exports() {
    // A name or an ordinal that cannot be asked for resolves to nothing, which is reported below as any other.
    let resolve = |module| match export.name {
      Some(name) => CString::new(name)
        .ok()
        .and_then(|name| module::export_by_name(module, &name)),
      None => u16::try_from(export.ordinal)
        .ok()
        .and_then(|ordinal| module::export_by_ordinal(module, ordinal)),
    };
    // The proxy has an entry point of its own.
    if export.name == Some("DllMain") {
      continue;
    }
    let ours = resolve(loader);
    if ours.is_none() || ours != resolve(system) {
      let label = export
        .name
        .map_or_else(|| format!("#{}", export.ordinal), str::to_owned);
      return Err(format!(
        "{proxy}.dll export {label} does not reach the system DLL through the proxy"
      ));
    }
    checked += 1;
  }
  println!("{checked} exports of {proxy}.dll reach the system DLL through the proxy");
  Ok(())
}

fn wait_for_log(path: &Path) -> Result<String, String> {
  let deadline = Instant::now() + LOG_TIMEOUT;
  loop {
    // Not there yet, or mid-write: read again.
    let log = fs::read_to_string(path).unwrap_or_default();
    if FINAL_EVENTS.iter().any(|event| log.contains(event)) {
      return Ok(log);
    }
    if Instant::now() >= deadline {
      return Err(format!(
        "{}: the scripthook did not finish starting in {} s. The log so far:\n{log}",
        path.display(),
        LOG_TIMEOUT.as_secs()
      ));
    }
    thread::sleep(Duration::from_millis(50));
  }
}
