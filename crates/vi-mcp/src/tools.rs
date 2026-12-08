//! The MCP server: each tool is a thin call into `natives` or `game`.

use std::sync::Arc;

use rmcp::{
  ServerHandler,
  handler::server::wrapper::Parameters,
  model::{Implementation, ServerCapabilities, ServerConfig},
  schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;

use crate::{game::Game, natives};

const INSTRUCTIONS: &str = "\
Looks up the native commands of GTA VI and runs JavaScript in the person's running game, through vi-scripthook.

- The code runs in the person's game and changes it. Reading is free; ask the person before anything that moves, \
spawns, deletes or saves.
- A command called with values it does not expect can crash the game. The signatures come from a catalog and are \
leads, not facts: `describe_native` gives the catalog's confidence in each. Describe a command before its first use.
- Handles go stale: the player's ped is replaced while a save loads. Ask the game for a handle again rather than \
keeping one.
- Code that never yields is stopped after 200 ms, and the game stutters meanwhile: `await wait(ms)` in loops. Code \
that is waiting cannot be stopped short of `reload_scripts`.
- This server never starts or closes the game and sends it no input. When the game is not running, say so to the \
person.";

const RUN_SCRIPT: &str = "\
Run JavaScript in the running game and get its value, with the log lines written while it ran. `source` is the body \
of an async function (`const ped = natives.playerPedId(); return natives.getEntityCoords(ped, true);`) or a single \
expression (`natives.getClockHours()`). It sees `natives` (every command as a function, see `search_natives`), \
`wait(ms)` (a promise; `await wait(0)` yields to the next frame), `setTimeout`, `setInterval` and `setTick` with \
their `clear` functions and `console` (written to the log). It runs in an engine of its own, apart from the \
loaded scripts, and calls what a script exports with `(await import(\"script:<name>\")).<function>(...)`. \
This changes the person's game: ask before anything that moves, spawns, deletes or saves.";

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchNatives {
  #[schemars(description = "Words of the command's name, all of which it must contain: `entity coords`, `GET_PED`")]
  query: Option<String>,
  #[schemars(description = "Only commands of this namespace of the catalog: `ENTITY`, `PED`, `VEHICLE`")]
  namespace: Option<String>,
  #[schemars(description = "How many commands to show: 20 unless given, 100 at most")]
  limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DescribeNative {
  #[schemars(description = "The catalog's name (`GET_ENTITY_COORDS`) or the name in a script (`getEntityCoords`)")]
  name: Option<String>,
  #[schemars(description = "The command's 64-bit hash in hex (`0x6C660BB25792A0F9`), when the name is not known")]
  hash: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct RunScript {
  #[schemars(description = "The code: the body of an async function, or a single expression")]
  source: String,
  #[schemars(description = "How long to wait for the code to finish, in milliseconds: 10000 unless given")]
  timeout_ms: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ReadLog {
  #[schemars(description = "Show the lines after this line number. Without it, the latest lines are shown")]
  after: Option<u64>,
  #[schemars(description = "How many lines to show: 100 unless given, 1000 at most")]
  limit: Option<usize>,
}

#[derive(Clone)]
pub struct Server {
  game: Arc<Game>,
}

impl Server {
  pub fn new(game: Game) -> Self {
    Self { game: Arc::new(game) }
  }

  /// A request over the pipe blocks for as long as the game takes, a script's whole run included.
  async fn in_game(
    &self,
    ask: impl FnOnce(&Game) -> Result<String, String> + Send + 'static,
  ) -> Result<String, String> {
    let game = self.game.clone();
    tokio::task::spawn_blocking(move || ask(&game))
      .await
      .map_err(|error| format!("The request to the game did not finish: {error}."))?
  }
}

#[tool_router]
impl Server {
  #[tool(
    description = "Find native commands of the game by words of their names. Gives each one's name, namespace, \
                   hash, the catalog's confidence in its signature, and how a script calls it. Needs no game.",
    annotations(read_only_hint = true)
  )]
  async fn search_natives(&self, Parameters(asked): Parameters<SearchNatives>) -> Result<String, String> {
    natives::search(
      asked.query.as_deref().unwrap_or_default(),
      asked.namespace.as_deref(),
      asked.limit,
    )
  }

  #[tool(
    description = "One native command in full: how a script calls it, each parameter as the catalog has it, what \
                   it returns, and the catalog's confidence in that signature. Give `name` or `hash`. Needs no game.",
    annotations(read_only_hint = true)
  )]
  async fn describe_native(&self, Parameters(asked): Parameters<DescribeNative>) -> Result<String, String> {
    natives::describe(asked.name.as_deref(), asked.hash.as_deref())
  }

  #[tool(
    description = "Whether the game is running with the scripthook in it and running scripts now, its build, the \
                   last frame ticked, and the scripts loaded.",
    annotations(read_only_hint = true)
  )]
  async fn game_status(&self) -> Result<String, String> {
    self.in_game(Game::status).await
  }

  #[tool(description = RUN_SCRIPT)]
  async fn run_script(&self, Parameters(asked): Parameters<RunScript>) -> Result<String, String> {
    self
      .in_game(move |game| game.run(&asked.source, asked.timeout_ms))
      .await
  }

  #[tool(
    description = "Stop every script and load the game's scripts folder again, as F11 in the game does. Code \
                   started with `run_script` that is still running stops too. Nothing a script did to the game is \
                   undone."
  )]
  async fn reload_scripts(&self) -> Result<String, String> {
    self.in_game(Game::reload).await
  }

  #[tool(
    description = "The scripthook's log: what scripts printed with `console` (source `script`), their errors, and \
                   the scripthook's own lines. Without `after`, the latest lines; with it, the lines that follow.",
    annotations(read_only_hint = true)
  )]
  async fn read_log(&self, Parameters(asked): Parameters<ReadLog>) -> Result<String, String> {
    self.in_game(move |game| game.log(asked.after, asked.limit)).await
  }
}

#[tool_handler]
impl ServerHandler for Server {
  fn get_info(&self) -> ServerConfig {
    ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
      .with_server_info(Implementation::new("vi-mcp", env!("CARGO_PKG_VERSION")))
      .with_instructions(INSTRUCTIONS)
  }
}
