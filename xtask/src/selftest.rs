use std::{
  ffi::CString,
  fs,
  io::{Read, Write},
  net::{Ipv4Addr, TcpStream},
  path::{Path, PathBuf},
  thread,
  time::{Duration, Instant},
};

use vi_core::{
  builds,
  natives::{self, NativeScan},
  pe::ImageView,
  vm,
};
use vi_link::{Client, LinkError, ScriptFolder, Status};
use vi_process::module;

use crate::{Options, install, workspace_root};

const LOG_TIMEOUT: Duration = Duration::from_secs(30);
/// A pipe and a port of the selftest's own, set in the settings it installs: a desktop app or an agent that is
/// open meanwhile goes on with the usual ones, and does not take this scripthook for the game's.
const PIPE: &str = r"\\.\pipe\vi-scripthook-selftest";
const MCP_PORT: u16 = 46_830;
const GET_LOCAL_PLAYER_PED: u64 = 0x6471_F11F_F69D_8A77;
const FINAL_EVENTS: [&str; 5] = [
  "tick hook installed",
  "tick hook not installed",
  "native scan failed",
  "no game image",
  "panic",
];

/// Known limit: nothing calls the hooked function outside the game, so the tick itself is not exercised here.
pub fn run(options: &Options<'_>) -> Result<(), String> {
  let exe = options.path("--exe", "game_scarlett_master.exe");
  let proxy = install::proxy(options)?;

  let built = install::build(proxy)?;
  let stage = workspace_root().join("target").join("selftest");
  if stage.exists() {
    fs::remove_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;
  }
  let installed = install::install(&built, &stage, proxy)?;
  let settings = installed.scripthook.with_file_name("vi_scripthook_conf.toml");
  let text = format!("[link]\npipe = '{PIPE}'\n\n[mcp]\nport = {MCP_PORT}\n");
  fs::write(&settings, text).map_err(|error| format!("{}: {error}", settings.display()))?;
  let (expected, build, tick_rva) = scan_file(&exe)?;

  let game = module::map_image(&exe).map_err(|error| error.to_string())?;
  println!("game image mapped at {game:#X}");
  let loader = module::load(&installed.loader).map_err(|error| error.to_string())?;
  check_forwarders(loader, proxy)?;

  let log_path = installed.scripthook.with_file_name("vi_scripthook.log");
  let log = wait_for_log(&log_path)?;
  println!("--- {}", log_path.display());
  print!("{log}");
  println!("---");
  check_log(&log, game, &expected, tick_rva)?;
  check_link(build, log_path.parent().unwrap_or(&stage))?;
  check_mcp()?;
  println!(
    "selftest passed: the scripthook found the image and its handlers, hooked the tick, answers its pipe and started \
     its MCP server"
  );
  Ok(())
}

const MCP_TIMEOUT: Duration = Duration::from_secs(10);

/// The MCP server the scripthook started answers the protocol's handshake over HTTP. It ends with this process.
fn check_mcp() -> Result<(), String> {
  const HELLO: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"selftest","version":"0"}}}"#;
  let fail = |error| format!("the MCP server on port {MCP_PORT}: {error}");
  let mut stream = connect_mcp().map_err(fail)?;
  stream.set_read_timeout(Some(MCP_TIMEOUT)).map_err(fail)?;
  let request = format!(
    "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{MCP_PORT}\r\nAccept: application/json, text/event-stream\r\n\
     Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{HELLO}",
    HELLO.len()
  );
  stream.write_all(request.as_bytes()).map_err(fail)?;
  let mut answer = String::new();
  let mut chunk = [0; 4096];
  // The answer may come as a stream the server keeps open: read until it is there.
  while !answer.contains(r#""jsonrpc""#) {
    let read = stream.read(&mut chunk).map_err(fail)?;
    if read == 0 {
      break;
    }
    answer.push_str(&String::from_utf8_lossy(&chunk[..read]));
  }
  if !answer.contains(r#""serverInfo":{"name":"vi-mcp""#) {
    return Err(format!("the MCP server on port {MCP_PORT} answered: {answer}"));
  }
  println!("the MCP server the scripthook started answers at http://127.0.0.1:{MCP_PORT}/mcp");
  Ok(())
}

fn connect_mcp() -> std::io::Result<TcpStream> {
  let deadline = Instant::now() + MCP_TIMEOUT;
  loop {
    match TcpStream::connect((Ipv4Addr::LOCALHOST, MCP_PORT)) {
      Ok(stream) => return Ok(stream),
      Err(error) if Instant::now() >= deadline => return Err(error),
      Err(_) => thread::sleep(Duration::from_millis(50)),
    }
  }
}

/// The scan of the file, the version of the build it is if a known one, and the RVA the tick should be hooked at:
/// the dispatch function where it and the frame counter are found, as the scripthook decides, else
/// `GET_LOCAL_PLAYER_PED`.
fn scan_file(exe: &Path) -> Result<(NativeScan, Option<&'static str>, u32), String> {
  let data = fs::read(exe).map_err(|error| format!("{}: {error}", exe.display()))?;
  let image = ImageView::from_file(&data).map_err(|error| format!("{}: {error}", exe.display()))?;
  let build = builds::identify(image.headers()).map(|build| build.version);
  let scan = natives::scan(&image).map_err(|error| error.to_string())?;
  let handler = |hash: u64| {
    scan
      .entries
      .iter()
      .find(|entry| entry.hash == hash)
      .map(|entry| entry.rva)
  };
  let counter = handler(vm::GET_FRAME_COUNT).map(|handler| vm::frame_counter(&image, handler));
  let tick_rva = match (vm::dispatch(&image), counter) {
    (Ok(dispatch), Some(Ok(_))) => dispatch,
    _ => handler(GET_LOCAL_PLAYER_PED).ok_or("the scan of the file finds no GET_LOCAL_PLAYER_PED handler")?,
  };
  Ok((scan, build, tick_rva))
}

/// Known limit: with no tick here, what the tick does for the link (running code, reloading) is not exercised.
fn check_link(build: Option<&str>, mods: &Path) -> Result<(), String> {
  let client = Client::new(PIPE);
  let status = client
    .status()
    .map_err(|error| format!("status over the link: {error}"))?;
  let expected = Status {
    version: env!("CARGO_PKG_VERSION").to_owned(),
    protocol: vi_link::PROTOCOL,
    build: build.map(str::to_owned),
    tick: None,
    scripts: Vec::new(),
    scripts_dir: status.scripts_dir.clone(),
    // The one folder of the default settings, and the list of the scripts turned off beside the settings.
    folders: vec![ScriptFolder {
      dir: status.scripts_dir.clone(),
      only: None,
    }],
    off_dir: mods.display().to_string(),
  };
  if status != expected {
    return Err(format!("the link's status is {status:?}, not {expected:?}"));
  }
  if !Path::new(&status.scripts_dir).ends_with("mods/scripts") {
    return Err(format!("the link's scripts folder is {}", status.scripts_dir));
  }
  let output = client
    .output(0)
    .map_err(|error| format!("the log over the link: {error}"))?;
  if !output
    .lines
    .iter()
    .any(|line| line.text.starts_with("tick hook installed"))
  {
    return Err("the log over the link does not have the lines of the log file".to_owned());
  }
  match client.eval("1", None, Duration::from_secs(1)) {
    Err(LinkError::NotTicking) => {}
    other => return Err(format!("code run with no tick was answered {other:?}")),
  }
  println!("the link answers: status, the log, and that the game is not running scripts");
  Ok(())
}

fn check_log(log: &str, game: usize, expected: &NativeScan, tick_rva: u32) -> Result<(), String> {
  if log.contains("link not open") {
    return Err("the scripthook could not open its pipe, which the selftest needs: is the game running?".to_owned());
  }
  let wanted = [
    "link open".to_owned(),
    "MCP server started".to_owned(),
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
