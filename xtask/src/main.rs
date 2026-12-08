//! Project tasks: `cargo xtask <command>`.

mod deploy;
mod install;
mod scan;
mod selftest;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
cargo xtask <command>

  scan      Find the native handlers in the game executable and check them
            against the native catalog.
              --exe <file>       default: ../../game_scarlett_master.exe
              --catalog <file>   default: ../../natives/natives.json

  selftest  Load the loader and the scripthook into this process together
            with the game image, and check what they do. Does not start the
            game.
              --exe <file>       default: ../../game_scarlett_master.exe
              --proxy <name>     xinput1_4 (default) or winmm

  deploy    Build and install into larp's folder: bin/<proxy>.dll and
            mods/vi_scripthook.dll.
              --larp <folder>    default: ../../Larp
              --proxy <name>     xinput1_4 (default) or winmm
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("scan") => scan::run(&Options::new(&args[1..])),
        Some("selftest") => selftest::run(&Options::new(&args[1..])),
        Some("deploy") => deploy::run(&Options::new(&args[1..])),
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

/// `--name value` pairs after the command.
pub struct Options<'a> {
    args: &'a [String],
}

impl<'a> Options<'a> {
    fn new(args: &'a [String]) -> Self {
        Self { args }
    }

    pub fn value(&self, name: &str) -> Option<&'a str> {
        let at = self.args.iter().position(|arg| arg == name)?;
        self.args.get(at + 1).map(String::as_str)
    }

    /// The path given for `name`, or `default` under the folder that holds
    /// the game files: two levels above the workspace.
    pub fn path(&self, name: &str, default: &str) -> PathBuf {
        match self.value(name) {
            Some(path) => PathBuf::from(path),
            None => workspace_root().join("../..").join(default),
        }
    }
}

pub fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits in the workspace root")
}
