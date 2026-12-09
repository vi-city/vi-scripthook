# Agent Instructions

vi-scripthook is a script hook for GTA VI, written in Rust: a DLL inside the process that runs the game. It finds the
game's native commands, runs code on the game's script thread, and will load script plugins. The game is the Xbox
Series build, run on Windows by larp, whose network commands are stubbed out: the scripthook is for story mode.

- The repository holds no game files. The tools look for them two folders above the workspace, and each takes a flag
  to look elsewhere: `game_scarlett_master.exe` (the executable) and `Larp/` (larp's folder).
- What the commands are is vi-decompiler's to say, a repository checked out beside this one
  (`../vi-decompiler`): `native-prototypes.json`, what every command takes and returns, `native-names.tsv`, how
  sure each name is, `native-aliases.tsv`, the other names a command is known by (the one a GTA V native has, or
  one an earlier version of the scripthook gave it), `native-subtypes.tsv`, which types are another type with
  more known of it (a ped is an entity), and `native-tasks.tsv`, what the task of each async command is of.
- A fact about the game that the code relies on is noted beside that code, in a line or two (rules 14 and 17).
- The wrappers of `crates/vi-natives` are generated from those prototypes and checked in
  (`crates/vi-natives/src/generated/`). Never edit them: change the prototypes or the generator, and run
  `cargo xtask natives`.
- Scripts are JavaScript files in `scripts\` beside `vi_scripthook.dll` (`Larp\mods\scripts\*.js`), run by QuickJS
  on the game's script threads; F11 in the game's window reloads them. `crates/vi-js/README.md` says what a script
  sees and how the engine works, and is kept true to the code; `examples/` has scripts to copy there.
- The toolchain is Rust 1.94.0 (`rust-toolchain.toml`). Nightly is used for rustfmt only.
- RmlUi and FreeType are git submodules (`crates/vi-rml/vendor/`), compiled from source by that crate's `build.rs`:
  a clone needs `git submodule update --init`. Nothing in them is edited here.

Workspace layout. A crate appears with the work that fills it; no empty placeholder crates.

- `crates/vi-core` (`vi-core`): what needs no operating system — reading PE images (`pe`), the scan that finds every
  native handler and the hash it answers to (`natives`), the builds the scripthook is checked against (`builds`), and
  the call of a handler with the values that cross it (`call`), byte patterns with wildcards (`pattern`), a place
  of the game told by the code at it or the code that refers to it, with where the game keeps its script programs
  and what makes objects of its VM (`places`), the
  places in the script VM found by their code: the function a script's calls of the VM's own methods go through,
  the frame counter, and the code that shows how a script thread's TLS is laid out and read (`vm`), and the file of a script program of the scripthook's own, whose thread calls the
  scripthook once a frame (`program`). It works on byte slices and function pointers, so the same code runs on the executable file and on the
  image in the game's process.
- `crates/vi-process` (`vi-process`): the process the scripthook runs in, from inside — its memory regions, and a
  read of them that fails where one of its own would fault (`memory`), code placed near other code (`code`),
  its loaded modules (`module`), the keys and mouse buttons held while its window is in front (`input`), what its
  window is sent of the keyboard and the mouse, an event at a time (`listen`), and the programs it starts, which
  Windows ends when it ends (`child`). Windows only. Nothing of the game.
- `crates/vi-loader` (`vi-loader`): the way into the process. A proxy for a system DLL `larp.exe` loads (`xinput1_4`
  by default, `winmm` with `VI_PROXY_DLL`): `build.rs` turns every export of the system's copy into a forwarder, and
  the DLL loads `mods\vi_scripthook.dll`. It does nothing else.
- `crates/vi-natives-gen` (`vi-natives-gen`): turns vi-decompiler's native prototypes into Rust source — reads the
  prototypes and the tables of names and aliases (`prototypes`), knows how many cells and bytes each type of
  theirs takes (`layout`, a table copied from vi-decompiler into `types.tsv`), decides how each value is passed
  (`kind`), which types are passed for which (`family`), what each async command's task is of (`tasks`), names things (`names`) and writes one `unsafe fn` per command (`emit`), named `_0x…` where only the
  hash is known. A type its table does not have stops the generation: the table is then brought up to date. So
  does an alias that is another command's name or alias. No game, no operating system.
- `crates/vi-natives` (`vi-natives`): the generated wrappers, all in `commands::`, each alias of a command as a
  deprecated function that calls it, with what they need at run time:
  the VM string (`text`), the invoker a host sets (`invoker`), the token an async command takes and the source
  it is of, which a host makes (`cancellation`), the task such a command returns as a host holds it and the index
  that names the task's type (`tasks`), and a type for every type of the prototypes that is
  only carried from one command to another (`types::Ped`, `types::InventoryId`, made by the macro of `handles`); a
  type that extends another turns into it (`Subtype`), and a parameter of the wider type takes either. The
  wrappers are the files of `generated/`, one per first letter of the names, written by `cargo xtask natives`, whose
  `mod.rs` also lists every command's signature as data (`signature`), with what an async command's task is of
  and how its result is read.
- `crates/vi-js` (`vi-js`): the script engine — QuickJS (the `rquickjs` crate) with `console`, `wait(ms)` and the
  timers (`timers`), `AbortController` and `AbortSignal` (`abort`), vectors and quaternions to reckon with (`math`), the report of a promise rejected with nothing to take it (`rejections`), `keys` and `mouse`, a frame of what the host tells for each tick (`keys`), and `natives`, every
  wrapped command
  as a function (`bridge`), which passes script values as cells by the signatures `vi-natives` carries as data
  (`marshal`); an async command takes an `AbortSignal` for its token (`token`) and is there in two forms, one that
  gives a promise of its task's result and one that gives the task (`tasks`). Each script runs in an engine of its own (`realm`): a
  `.js` file of the scripts folder, or a folder with a `main.js` that imports the files of its folder (`modules`);
  `scripts` loads them, in the order their imports of each other (`script:<name>`) ask for, and calls between scripts
  copy what crosses (`exchange`); the scripts come from one folder or several, the first to have a name keeping it
  (`folders`); a script named in `.turned-off` is not loaded (`turned_off`); each script keeps text of its own
  from one run of the game to the next (`storage`: `localStorage`, a table for each script in one redb database). It also runs code on
  request and gives its value back as text (`eval`), says how a command looks to a script, in TypeScript's
  notation (`declare`), measures what each script costs while that is asked for (`meter`), counts the bytes each
  engine holds (`heap`), and hands what a
  script asks of its documents (`ui`: RML and RCSS shown in the game's picture) to the host. It knows nothing of
  Windows or the process, and its tests run scripts against a stand-in for the game.
- `crates/vi-link` (`vi-link`): the link between the scripthook in the game and the programs that drive it — the
  requests and answers (`message`: status, eval, runs, stop, reload, output, costs) and the named pipe
  `\\.\pipe\vi-scripthook` they cross as one line of JSON each way per connection (`pipe`: `Server`, `Client`). The
  pipe is open to its owner's programs on this machine only. Windows only. No game, no engine: its tests run a real
  pipe inside the test process.
- `crates/vi-rml` (`vi-rml`): documents of RML and RCSS (RmlUi's HTML and CSS) drawn into a program's picture —
  RmlUi with its documents, drawing into memory or a window (`ui`), laid over the frames its own process presents
  by a hook on DXGI's `Present` (`in_frame`), or shown in a click-through window over another program's
  (`overlay`, with `window`). Its C++ half is `cpp/`: the DirectX 11 surface RmlUi's own renderer draws on
  (`surface`), the textures two devices share and the Direct3D 12 that lays a frame over a back buffer
  (`frames`), and the plain C functions Rust calls (`vi_rml`, declared again in `ffi`). Windows only. Nothing
  of the game or of the scripts. `crates/vi-rml/README.md` is kept true to the code.
- `crates/vi-scripthook` (`vi-scripthook`, the DLL `vi_scripthook.dll`): the scripthook itself — finds the game's
  image among the loaded modules (`image`), scans its natives, gives `vi-natives` its invoker over the handlers it found
  (`handlers`), puts a script program of its own into the game (`host`) and starts a script thread of its own on
  it (`own`), which calls the scripthook once a frame: that call is the tick, in which the scripts of `vi-js` run
  and are reloaded on a key (`tick`), each tick told of the keyboard and the mouse (`controls`). The thread is
  started from a call made inside a thread of the game's pool, found by a MinHook hook on the function the VM's
  calls of its own methods go through (`pool`). It reads the game's script threads and which types their programs
  can name (`context`), holds objects of the game's VM so that its collector leaves them, and makes the sources of
  cancellation tokens (`managed`), gives the wrappers those sources and finds the one a command was given the
  token of (`sources`), holds the managed tasks the scripts' async commands return, each with the source of its
  token, for the scripts to ask after (`tasks`), names the types of those tasks for its own script and checks an
  index a script gives for one (`task_types`),
  draws the
  scripts' documents into the frames the game presents (`ui`, with `vi-rml`), and logs
  through `tracing` to `vi_scripthook.log` beside itself and to memory (`logging`). Its settings (the folders of scripts, the reload key, a script's budget, the log, the MCP
  server) are in `vi_scripthook_conf.toml` beside it, written with the defaults when there is none (`config`); the
  folders of scripts are read from it again at every reload, the rest at the start. It serves the
  link (`link`): the pipe's threads answer `status` and `output` themselves and queue the rest as jobs, which the tick
  takes without waiting. It starts the MCP server found beside it (`mcp`) at the port its settings name, unless they
  turn it off, as a process that ends with the game.
- `crates/vi-mcp` (`vi-mcp`, the program `vi-mcp.exe`): an MCP server through which an agent looks up the game's
  commands (`natives`), and runs scripts in the running game and reads its log as a client of the link (`game`). The
  tools and what an agent is told are in `tools`. It is a process of its own, not inside the game: the scripthook
  starts it with the game to serve HTTP on this machine alone (`http`), where `.mcp.json` at the root finds it, and
  an MCP client may start it itself to serve on stdio. `crates/vi-mcp/README.md` is kept true to the code.
- `crates/vi-desktop` (`vi-desktop`, the program `vi-desktop.exe`): a desktop app that writes snippets and runs them
  in the running game — a Tauri window whose Rust half holds everything that is not drawing: the game through the
  link (`game`), the folders of snippets and scripts with every file in them (`snippets`), the search of their text
  (`search`), what the scripts cost, kept and worked out for
  the window (`resources`), what the window asks for (`desk`), the declaration file the editor completes from
  (`typings`), and the commands the window calls (`app`). Its front end is `ui/` (TypeScript, Vite, the Monaco
  editor), built into the exe; it draws what the commands return and decides nothing. `crates/vi-desktop/README.md`
  says how to build and run it, and is kept true to the code.
- `xtask`: the project's tasks, run as `cargo xtask <command>`:
  - `scan` runs the native scan on the executable file, checks it against the native prototypes (every hash and
    where its handler is), and reports where the tick would hook the script VM;
  - `natives` regenerates the wrappers of `vi-natives` from the native prototypes and formats them;
  - `selftest` loads the loader and the scripthook into its own process beside the mapped game image, without starting
    the game, and checks what they report in the log and over the link, and that the MCP server they start answers.
    It serves a pipe and a port of its own (`vi-scripthook-selftest`, 46830), named in the settings it installs, so
    a desktop app or an agent open meanwhile is not taken in by it; it is run with the game closed;
  - `deploy` builds and installs into larp's folder (`bin\<proxy>.dll`, `mods\vi_scripthook.dll`,
    `mods\vi-mcp.exe`);
  - `dist` builds the package players install, the desktop app and its front end included, into
    `target\dist\vi-scripthook-<version>.zip`, from a target folder of its own (`target\dist\build`). Its read-me is
    `xtask/src/dist_readme.txt`. `.github/workflows/release.yml` runs it on a tag `v*` and publishes the zip as the
    tag's release;
  - `status`, `run <file.js>` (or `run --eval <code>`), `reload` and `log` talk to the scripthook in the running
    game over the link.

Skills live in `.claude/skills/` (`rust-code-quality`). Agents without a skill loader read
`.claude/skills/<name>/SKILL.md` directly and ignore its YAML frontmatter.

Hard requirements:

0. The scripthook runs on Windows x64, inside larp's process, and nowhere else. Code that needs Windows sits in crates
   that say so (`#![cfg(windows)]`); `vi-core` stays free of the operating system, so its tests and `xtask scan` need
   only the files.
1. Before writing or reviewing Rust code, read `.claude/skills/rust-code-quality/SKILL.md` and follow it.
2. Rust source files stay under 600 lines. At 600+, split by responsibility first; never create a 600+ line file.
   The generated wrappers (`crates/vi-natives/src/generated/`) are exempt.
3. Functions stay small: clippy's `too_many_lines` (80) and `cognitive_complexity` (25) are warnings, and warnings
   fail the check.
4. Never go outside the requested scope. Report unrelated issues or tempting improvements instead of doing them.
5. No stubs that pretend to work: no `todo!`/`unimplemented!`, silent no-ops, hardcoded fake results, or success
   shown for work that did not happen. What is not implemented is visibly unavailable or an explicit error.
6. Errors are typed and propagated. No `unwrap()` in production code; `expect("why this cannot fail")` only for true
   invariants. Never discard a `Result` with `let _ =` or `.ok()` unless a comment says why that is correct.
7. No speculative code: no trait with a single implementation unless it is a real boundary, no generic parameters or
   config knobs "for later", no dead or commented-out code.
8. `unsafe` is denied workspace-wide. It is allowed only where the work cannot be done without it — FFI, the game's
   memory, calls into the game, link-level items — in a module that says `#![allow(unsafe_code)]`, explains why at
   the top, keeps each `unsafe` block minimal and precedes it with a `// SAFETY:` comment. List each such module here:
   `crates/vi-core/src/call.rs` (a handler is called through a pointer); `crates/vi-process/src/memory.rs`
   (`VirtualQuery`, `ReadProcessMemory`, and slices of memory no Rust code owns), `code.rs` (`VirtualAlloc` and
   memory made code),
   `module.rs` (the Windows loader), `input.rs` (the
   keyboard and the mouse), `listen.rs` (a hook on the messages of the process's window, and raw input) and
   `child.rs` (the job object that ends a started program);
   `crates/vi-loader/src/entry.rs` (`DllMain`, and the `.drectve` section with the export forwarders);
   `crates/vi-natives/src/generated/` (the generated wrappers), `invoker.rs` (the host's function pointer)
   `entity_reference.rs` (calls the game's entity resolver), `animation_data.rs` (registers the managed input host)
   `emergent_entry.rs` (registers the indexed table scope), `gps_request.rs` (registers the GPS object host) and
   `spatial_record_query.rs` (registers the volume scope);
   `crates/vi-js/src/bridge.rs` (a script's call of a command), `bridge/animation_record.rs` (the game-VM record root class),
   `bridge/animation_command.rs` (the source and command root classes), `bridge/faction_trace.rs` (copies a VM object),
   `bridge/managed_output.rs`, `bridge/outfit_counts.rs` and `bridge/network_entry_group_details.rs` (copy managed output arrays),
   and `heap.rs` (the allocator QuickJS is given);
   `crates/vi-rml/src/ffi.rs` and `ui.rs` (the C++ layer over RmlUi), `window.rs` (Windows' windows) and
   `in_frame.rs` (MinHook's hooks on DXGI, and the detours its callers reach);
   `crates/vi-scripthook/src/entry.rs` (`DllMain`), `animation_command.rs` (allocates and roots engine command objects),
   `animation_component.rs` (resolves an owner and calls the verified animation component writers),
   `animation_record.rs` (builds and holds an engine animation record), `image.rs` (the game image read in place),
   `emergent_entry.rs` (the live table), `scoped_event.rs` and `scoped_event/payload.rs` (the active script's event registry and serializers), `script_table.rs` (the live serializer and its script lock),
   `script_field.rs` (the registered provider, VM handle, and notification dispatch), `gps_request.rs` (the managed GPS object graph),
   `gps_request/recording.rs` (the engine recording and its streaming lock),
   `gps_request/assisted_route.rs` (the assisted route cache lock), `script_lock.rs` (the script lock),
   `spatial_record_query.rs` (the volume pool),
   `handlers.rs` (calls
   of the game's handlers), `managed_text.rs` and `network_group_text.rs` (the text writer hooks), `host.rs` (calls of the game's functions that place a script program, and the write of
   its slot in the game's store), `managed.rs` (calls of the game's functions that make an object of its VM and
   take and give back a handle of one), `native_scope.rs` (the VM's thread-local native depth), `own.rs` (a call of
   the game's function that finds a script thread) and `tick.rs` (MinHook's hook, the detour and the function the
   game calls). Among the tests:
   `crates/vi-core/tests/call.rs`, `crates/vi-natives/tests/wrappers.rs` and the `crates/vi-js/tests/` files
   `scripts.rs`, `costs.rs`, `tasks.rs`, `volume_component.rs`, `vector_reference.rs`, `ped_interaction.rs`,
   `interaction_target.rs`, `fixed_output_records.rs`, `sized_output_buffer.rs`, `native_input_records.rs`,
   `native_dword_records.rs`, `camera_event_records.rs`, `native_embedded_records.rs`, `native_descriptors.rs`,
   `spatial_requests.rs`, `shape_test_entities.rs`, `task_requests.rs`, `keyed_interaction_records.rs`,
   `render_record.rs`, `ability_and_entity_status.rs`, `transport_entry.rs`, `entity_reference.rs`, `gps_request.rs`,
   `scoped_entry_query.rs`, `scoped_options.rs`, `faction_trace.rs`, `combat_context.rs`, `outfit_counts.rs`,
   `gamer_details.rs`, `network_record_details.rs`, `network_entry_group_details.rs`, `animation_data.rs` and
   `emergent_entry.rs` and `spatial_record_query.rs`,
   and the `crates/vi-rml/tests/` files
   `overlay.rs` and `in_frame.rs`, and the `crates/vi-scripthook/tests/` files `support/vm.rs` and `support/game.rs`,
   and `crates/vi-process/tests/code.rs`.
9. Domain types enforce their invariants through constructors; fields are public only on plain records that have none
   (what a file's headers say, the game's own layouts).
10. Locks: `parking_lot::{Mutex, RwLock}` for short synchronous sections. Never `std::sync::Mutex`.
11. Inside the game's process the scripthook is a guest. Code the game calls (a hook's detour, the tick) never lets a
    panic unwind into the game, never waits on a lock another of the game's threads may hold, and reports through
    `tracing`, never to the console. The game's image is read, and written only by a hook. Hooks are MinHook's
    (the `minhook` crate): no hand-written patching of the game's code.
12. Tests live in the `tests/` folder of the crate they cover, not in inline modules. Every `cargo test` carries a
    name filter (`cargo test -p <crate> --test <binary> <filter>`); batch edits and run the affected tests once per
    milestone. `cargo check` and `cargo clippy` are fine at any time.
13. The game is the person's to start and close. Never start it, end its process, send input to the desktop or
    capture the screen. What needs no running game is checked by `cargo xtask selftest`; what does is checked in
    `vi_scripthook.log` after the person has started the game. `cargo xtask deploy` cannot replace the DLLs while the
    game runs: ask.
14. A fact about the game — an address, a layout, a hash, what a command takes — enters the code only once it is
    checked in the executable (in IDA, or by `cargo xtask scan`), and the comment beside it says where it comes from
    and for which build. A prototype's entry is a lead, not a check. The generated wrappers are the one exception:
    they carry the prototypes' signatures as they are, each `unsafe` and labelled with how sure its name is; what
    the generator itself assumes (how a string, a vector or a reference is passed) is checked like any other fact.
    No bytes of the game enter the repository: tests build the code they need.
15. Dependencies go into `[workspace.dependencies]` and are pulled with `workspace = true`. Do not add a crate for
    what a few lines of code can do, and do not write by hand what an established library already does well (inline
    hooks, disassembly, logging): state why a new dependency is needed, or why none fits.
16. Before reporting work as done, run `powershell -File tools/check.ps1` (rustfmt, clippy with warnings denied, the
    600-line limit) and report its result, the tests you ran, and plainly what you did not run. Its format check runs
    `cargo +nightly fmt`, since `rustfmt.toml` uses nightly-only options: install it once with
    `rustup toolchain install nightly --profile minimal --component rustfmt`.
17. Comments are rare. Write one only for what the code cannot say for itself: something unclear or surprising (a
    fact about the game, a constraint that is not obvious), a safety reason (`// SAFETY:`, a `# Safety` section, the
    line that says why a module needs `unsafe`), or a known issue. No doc comment that restates a name or a
    signature, no module essays, no narration of what the code does or of the change being made.

Scratch files: throwaway artifacts (one-off scripts, dumps, captures) go in the git-ignored `.tmp/<topic>/`, never in
OS temp folders or the source tree.

Worktrees: only inside this repository, at `.tmp/worktrees/<agent>-<name>` (`<agent>` is `codex` or `claude`,
`<name>` a short kebab-case task name). Remove one with `git worktree remove` once its work is merged or abandoned.

Commits: only when asked. Conventional messages (`feat(core): …`, `fix(hook): …`, `refactor(…)`, `docs: …`,
`chore: …`), one logical change per commit.
