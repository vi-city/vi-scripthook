//! The link between the scripthook in the game's process and the programs that drive it. A client connects to the
//! scripthook's named pipe, writes one request as a line of JSON, reads one answer as a line of JSON, and closes:
//! no session, so a client that dies leaves nothing behind.

#![cfg(windows)]

mod message;
mod pipe;

pub use message::{
  Answer, CommandCost, Costs, Evaluation, Level, LogLine, Output, Request, Run, ScriptCost, Status, Tick, Timers,
};
pub use pipe::{Client, LinkError, MCP_PORT, PIPE, Server};
