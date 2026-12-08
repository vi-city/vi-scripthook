//! The MCP server, `vi-mcp.exe` beside this DLL: started with the game and ended with it, so an agent finds it at
//! one address whenever the game runs. It is a process of its own, and a client of the link like any other.

use std::{
  fs::File,
  path::Path,
  process::{Command, Stdio},
};

use tracing::{error, info, warn};
use vi_process::child;

const PROGRAM: &str = "vi-mcp.exe";
/// What the server logs, in the folder of the scripthook's own log.
const LOG_FILE: &str = "vi_mcp.log";

/// Starts the server found beside `scripthook`, the path of this DLL, at `port`, a client of the link at `pipe`,
/// logging into `log_dir`. Without it the scripthook does all the rest.
pub fn start(scripthook: &Path, port: u16, pipe: &str, log_dir: &Path) {
  let program = scripthook.with_file_name(PROGRAM);
  if !program.is_file() {
    info!(program = %program.display(), "no MCP server beside the scripthook");
    return;
  }
  let mut command = Command::new(&program);
  command
    .args(["--http", &port.to_string(), "--pipe", pipe])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(log(&log_dir.join(LOG_FILE)));
  // Known limit: a server that ends at once, its port being taken, is not noticed here. Its log says so.
  match child::spawn_bound(&mut command) {
    Ok(process) => info!(process, url = %format_args!("http://127.0.0.1:{port}/mcp"), "MCP server started"),
    Err(error) => error!(%error, "MCP server not started"),
  }
}

fn log(path: &Path) -> Stdio {
  match File::create(path) {
    Ok(log) => log.into(),
    Err(error) => {
      warn!(%error, "the MCP server will run without a log");
      Stdio::null()
    }
  }
}
