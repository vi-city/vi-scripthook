use std::{env, error::Error, io};

use rmcp::{ServiceExt, transport::stdio};
use vi_link::PIPE;
use vi_mcp::{game::Game, http, tools::Server};

const USAGE: &str = "\
vi-mcp                 serve MCP on stdin and stdout, for the client that started it
vi-mcp --http <port>   serve MCP at http://127.0.0.1:<port>/mcp, as the scripthook starts it
  --pipe <name>        reach the scripthook at this pipe, not the usual one";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
  // Stdout carries the protocol: whatever is logged goes to stderr.
  tracing_subscriber::fmt()
    .with_writer(io::stderr)
    .with_ansi(false)
    .init();
  let mut args: Vec<String> = env::args().skip(1).collect();
  let pipe = match args.iter().position(|arg| arg == "--pipe") {
    Some(at) if at + 1 < args.len() => {
      let pipe = args.remove(at + 1);
      args.remove(at);
      pipe
    }
    Some(_) => return Err(format!("--pipe: expected a pipe's name\n{USAGE}").into()),
    None => PIPE.to_owned(),
  };
  let server = Server::new(Game::new(pipe));
  match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
    [] => {
      server.serve(stdio()).await?.waiting().await?;
    }
    ["--http", port] => {
      let port = port
        .parse()
        .map_err(|_| format!("--http {port}: expected a port\n{USAGE}"))?;
      http::serve(port, server).await?;
    }
    _ => return Err(USAGE.into()),
  }
  Ok(())
}
