# vi-scripthook

A script hook for GTA VI: JavaScript scripts that call the game's native commands, a desktop app to write and run
them, and an MCP server through which an AI agent can look up commands and run code in the game.

> **Beta.** It runs on one build of the game, the Xbox Series build 1.0.2.1 as [larp](https://github.com/larpcity/larp)
> runs it on Windows, in story mode. The names and signatures of the commands were worked out from the game's code and
> its scripts, and are leads, not promises: a command called with values it does not expect can crash the game.

## What it is

- **The scripthook** (`vi_scripthook.dll`), which gets into the game through `xinput1_4.dll`: a stand-in for the
  system's input DLL, put in larp's `bin` folder, that passes every call on to the real one and loads the
  scripthook. It finds the game's native commands, runs the scripts of `Larp\mods\scripts` on a script thread of
  its own among the game's, and reloads them when F11 is pressed.
- **Scripts** are `.js` files of that folder, or folders with a `main.js` in them. Each runs in an engine of its own
  (QuickJS), calls the game as `natives.getEntityCoords(ped, true)`, waits with `await wait(ms)`, and calls what
  another script exports with `import { lap } from "script:racing"`. A script can be turned off, and stays off.
- **The desktop app** (`vi-desktop.exe`) edits the scripts and the snippets (code run once, on request) with the
  game's commands completed and checked as you type, runs them in the running game, and shows what they print and
  what each costs a frame.
- **The MCP server** (`vi-mcp.exe`), started with the game at `http://127.0.0.1:46829/mcp`, gives an MCP client such
  as Claude Code tools to look up commands, run code, read the log, and turn scripts and snippets on, off and over.

## Install

1. Download the zip of the latest release from [Releases](https://github.com/vi-city/vi-scripthook/releases).
2. Close the game, and copy the zip's `Larp` folder over your larp folder (the one with `bin\larp.exe`). It adds
   three files and changes none of larp's: `Larp\bin\xinput1_4.dll` (loads the scripthook), `Larp\mods\vi_scripthook.dll`
   and `Larp\mods\vi-mcp.exe`. If `Larp\bin\xinput1_4.dll` is there already, it is another mod's: do not overwrite it.
3. Start the game as usual. The scripthook writes what it does to `Larp\mods\vi_scripthook.log`.

To remove it, delete those three files. The zip's `README.txt` says the same, with the examples and the desktop app.

The scripthook's settings are in `Larp\mods\vi_scripthook_conf.toml`, which it writes with the defaults the first time
the game starts: the folders the scripts are taken from (a cloned repository of scripts is a folder as it is), the
reload key, how long a script may run in a frame, the log, and whether the MCP server starts and on which port.

The DLL that loads the scripthook takes the place of a system DLL, which is how mods get into a game, and none of
the files is signed: an antivirus may flag them. They are built from this repository by its release workflow.

The scripthook and the desktop app must come from one release; the app says so when they do not.

## A first script

`Larp\mods\scripts\hello.js`:

```js
const ped = natives.getLocalPlayerPed();
setInterval(() => {
  const at = natives.getEntityCoords(ped, true);
  console.log(`at ${at.x.toFixed(1)}, ${at.y.toFixed(1)}, ${at.z.toFixed(1)}`);
}, 1000);
```

Press F11 in the game, and the log (or the desktop app's console) shows where the player is, once a second. The
zip's `examples` folder has two more, and `vi-scripthook.d.ts` makes another editor complete the commands.

[`crates/vi-js/README.md`](crates/vi-js/README.md) says everything a script sees.

## Build from source

Windows, with Rust 1.94.0 (`rust-toolchain.toml` picks it), nightly rustfmt, the Visual Studio C++ build tools, and
Node with pnpm for the desktop app's front end. RmlUi and FreeType are submodules: clone with `--recursive`, or run
`git submodule update --init`. The game's files are not in the repository; the tools look for them two folders
above it.

```powershell
cargo xtask deploy
```

builds the scripthook and its loader and copies them into larp's folder, with the game closed.

```powershell
cargo xtask dist
```

builds everything, the desktop app with it, and packs the release zip into `target\dist`.

```powershell
powershell -File tools/check.ps1
```

checks formatting, lints, the front end's types and the size of every file. `AGENTS.md` has the rules the code is
written by and what each crate does.

## The crates

| Crate | What it does |
| --- | --- |
| `vi-core` | Reads the executable: finds every native handler, the script VM's dispatch and frame counter. No OS. |
| `vi-process` | The process the scripthook runs in: memory, modules, keys, child programs. |
| `vi-loader` | The proxy DLL larp loads, which loads the scripthook. |
| `vi-natives-gen`, `vi-natives` | The native prototypes of vi-decompiler turned into Rust wrappers, and what they need at run time. |
| `vi-js` | The script engine: QuickJS realms, timers, imports between scripts, what each costs. |
| `vi-link` | The named pipe between the scripthook and the programs that drive it. |
| `vi-rml` | The scripts' documents: RmlUi, drawn into the game's own frames. [README](crates/vi-rml/README.md) |
| `vi-scripthook` | The DLL in the game: the tick, the commands, the link. |
| `vi-mcp` | The MCP server. [README](crates/vi-mcp/README.md) |
| `vi-desktop` | The desktop app (Tauri). [README](crates/vi-desktop/README.md) |
| `xtask` | Builds, deploys, packs and checks. |

## License

MIT: see [LICENSE](LICENSE). The game, its files and its names belong to their owners; none of them is in this
repository.
