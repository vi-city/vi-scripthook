---
name: rust-code-quality
description: How to write, split and self-review Rust code in the vi-scripthook workspace so it stays small, honest and readable — file and function size limits, module splitting, error handling, where unsafe may live, crate boundaries, and the slop patterns to remove before handing work back. Use this skill before writing or editing any `.rs` file in this repo (new feature, bug fix, refactor, test), before reviewing someone else's Rust change, and whenever a file is approaching 600 lines or a function is getting long. Trigger it even for "small" changes — most bloat arrives one small change at a time.
---

# Rust code quality in vi-scripthook

The goal is code a reviewer can read once and trust. Size limits are the mechanical part;
the rest is about not writing code that looks busy but says nothing. `AGENTS.md` holds the
hard rules; this skill is how to meet them.

## Before writing

1. **Read the neighbourhood.** Open the module you are changing and its siblings. Match the
   existing naming, error type, constructor style and comment density. A second way of doing
   the same thing is a defect even if it compiles.
2. **Check sizes.** `wc -l` the files you will touch. At 600+ lines, split first (see below)
   and land the split as its own step before adding behavior.
3. **Decide where the code belongs.**
   - Anything that works on bytes, numbers or function pointers alone — parsing an image,
     recognising a pattern in code, laying out a call — goes in `vi-core`, where it runs on
     the executable file and is tested without a process to inspect.
   - A question about the process that knows nothing of the game — memory regions,
     modules — goes in `vi-process`.
   - What knows the game *and* runs inside it — finding its image, the tick, calling its
     commands — goes in `vi-scripthook`.
   - How a kind of value is passed to a command goes in `vi-natives-gen` (and its run-time
     half in `vi-natives`), never in a hand-written wrapper for one command.
   - What a script sees (a global, how a value crosses into a command) goes in `vi-js`,
     where it is tested by running scripts against a stand-in for the game.
   - `vi-loader` gets nothing new: it forwards and loads.
   - If code in `vi-scripthook` needs an `if` that could be decided from bytes alone, the
     rule belongs in `vi-core`, and the scripthook asks for the answer.
4. **Find the smallest change that fully solves the task.** Not the smallest diff at any
   cost — the smallest *complete* one. Missing error paths are not "smaller".

## While writing

### Shape

- One concept per module; a type and its `impl` blocks live together.
- Prefer a struct with methods over a loose bag of free functions that pass the same
  arguments around.
- Functions do one thing and fit on a screen (clippy `too_many_lines` = 80). If you need a
  comment to separate "phases" inside a function, those phases are functions.
- Early returns over nested `if`/`match` pyramids.
- Enums for closed sets of states, not strings or booleans that can contradict each other.
  Two `bool` fields that cannot both be true are an enum.

### Types and construction

- Newtypes for values that can be swapped by accident (`EntityRef`), instead of bare
  integers.
- Constructors validate invariants and return `Result` when input can be wrong. Fields stay
  private unless the type is a plain data record with no invariants: what a file's headers
  say, or a layout that is the game's own.
- An address inside the game is an RVA until the moment it is used; the base is added in
  one place.

### Unsafe

- `unsafe` lives only in the modules `AGENTS.md` lists, each opening with
  `#![allow(unsafe_code)]` and a sentence on why it cannot do without.
- Keep the unsafe part of a module thin: a safe function with a clear contract around each
  FFI call, and the logic in safe code that calls it. What can be decided from bytes alone
  moves out to a module with no `unsafe` (as the native scan in `vi-core`, beside the
  scripthook's `image` that reads the bytes).
- An `unsafe fn` says in its `# Safety` section what the caller must guarantee. Every
  `unsafe` block has a `// SAFETY:` comment that says why that guarantee holds *here*, not
  what the call does.
- A new module with `unsafe` is added to the list in `AGENTS.md` in the same change.

### Errors

- Each module that can fail has its own error enum with actionable variants. Callers
  match on variants, not on message text.
- Add context where it is lost (which command, which address), not at every layer.
- No `unwrap()` in production. `expect` only for invariants, and the message says why the
  invariant holds.
- Never hide failure: no `let _ = fallible()`, no `.ok()` / `.unwrap_or_default()` that turns
  an error into a plausible-looking value, unless a comment explains why that is correct.

### Comments

Comments are rare (`AGENTS.md`, rule 17). Before writing one, ask whether a better name
or a smaller function would say it; if so, do that instead.

- Write a comment for something unclear or surprising: a fact about the game with where it
  was checked and for which build, a constraint the code depends on but cannot show, a
  quirk of a tool.
- Write the safety comments: `// SAFETY:` before each `unsafe` block, a `# Safety` section
  on each `unsafe fn`, one line at the top of a module saying why it needs `unsafe`.
- Write down a known issue where it bites.
- Nothing else. No doc comment that restates a name, a type or a signature. No module
  essay. No comment that narrates the next line or describes the change you just made. No
  banner comments, no commented-out code, no `TODO` without a follow-up the user agreed to.

## Splitting a file

When a file approaches 600 lines, split by meaning, not by line count:

1. List the types and the responsibilities in the file.
2. Move each cohesive group (a type plus its impls, a family of related helpers, a
   sub-feature) into its own module. Turn `foo.rs` into `foo/mod.rs` + `foo/<part>.rs`
   when needed; `mod.rs` keeps re-exports and glue only.
3. Keep the public API unchanged in the split step so the diff is a pure move.
4. Do not create `utils.rs`, `helpers.rs` or `misc.rs` dumping grounds; name modules after
   what they contain.

## Slop to remove before handing back

Read your own diff as a reviewer and delete any of these:

- Wrapper functions that only forward their arguments.
- Traits, generics, builders or config options with a single use and no boundary reason.
- Defensive checks for states the types already rule out.
- Duplicate logic that already exists elsewhere in the workspace — reuse it. The same for
  what an established library already does (hooks are MinHook's): use the library.
- Placeholder behavior: fake data, `Ok(())` for unimplemented paths, a result reported
  before the work that produces it.
- Debug leftovers: `dbg!`, `println!`, temporary logs, unused imports, `#[allow(...)]` added
  to silence a warning instead of fixing it.
- Comments that narrate the code or describe the change you just made.
- Changes outside the requested scope — report them instead.

## Tests

- Tests go in `crates/<crate>/tests/`, grouped by feature (`tests/natives.rs`), and
  exercise behavior through the public API.
- Test the rule, not the implementation: inputs and observable outputs, including the error
  paths the task touched.
- Tests build the machine code they need, byte by byte, with a comment giving the
  instructions (bytes are unclear on their own). No bytes of the game are copied in.
- Run only the affected tests, by name: `cargo test -p vi-core --test natives
  scan_finds`.
- What only happens inside the game is verified there, in `vi_scripthook.log`, after the
  person has started it (`AGENTS.md`, rule 13). `cargo xtask selftest` covers the rest.

## Finish

Run `powershell -File tools/check.ps1` (formatting, clippy with warnings denied, file-size
limit). In the report, list what you ran, what passed, and what you did not run.
