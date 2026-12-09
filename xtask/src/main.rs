#![allow(
  clippy::print_stdout,
  clippy::print_stderr,
  reason = "a command-line tool: the terminal is its output"
)]

mod deploy;
mod dist;
mod install;
mod link;
mod natives;
mod scan;
mod selftest;

use std::{
  path::{Path, PathBuf},
  process::ExitCode,
};

const USAGE: &str = "\
cargo xtask <command>

  scan      Find the native handlers in the game executable and check them
            against vi-decompiler's native prototypes.
              --exe <file>         default: ../../game_scarlett_master.exe
              --prototypes <file>  default: ../vi-decompiler/native-prototypes.json

  natives   Regenerate the wrappers of vi-natives (crates/vi-natives/src/generated)
            from vi-decompiler's native prototypes and its tables of names,
            aliases, subtypes and tasks.
              --prototypes <file>  default: ../vi-decompiler/native-prototypes.json
              --names <file>       default: native-names.tsv beside the prototypes
              --aliases <file>     default: native-aliases.tsv beside the prototypes
              --subtypes <file>    default: native-subtypes.tsv beside the prototypes
              --tasks <file>       default: native-tasks.tsv beside the prototypes

  selftest  Load the loader and the scripthook into this process together
            with the game image, and check what they do. Does not start the
            game.
              --exe <file>       default: ../../game_scarlett_master.exe
              --proxy <name>     xinput1_4 (default) or winmm

  deploy    Build and install into larp's folder: bin/<proxy>.dll,
            mods/vi_scripthook.dll and mods/vi-mcp.exe.
              --larp <folder>    default: ../../Larp
              --proxy <name>     xinput1_4 (default) or winmm

  dist      Build everything a player needs, the desktop app with its front
            end included (pnpm), into target/dist/vi-scripthook-<version>.zip.
            The release workflow runs it on a tag.
              --version <text>   default: the workspace's version
              --proxy <name>     xinput1_4 (default) or winmm

  The rest talk to the scripthook in the running game, over its pipe:

  status    The scripthook's version, the game's build, the last tick and the
            scripts loaded.

  run       Run code in the game beside the scripts and print its value: the
            body of an async function, or a single expression.
              <file.js>          the code, or
              --eval <code>
              --timeout <ms>     default: 10000

  reload    Stop every script and load the scripts folder again, as F11 does.

  log       Print the scripthook's log from memory.
              --after <number>   only the lines after this one
";

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let result = match args.first().map(String::as_str) {
    Some("scan") => scan::run(&Options::new(&args[1..])),
    Some("natives") => natives::run(&Options::new(&args[1..])),
    Some("selftest") => selftest::run(&Options::new(&args[1..])),
    Some("deploy") => deploy::run(&Options::new(&args[1..])),
    Some("dist") => dist::run(&Options::new(&args[1..])),
    Some("status") => link::status(&Options::new(&args[1..])),
    Some("run") => link::run(&Options::new(&args[1..])),
    Some("reload") => link::reload(&Options::new(&args[1..])),
    Some("log") => link::log(&Options::new(&args[1..])),
    _ => {
      eprint!("{USAGE}");
      return ExitCode::from(2);
    }
  };
  match result {
    Ok(()) => ExitCode::SUCCESS,
    Err(message) => {
      eprintln!("error: {message}");
      ExitCode::FAILURE
    }
  }
}

pub struct Options<'a> {
  args: &'a [String],
}

impl<'a> Options<'a> {
  fn new(args: &'a [String]) -> Self {
    Self { args }
  }

  /// The argument a command takes without a name, wherever it stands. Every `--name` is followed by its value.
  pub fn unnamed(&self) -> Option<&'a str> {
    let mut args = self.args.iter();
    while let Some(arg) = args.next() {
      if !arg.starts_with("--") {
        return Some(arg);
      }
      args.next();
    }
    None
  }

  pub fn value(&self, name: &str) -> Option<&'a str> {
    let at = self.args.iter().position(|arg| arg == name)?;
    self.args.get(at + 1).map(String::as_str)
  }

  pub fn path(&self, name: &str, default: &str) -> PathBuf {
    match self.value(name) {
      Some(path) => PathBuf::from(path),
      None => workspace_root().join("../..").join(default),
    }
  }

  /// A file of a repository checked out beside this one.
  pub fn beside_workspace(&self, name: &str, default: &str) -> PathBuf {
    match self.value(name) {
      Some(path) => PathBuf::from(path),
      None => workspace_root().join("..").join(default),
    }
  }
}

pub fn workspace_root() -> &'static Path {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .expect("xtask sits in the workspace root")
}
