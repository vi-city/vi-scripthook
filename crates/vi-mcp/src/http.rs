//! The server over HTTP, for when the scripthook starts it with the game: nobody holds its stdin and stdout then, so
//! a client reaches it at `http://127.0.0.1:<port>/mcp`.
//!
//! Only this machine can connect, and a request that names an origin is refused: a web page open in a browser here
//! must not be able to run code in the game.

use std::{io, net::Ipv4Addr, sync::Arc};

use rmcp::transport::streamable_http_server::{
  StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio::net::TcpListener;

use crate::tools::Server;

pub const PATH: &str = "/mcp";

/// Serves until the process ends. `Err` when the port cannot be had.
pub async fn serve(port: u16, server: Server) -> io::Result<()> {
  let config = StreamableHttpServerConfig::default().enforce_origin_validation();
  let service = StreamableHttpService::new(
    move || Ok(server.clone()),
    Arc::new(LocalSessionManager::default()),
    config,
  );
  let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
  axum::serve(listener, axum::Router::new().nest_service(PATH, service)).await
}
