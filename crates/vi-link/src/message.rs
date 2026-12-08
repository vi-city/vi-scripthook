use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
  Status,
  /// Runs `source` beside the scripts: the body of an async function, or a single expression.
  Eval {
    source: String,
    /// How long to wait for the code to finish, once the game has started it.
    timeout_ms: u64,
  },
  /// Stops every script and loads the scripts folder again.
  Reload,
  /// Loads the script `name` again from its files, or for the first time; the others go on. Answered as `Reload`.
  ReloadScript {
    name: String,
  },
  /// Stops the script `name` and takes it out; the others go on. Answered as `Reload`.
  Unload {
    name: String,
  },
  /// The log lines numbered above `after`.
  Output {
    after: u64,
  },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer {
  Status(Status),
  Eval(Evaluation),
  /// The scripts loaded after it.
  Reload {
    scripts: Vec<String>,
  },
  Output(Output),
  /// The game is not running scripts now (loading, paused), so the request was not started.
  NotTicking,
  /// The request cannot be done, and why.
  Refused {
    reason: String,
  },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
  pub version: String,
  /// The game's build, once its image is found and is one the scripthook knows.
  pub build: Option<String>,
  /// `None` until the game has run a script.
  pub tick: Option<Tick>,
  pub scripts: Vec<String>,
  pub scripts_dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tick {
  pub frame: i32,
  pub ago_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Evaluation {
  /// The value as JSON text; a bigint as `123n`.
  Returned {
    value: String,
  },
  Threw {
    error: String,
  },
  /// The code does not compile.
  Rejected {
    reason: String,
  },
  /// Not finished in the time asked for. It goes on in the game, and its result goes to the log.
  Running,
  /// A reload stopped it before it finished.
  Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
  pub lines: Vec<LogLine>,
  /// Lines above `after` were dropped before they were asked for: the scripthook keeps the latest only.
  pub lost: bool,
  /// The number of the newest line there is; zero when nothing has been logged. Below the `after` of a request, it
  /// tells that the game has been started again since that number was given.
  pub last: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
  /// Counted from one, in the order the lines were written.
  pub number: u64,
  pub level: Level,
  /// Who logged it: `script` for what scripts print, a module of the scripthook otherwise.
  pub source: String,
  pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
  Error,
  Warn,
  Info,
  Debug,
  Trace,
}
