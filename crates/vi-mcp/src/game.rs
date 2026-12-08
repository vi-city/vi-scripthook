//! The running game, through the scripthook's pipe. Every answer is text for an agent to read, and every failure a
//! sentence that says what the person has to do.

use std::{path::Path, time::Duration};

use vi_js::turned_off;
use vi_link::{Client, Evaluation, Level, LinkError, LogLine, Output};

const DEFAULT_TIMEOUT_MS: u64 = 10_000;
const LONGEST_TIMEOUT_MS: u64 = 600_000;
const DEFAULT_LINES: usize = 100;
const MOST_LINES: usize = 1000;
/// With no tick for this long, the game is not running scripts: a frame is 16 to 33 ms.
const STALLED_MS: u64 = 2000;

pub struct Game {
  pub(crate) client: Client,
}

impl Game {
  pub fn new(pipe: impl Into<String>) -> Self {
    Self {
      client: Client::new(pipe),
    }
  }

  pub fn status(&self) -> Result<String, String> {
    let status = self.client.status().map_err(sentence)?;
    let build = status.build.as_deref().unwrap_or("one the scripthook does not know");
    let ticking = match status.tick {
      None => "The game has not run a script yet: it is still starting.".to_owned(),
      Some(tick) if tick.ago_ms > STALLED_MS => format!(
        "The game is not running scripts now (loading, paused or in a menu): the last tick was frame {}, {:.1} s \
         ago.",
        tick.frame,
        tick.ago_ms as f64 / 1000.0
      ),
      Some(tick) => format!(
        "The game is running scripts: the last tick was frame {}, {} ms ago.",
        tick.frame, tick.ago_ms
      ),
    };
    let scripts = if status.scripts.is_empty() {
      "none".to_owned()
    } else {
      status.scripts.join(", ")
    };
    Ok(format!(
      "The scripthook {} is loaded in the game, build {build}.\n{ticking}\nScripts loaded from {}: {scripts}.",
      status.version, status.scripts_dir
    ))
  }

  /// Runs `source` and gives its value with the log lines written meanwhile. `Err` when it threw or did not run.
  pub fn run(&self, source: &str, timeout_ms: Option<u64>) -> Result<String, String> {
    self.run_named(source, None, timeout_ms)
  }

  /// As `run`, the run called `name` while it lasts: what `stop_snippet` finds it by.
  pub(crate) fn run_named(&self, source: &str, name: Option<&str>, timeout_ms: Option<u64>) -> Result<String, String> {
    let timeout_ms = timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS).min(LONGEST_TIMEOUT_MS);
    // No line has this number, so the answer is only where the log ends now.
    let mark = self.client.output(u64::MAX).map_err(sentence)?.last;
    let evaluation = self
      .client
      .eval(source, name, Duration::from_millis(timeout_ms))
      .map_err(sentence)?;
    let logged = match self.client.output(mark) {
      Ok(output) if output.lines.is_empty() => "\n\nNothing was logged while it ran.".to_owned(),
      Ok(output) => format!("\n\nLogged while it ran:\n{}", lines(tail(&output, MOST_LINES))),
      Err(error) => format!("\n\nThe log could not be read: {error}."),
    };
    match evaluation {
      Evaluation::Returned { value } => Ok(format!("Returned:\n{value}{logged}")),
      Evaluation::Threw { error } => Err(format!("Threw:\n{error}{logged}")),
      Evaluation::Rejected { reason } => Err(format!("The code does not compile, so nothing ran: {reason}")),
      Evaluation::Running => {
        let stop = match name {
          Some(name) => format!("`stop_snippet` with {name} stops it"),
          None => "code that is waiting cannot be stopped short of `reload_scripts`".to_owned(),
        };
        Ok(format!(
          "Still running after {timeout_ms} ms. It goes on in the game, and its result will be in the log \
           (`read_log`); {stop}.{logged}"
        ))
      }
      Evaluation::Stopped => Err(format!(
        "It was stopped before it finished: by a reload of the scripts, or from the desktop app.{logged}"
      )),
    }
  }

  pub fn reload(&self) -> Result<String, String> {
    let scripts = self.client.reload().map_err(sentence)?;
    Ok(match scripts.as_slice() {
      [] => {
        "Every script was stopped. The scripts folder has none that loads: the log says why, if it has any.".to_owned()
      }
      scripts => format!(
        "Every script was stopped, and {} loaded again: {}.",
        scripts.len(),
        scripts.join(", ")
      ),
    })
  }

  /// Each script of the game's folder, and whether it is loaded, failed to load, or is turned off.
  pub fn scripts(&self) -> Result<String, String> {
    let status = self.client.status().map_err(sentence)?;
    let dir = Path::new(&status.scripts_dir);
    let (names, off) = folder(dir)?;
    if names.is_empty() {
      return Ok(format!("The scripts folder {} has no script.", status.scripts_dir));
    }
    let rows: Vec<String> = names
      .iter()
      .map(|name| {
        let state = if off.contains(name) {
          "turned off"
        } else if status.scripts.contains(name) {
          "loaded"
        } else {
          "not loaded: it failed, and the log says why"
        };
        format!("{name}: {state}")
      })
      .collect();
    Ok(format!("The scripts of {}:\n{}", status.scripts_dir, rows.join("\n")))
  }

  /// Turns the script `name` off or on: at once in the game, and at every start and reload until changed.
  pub fn turn(&self, name: &str, on: bool) -> Result<String, String> {
    let status = self.client.status().map_err(sentence)?;
    let dir = Path::new(&status.scripts_dir);
    let (names, _) = folder(dir)?;
    if !names.iter().any(|script| script == name) {
      return Err(no_script(name, &names));
    }
    turned_off::set(dir, name, !on)
      .map_err(|error| format!("The list of scripts turned off was not written: {error}."))?;
    if !on {
      self.client.unload(name).map_err(sentence)?;
      return Ok(format!(
        "{name} is turned off: stopped now, and not loaded until it is turned on."
      ));
    }
    let loaded = self.client.reload_script(name).map_err(sentence)?;
    Ok(if loaded.iter().any(|script| script == name) {
      format!("{name} is turned on and loaded.")
    } else {
      format!("{name} is turned on, but it did not load: the log says why (`read_log`).")
    })
  }

  /// Loads the script `name` again from its files; the others go on.
  pub fn reload_script(&self, name: &str) -> Result<String, String> {
    let status = self.client.status().map_err(sentence)?;
    let (names, off) = folder(Path::new(&status.scripts_dir))?;
    if !names.iter().any(|script| script == name) {
      return Err(no_script(name, &names));
    }
    if off.iter().any(|script| script == name) {
      return Err(format!(
        "{name} is turned off, so it is not loaded. Turn it on with `turn_script`."
      ));
    }
    let loaded = self.client.reload_script(name).map_err(sentence)?;
    Ok(if loaded.iter().any(|script| script == name) {
      format!("{name} was stopped and loaded again from its files. The other scripts went on.")
    } else {
      format!("{name} was stopped, but it did not load again: the log says why (`read_log`).")
    })
  }

  /// The lines after `after`, oldest first, or the latest lines when no `after` is given.
  pub fn log(&self, after: Option<u64>, limit: Option<usize>) -> Result<String, String> {
    let limit = limit.unwrap_or(DEFAULT_LINES).clamp(1, MOST_LINES);
    let mut output = self.client.output(after.unwrap_or(0)).map_err(sentence)?;
    let mut note = String::new();
    if after.is_some_and(|after| after > output.last) {
      note = "The game has been started again since that line number was given: these are from its start.\n".to_owned();
      output = self.client.output(0).map_err(sentence)?;
    }
    if output.lost {
      note.push_str("Older lines are no longer in memory; the file vi_scripthook.log has every line.\n");
    }
    let shown = match after {
      Some(_) => &output.lines[..output.lines.len().min(limit)],
      None => tail(&output, limit),
    };
    let Some(newest) = shown.last() else {
      return Ok(format!(
        "{note}No lines after {}. Ask again with after={}.",
        output.last, output.last
      ));
    };
    Ok(format!(
      "{note}{}\nThe log ends at line {}. For what comes next, ask with after={}.",
      lines(shown),
      output.last,
      newest.number
    ))
  }
}

/// The scripts of the folder `dir`, and those of them turned off.
fn folder(dir: &Path) -> Result<(Vec<String>, Vec<String>), String> {
  let unreadable = |error| format!("The scripts folder {} could not be read: {error}.", dir.display());
  Ok((
    vi_js::script_names(dir).map_err(unreadable)?,
    turned_off::read(dir).map_err(unreadable)?,
  ))
}

fn no_script(name: &str, names: &[String]) -> String {
  format!(
    "There is no script {name}. A script is a .js file of the scripts folder, or a folder of it with a main.js, \
     named as the file or the folder: {}.",
    names.join(", ")
  )
}

fn tail(output: &Output, limit: usize) -> &[LogLine] {
  &output.lines[output.lines.len().saturating_sub(limit)..]
}

fn lines(lines: &[LogLine]) -> String {
  let shown: Vec<String> = lines
    .iter()
    .map(|line| {
      let level = match line.level {
        Level::Error => "ERROR",
        Level::Warn => "WARN",
        Level::Info => "INFO",
        Level::Debug => "DEBUG",
        Level::Trace => "TRACE",
      };
      format!("{} {level} {}: {}", line.number, line.source, line.text)
    })
    .collect();
  shown.join("\n")
}

pub(crate) fn sentence(error: LinkError) -> String {
  match error {
    LinkError::NoServer => "The game is not running, or the scripthook is not loaded in it. The person has to start \
                            the game: this server never starts it."
      .to_owned(),
    LinkError::NotTicking => "The game is not running scripts now (it is loading, paused or in a menu), so nothing \
                              was run. Try again once the person is in the world."
      .to_owned(),
    other => format!("{other}."),
  }
}
