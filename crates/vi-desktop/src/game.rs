use std::time::{Duration, Instant};

use serde::Serialize;
use vi_link::{Client, Costs, Evaluation, LinkError, LogLine, ScriptFolder, Status};

/// A tick older than this means the game is not running scripts now: it is loading or paused.
const TICK_IS_STALE: Duration = Duration::from_secs(2);

/// `Engine::eval` makes the code the body of a function whose first two lines are not the code's
/// (`crates/vi-js/src/eval.rs`): QuickJS reports a position in `<input>` two lines below where the person wrote it.
const LINES_BEFORE_CODE: u32 = 2;
const CODE_FILE: &str = "<input>:";

pub struct Game {
  client: Client,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GameState {
  /// Nothing serves the pipe: the game is not running, or the scripthook is not in it.
  Absent,
  Present {
    version: String,
    build: Option<String>,
    /// `None` until the game has run a script.
    frame: Option<i32>,
    /// Whether the game ran a script within the last seconds.
    ticking: bool,
    scripts: Vec<String>,
    /// The first of the folders the scripts are taken from: the one the app edits.
    scripts_dir: String,
    /// Where the list of the scripts turned off is kept.
    off_dir: String,
    /// Every folder the scripts are taken from, in order; the first is `scripts_dir`.
    folders: Vec<ScriptFolder>,
  },
  Failed {
    reason: String,
  },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
  Returned,
  Threw,
  /// The code does not compile.
  Rejected,
  /// Not finished in the time given: it goes on in the game.
  Running,
  /// A reload stopped it, or the person did.
  Stopped,
  /// Not started: the game is not running scripts now, or is not there.
  NotTicking,
  NoGame,
  Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Run {
  pub outcome: Outcome,
  /// For a run still going on, the number `result` asks for what it comes to by.
  pub run: Option<u32>,
  /// The value, the error with its stack, or why it was not run.
  pub text: String,
  /// The line of the code the error is on, counted from one, where it has one.
  pub line: Option<u32>,
  pub ms: u64,
}

/// Code run on request that is not over: its code has not finished, or a timer of it is still to come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Lasting {
  /// The number it is stopped by.
  pub id: u32,
  /// What it was run as: the snippet's file, when this app ran it.
  pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Log {
  pub lines: Vec<LogLine>,
  pub lost: bool,
  pub last: u64,
}

impl Game {
  pub fn new(pipe: &str) -> Self {
    Self {
      client: Client::new(pipe),
    }
  }

  pub fn state(&self) -> GameState {
    match self.client.status() {
      Ok(status) => present(status),
      Err(LinkError::NoServer) => GameState::Absent,
      Err(error) => GameState::Failed {
        reason: error.to_string(),
      },
    }
  }

  /// Runs `source` in the game. `name` is what the run is called while it lasts: the snippet's file.
  pub fn run(&self, source: &str, name: Option<&str>, timeout: Duration) -> Run {
    let started = Instant::now();
    let mut run = described(self.client.eval(source, name, timeout));
    run.ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    run
  }

  /// What the run numbered `run` came to, which `run` told as still running: `Running` while it still is. Its `ms`
  /// is none: the time is counted where it was started.
  pub fn result(&self, run: u32) -> Run {
    described(self.client.result(run))
  }

  /// The scripts that loaded.
  pub fn reload(&self) -> Result<Vec<String>, LinkError> {
    self.client.reload()
  }

  /// Loads one script again, or for the first time. The scripts loaded after it.
  pub fn reload_script(&self, name: &str) -> Result<Vec<String>, LinkError> {
    self.client.reload_script(name)
  }

  /// Takes one script out. The scripts loaded after it.
  pub fn unload(&self, name: &str) -> Result<Vec<String>, LinkError> {
    self.client.unload(name)
  }

  /// What the scripts cost since the tick `after` of the measuring `series`, and `detail` in particular. Asking
  /// keeps the game measuring.
  pub fn costs(&self, series: u64, after: u64, detail: Option<&str>) -> Result<Costs, LinkError> {
    self.client.costs(series, after, detail)
  }

  pub fn runs(&self) -> Result<Vec<Lasting>, LinkError> {
    let runs = self.client.runs()?.into_iter();
    Ok(
      runs
        .map(|run| Lasting {
          id: run.id,
          name: run.name,
        })
        .collect(),
    )
  }

  /// Stops the code run on request under the number `run`. Whether there was such a run, not over yet.
  pub fn stop(&self, run: u32) -> Result<bool, LinkError> {
    self.client.stop(run)
  }

  pub fn log(&self, after: u64) -> Result<Log, LinkError> {
    let output = self.client.output(after)?;
    Ok(Log {
      lines: output.lines,
      lost: output.lost,
      last: output.last,
    })
  }
}

fn present(status: Status) -> GameState {
  let stale = u64::try_from(TICK_IS_STALE.as_millis()).unwrap_or(u64::MAX);
  let off_dir = status.turned_off_dir().to_owned();
  let folders = status.script_folders();
  GameState::Present {
    version: status.version,
    build: status.build,
    frame: status.tick.map(|tick| tick.frame),
    ticking: status.tick.is_some_and(|tick| tick.ago_ms < stale),
    off_dir,
    folders,
    scripts: status.scripts,
    scripts_dir: status.scripts_dir,
  }
}

/// An error as the engine reports it, with the frames of the code given in the code's own lines and the engine's
/// own frames left out. Also the line of the first of them.
pub fn in_the_codes_own_lines(error: &str) -> (String, Option<u32>) {
  let mut first = None;
  let mut lines = Vec::new();
  for line in error.lines() {
    let is_frame = line.trim_start().starts_with("at ");
    if !is_frame {
      lines.push(line.to_owned());
      continue;
    }
    let Some((before, position)) = line.split_once(CODE_FILE) else {
      continue;
    };
    let position = position.trim_end_matches(')');
    let mut parts = position.splitn(2, ':');
    let reported = parts.next().and_then(|line| line.parse::<u32>().ok());
    let Some(own) = reported
      .and_then(|line| line.checked_sub(LINES_BEFORE_CODE))
      .filter(|&line| line > 0)
    else {
      continue;
    };
    first.get_or_insert(own);
    lines.push(format!("{}line {own}", before.trim_end_matches('(')));
  }
  (lines.join("\n").trim_end().to_owned(), first)
}

fn described(evaluation: Result<Evaluation, LinkError>) -> Run {
  let (outcome, text, line, run) = match evaluation {
    Ok(Evaluation::Returned { value }) => (Outcome::Returned, value, None, None),
    Ok(Evaluation::Threw { error }) => {
      let (text, line) = in_the_codes_own_lines(&error);
      (Outcome::Threw, text, line, None)
    }
    Ok(Evaluation::Rejected { reason }) => {
      let (text, line) = in_the_codes_own_lines(&reason);
      (Outcome::Rejected, text, line, None)
    }
    Ok(Evaluation::Running { run }) => (Outcome::Running, String::new(), None, run),
    Ok(Evaluation::Stopped) => (Outcome::Stopped, String::new(), None, None),
    Err(LinkError::NoServer) => (Outcome::NoGame, LinkError::NoServer.to_string(), None, None),
    Err(LinkError::NotTicking) => (Outcome::NotTicking, LinkError::NotTicking.to_string(), None, None),
    Err(error) => (Outcome::Failed, error.to_string(), None, None),
  };
  Run {
    outcome,
    run,
    text,
    line,
    ms: 0,
  }
}
