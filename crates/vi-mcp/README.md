# vi-mcp

An MCP server through which an agent (Claude Code, or any MCP client) looks up the game's commands, runs scripts in
the running game and reads what they logged. It turns "try this command and see what it returns" from a restart of
the game into one tool call.

```text
agent  <- HTTP, MCP ->  vi-mcp.exe  <- \\.\pipe\vi-scripthook ->  vi_scripthook.dll in the game
```

`vi-mcp.exe` is a small program of its own, not inside the game: for anything that needs the game it is a client of
the scripthook's pipe (`crates/vi-link`). It never starts the game, closes it or sends it input.

## Using it

`cargo xtask deploy` builds the server and puts it beside the scripthook, as `mods\vi-mcp.exe`. The scripthook
starts it when the game starts, and Windows ends it when the game ends, however that happens. While the game runs
the server is at

```text
http://127.0.0.1:46829/mcp
```

`.mcp.json` at the repository's root names that address, so Claude Code started in this repository offers the
server. To have it in every folder, add it once for the user:

```text
claude mcp add --transport http --scope user vi-mcp http://127.0.0.1:46829/mcp
```

A session started before the game finds no server: connect again from `/mcp` once the game runs. The server logs to
`vi_mcp.log` beside the scripthook's log (`mods\` unless the settings move it); a port another program holds is
said there.

`[mcp]` of the scripthook's settings, `mods\vi_scripthook_conf.toml`, turns the server off (`enabled = false`) or
moves it to another port (`port`); a client then needs the new address.

Only this machine reaches the server, under the names `127.0.0.1` and `localhost`, and a request that names an
`Origin` is refused, so a web page open in a browser here cannot run code in the game. Unlike the pipe, the port is
open to every program and every user of this machine.

**Without the game.** Started with no arguments, `vi-mcp.exe` serves on its stdin and stdout, for a client that
starts it itself (`"command": "target/release/vi-mcp.exe"`, after `cargo build --release -p vi-mcp`). The natives
tools then work with the game closed, and the game tools say that it is.

## Tools

Without the game, from the signatures `vi-natives` carries as data:

| Tool              | Takes                              | Gives                                                           |
| ----------------- | ---------------------------------- | --------------------------------------------------------------- |
| `search_natives`  | `query`, `limit?`                  | The commands whose name, or one of whose aliases (the name a GTA V native has), contains every word of the query: name, aliases, hash, how sure the name is, the call in a script, and what the command does. |
| `describe_native` | `name` or `hash`                   | One command in full: the call in a script, what it does, each parameter as its prototype has it, what it returns. |

With the game, over the link:

| Tool              | Takes                              | Gives                                                           |
| ----------------- | ---------------------------------- | --------------------------------------------------------------- |
| `game_status`     |                                    | Whether the game is there and running scripts, the build, the last frame ticked, the scripts loaded. |
| `run_script`      | `source`, `timeout_ms?`            | The value or the thrown error, and the log lines written while it ran. |
| `reload_scripts`  |                                    | The scripts that loaded.                                        |
| `list_scripts`    |                                    | Each script of the folders the scripthook takes scripts from: loaded, failed to load, turned off, or not loaded because an earlier folder has a script of its name. |
| `turn_script`     | `name`, `on`                       | Turns a script off (stopped now, not loaded until turned on) or on (loaded now), kept in `.turned-off` beside the scripthook's settings, as the desktop app keeps it. |
| `reload_script`   | `name`                             | One script stopped and loaded again from its files; the others go on. |
| `list_snippets`   |                                    | The snippets beside the scripts folder (`mods\snippets\`), and those still running. |
| `read_snippet`    | `name`                             | A snippet's code.                                               |
| `write_snippet`   | `name`, `source`                   | Writes a snippet, made if it is not there.                      |
| `run_snippet`     | `name`, `timeout_ms?`              | As `run_script`, with the snippet's code, and the run named after it. |
| `stop_snippet`    | `name`                             | Every run of the snippet still going on, stopped.               |
| `read_log`        | `after?`, `limit?`                 | The latest log lines, or those after a line number, and the number to ask from next. |

`run_script` takes the body of an async function, or one expression, and runs it beside the loaded scripts
(`crates/vi-js/README.md` says what it sees). Code still running when `timeout_ms` has passed goes on in the game;
its result then goes to the log.

A tool that fails says why in a sentence: the game is not running or the scripthook is not loaded in it, the game is
not running scripts now, the code does not compile, the code threw.

A snippet is named by its path in the snippets folder with `/`, ending in `.js`; a name that leads out of the folder
is refused. There are no tools that write the files of `scripts\` (an agent in this repository has file tools, and
`reload_script` loads what it wrote), no read-only mode, no resources or prompts, and no way in from another machine.

## What an agent is told

The server's instructions and the tools' descriptions (`src/tools.rs`) say:

- The code runs in the person's game and changes it: ask before anything that moves, spawns, deletes or saves.
- A command called with the wrong values can crash the game. The names and signatures are leads, worked out from the
  game's code and its scripts: how sure each name is, is in what the natives tools return.
- Handles go stale (the player's ped is replaced while a save loads): ask for them again.
- Code that never yields is stopped after the tick's budget, and code that is waiting cannot be stopped short of a
  reload.

## How it works

| Module    | What it holds                                                                                     |
| --------- | ------------------------------------------------------------------------------------------------- |
| `main`    | The server on stdio, or with `--http <port>` over HTTP, the link reached at `--pipe <name>` when the scripthook's settings name another pipe (`rmcp`, on a `tokio` runtime of one thread). It logs to stderr only: on stdio, stdout carries the protocol. |
| `http`    | The server at `http://127.0.0.1:<port>/mcp` (`rmcp`'s HTTP transport under `axum`), for this machine alone. |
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
server on a pipe of the test's own. `server` starts the built exe and talks MCP to it, over its stdin and stdout and
over HTTP. That the scripthook starts the server is checked by `cargo xtask selftest`.
What needs the running game is checked there by the person: an agent session that reads the player's position
through `run_script`.
