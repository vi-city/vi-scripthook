use std::{env, error::Error, io};

use rmcp::{ServiceExt, transport::stdio};
use vi_link::PIPE;
use vi_mcp::{game::Game, http, tools::Server};

const USAGE: &str = "\
vi-mcp                 serve MCP on stdin and stdout, for the client that started it
vi-mcp --http <port>   serve MCP at http://127.0.0.1:<port>/mcp, as the scripthook starts it";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
  // Stdout carries the protocol: whatever is logged goes to stderr.
  tracing_subscriber::fmt()
    .with_writer(io::stderr)
    .with_ansi(false)
    .init();
  let server = Server::new(Game::new(PIPE));
  let args: Vec<String> = env::args().skip(1).collect();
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
