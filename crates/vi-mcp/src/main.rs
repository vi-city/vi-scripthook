use std::{error::Error, io};

use rmcp::{ServiceExt, transport::stdio};
use vi_link::PIPE;
use vi_mcp::{game::Game, tools::Server};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
  // Stdout carries the protocol: whatever is logged goes to stderr.
  tracing_subscriber::fmt()
    .with_writer(io::stderr)
    .with_ansi(false)
    .init();
  let service = Server::new(Game::new(PIPE)).serve(stdio()).await?;
  service.waiting().await?;
  Ok(())
}
