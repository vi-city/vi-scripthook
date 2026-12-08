//! The link between the scripthook in the game's process and the programs that drive it. A client connects to the
//! scripthook's named pipe, writes one request as a line of JSON, reads one answer as a line of JSON, and closes:
//! no session, so a client that dies leaves nothing behind.

#![cfg(windows)]

mod message;
mod pipe;

use std::path::{Path, PathBuf};

pub use message::{
  Answer, CommandCost, Costs, Evaluation, Level, LogLine, Output, Request, Run, ScriptCost, ScriptFolder, Status, Tick,
  Timers,
};
pub use pipe::{Client, LinkError, MCP_PORT, PIPE, PROTOCOL, Server};

/// Where the snippets are, the code run on request that the programs driving the game keep: a folder beside the
/// scripts folder the scripthook reports (`Status::scripts_dir`).
pub fn snippets_dir(scripts_dir: &Path) -> Option<PathBuf> {
  scripts_dir.parent().map(|mods| mods.join("snippets"))
}
