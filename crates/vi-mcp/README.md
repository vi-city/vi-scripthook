# vi-mcp

An MCP server through which an agent (Claude Code, or any MCP client) looks up the game's commands, runs scripts in
the running game and reads what they logged. It turns "try this command and see what it returns" from a restart of
the game into one tool call.

```text
agent  <- stdio, MCP ->  vi-mcp.exe  <- \\.\pipe\vi-scripthook ->  vi_scripthook.dll in the game
```

`vi-mcp.exe` is a small program the MCP client starts and talks to over stdin and stdout. It is not inside the game:
for anything that needs the game it is a client of the scripthook's pipe (`crates/vi-link`). It never starts the
game, closes it or sends it input.

## Using it

Build it once, and again after the native catalog or the scripthook's link changes:

```text
cargo build --release -p vi-mcp
```

`.mcp.json` at the repository's root names `target/release/vi-mcp.exe`, so Claude Code started in this repository
offers the server. Another client is given the same path as a stdio server, with no arguments.
`cargo xtask deploy` leaves the exe alone: it is not part of what goes into larp's folder.

## Tools

Without the game, from the signatures `vi-natives` carries as data:

| Tool              | Takes                              | Gives                                                           |
| ----------------- | ---------------------------------- | --------------------------------------------------------------- |
| `search_natives`  | `query?`, `namespace?`, `limit?`   | The commands whose catalog name contains every word of the query: name, namespace, hash, the catalog's confidence, and the call in a script. |
| `describe_native` | `name` or `hash`                   | One command in full: the call in a script, each parameter as the catalog has it, what it returns. |

With the game, over the link:

| Tool              | Takes                              | Gives                                                           |
| ----------------- | ---------------------------------- | --------------------------------------------------------------- |
| `game_status`     |                                    | Whether the game is there and running scripts, the build, the last frame ticked, the scripts loaded. |
| `run_script`      | `source`, `timeout_ms?`            | The value or the thrown error, and the log lines written while it ran. |
| `reload_scripts`  |                                    | The scripts that loaded.                                        |
| `read_log`        | `after?`, `limit?`                 | The latest log lines, or those after a line number, and the number to ask from next. |

`run_script` takes the body of an async function, or one expression, and runs it beside the loaded scripts
(`crates/vi-js/README.md` says what it sees). Code still running when `timeout_ms` has passed goes on in the game;
its result then goes to the log.

A tool that fails says why in a sentence: the game is not running or the scripthook is not loaded in it, the game is
not running scripts now, the code does not compile, the code threw.

There are no tools for the files of `scripts\` (an agent in this repository has file tools, and `reload_scripts`
covers the rest), no read-only mode, no resources or prompts, and no remote transport.

## What an agent is told

The server's instructions and the tools' descriptions (`src/tools.rs`) say:

- The code runs in the person's game and changes it: ask before anything that moves, spawns, deletes or saves.
- A command called with the wrong values can crash the game. The catalog's signatures are leads, and its confidence
  in each is in what the natives tools return.
- Handles go stale (the player's ped is replaced while a save loads): ask for them again.
- Code that never yields is stopped after the tick's budget, and code that is waiting cannot be stopped short of a
  reload.

## How it works

| Module    | What it holds                                                                                     |
| --------- | ------------------------------------------------------------------------------------------------- |
| `main`    | The server on stdio (`rmcp`, on a `tokio` runtime of one thread). It logs to stderr only: stdout carries the protocol. |
| `tools`   | The six tools, each a thin call, and what an agent is told.                                       |
| `natives` | Search and description over `vi_natives::NATIVES`, with the script's side of a command from `vi_js::declare`. |
| `game`    | The link's client: answers as text, failures as sentences.                                        |

A request over the pipe blocks for as long as the game takes, so each runs on `tokio`'s blocking threads.

## Tests

```text
cargo test -p vi-mcp --test natives <filter>
cargo test -p vi-mcp --test game <filter>
cargo test -p vi-mcp --test server <filter>
```

`natives` runs the lookups as they are. `game` runs the game tools against a stand-in for the scripthook: a `vi-link`
server on a pipe of the test's own. `server` starts the built exe and talks MCP to it over its stdin and stdout.
What needs the running game is checked there by the person: an agent session that reads the player's position
through `run_script`.
