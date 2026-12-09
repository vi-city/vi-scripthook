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
    /// What to call the run where the runs that last are told: a snippet's file, as a rule.
    #[serde(default)]
    name: Option<String>,
  },
  /// Stops the code run on request under the number `run`, as the costs tell it: its timers go, and nothing of it
  /// runs again.
  Stop {
    run: u32,
  },
  /// The code run on request that is not over: its code has not finished, or a timer of it is still to come.
  Runs,
  /// What the code `Eval` started under the number `run` came to, when its `Eval` stopped waiting first (`Running`).
  /// Answered as `Eval`; once told, it is told no more.
  Result {
    run: u32,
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
  /// What the scripts cost. Asking starts the measuring, which stops a few seconds after it is last asked for. Of
  /// the measuring `series`, only what came after the tick `after` is told again; zeros ask for all there is.
  Costs {
    series: u64,
    after: u64,
    /// The script whose commands are told one by one too.
    detail: Option<String>,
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
  Costs(Costs),
  Stop {
    /// Whether there was such a run, not over yet.
    stopped: bool,
  },
  Runs {
    runs: Vec<Run>,
  },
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
  /// The `PROTOCOL` the scripthook speaks. A scripthook from before there was one says none: 0.
  #[serde(default)]
  pub protocol: u32,
  /// The game's build, once its image is found and is one the scripthook knows.
  pub build: Option<String>,
  /// `None` until the game has run a script.
  pub tick: Option<Tick>,
  pub scripts: Vec<String>,
  /// The first of the folders the scripts are taken from: where new scripts are made, with the snippets beside it.
  pub scripts_dir: String,
  /// Every folder the scripts are taken from, in order. A scripthook from before there were several says none.
  #[serde(default)]
  pub folders: Vec<ScriptFolder>,
  /// Where the list of the scripts turned off is kept. A scripthook from before it says none: it kept the list in
  /// `scripts_dir`.
  #[serde(default)]
  pub off_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptFolder {
  pub dir: String,
  /// The scripts taken from it, by name; all of them without.
  #[serde(default)]
  pub only: Option<Vec<String>>,
}

impl Status {
  /// The folders the scripts are taken from, whichever scripthook answered.
  pub fn script_folders(&self) -> Vec<ScriptFolder> {
    if !self.folders.is_empty() {
      return self.folders.clone();
    }
    vec![ScriptFolder {
      dir: self.scripts_dir.clone(),
      only: None,
    }]
  }

  /// Where the list of the scripts turned off is kept, whichever scripthook answered.
  pub fn turned_off_dir(&self) -> &str {
    if self.off_dir.is_empty() {
      &self.scripts_dir
    } else {
      &self.off_dir
    }
  }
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
  /// Not finished in the time asked for. It goes on in the game; `Result` with `run` tells what it comes to.
  Running {
    #[serde(default)]
    run: Option<u32>,
  },
  /// A reload, or whoever asked for it to stop, ended it before it finished.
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Costs {
  /// Which measuring these are of: another number means it began again, and its ticks are counted from one again.
  pub series: u64,
  /// How long a script may run in one tick before it is stopped.
  pub budget_ms: u64,
  /// How many bytes one engine may hold: past them, what allocates in it throws.
  pub memory_limit: u64,
  /// The bytes the engine of the code run on request holds, which all of `runs` share.
  pub runs_memory: u64,
  /// The number of the first tick of `frames`.
  pub first_tick: u64,
  /// For each tick, the microseconds since the tick before it.
  pub frames: Vec<u32>,
  /// For each tick, the microseconds of every turn in it: those of the scripts and the runs told below, and of
  /// those that are gone.
  pub totals: Vec<u32>,
  pub scripts: Vec<ScriptCost>,
  /// The code run on request that is not over, each run apart.
  pub runs: Vec<ScriptCost>,
}

/// Code run on request that is not over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
  /// The number it is stopped by.
  pub id: u32,
  /// What whoever started it called it.
  pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptCost {
  /// A script's name, or `<run 12>` for code run on request: what `detail` asks about it by.
  pub name: String,
  pub run: Option<Run>,
  /// The number of the first tick of `turns`.
  pub first_tick: u64,
  /// For each tick, the microseconds the script's turn took.
  pub turns: Vec<u32>,
  /// The commands it has called since the measuring began, and the microseconds spent in them.
  pub commands: u64,
  pub command_micros: u64,
  /// The same for each command, the costliest first. Only for the script asked about.
  pub by_command: Vec<CommandCost>,
  pub timers: Timers,
  /// The bytes its engine holds. None for code run on request, which has no engine of its own:
  /// `Costs::runs_memory`.
  pub memory: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCost {
  /// As a script calls it: `getEntityCoords`.
  pub name: String,
  pub calls: u64,
  pub micros: u64,
}

/// What a script is waiting for, by what it asked with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timers {
  pub waits: u32,
  pub timeouts: u32,
  pub intervals: u32,
  pub ticks: u32,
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
