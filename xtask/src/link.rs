use std::{fs, path::Path, time::Duration};

use vi_link::{Client, Evaluation, Level, LogLine, PIPE};

use crate::Options;

const DEFAULT_TIMEOUT_MS: u64 = 10_000;

pub fn status(_options: &Options<'_>) -> Result<(), String> {
  let status = client().status().map_err(|error| error.to_string())?;
  let build = status.build.as_deref().unwrap_or("not known");
  println!("scripthook {}, game build {build}", status.version);
  match status.tick {
    Some(tick) => println!("last tick: frame {}, {} ms ago", tick.frame, tick.ago_ms),
    None => println!("no tick yet: the game has not run a script"),
  }
  let scripts = if status.scripts.is_empty() {
    "none".to_owned()
  } else {
    status.scripts.join(", ")
  };
  println!("scripts of {}: {scripts}", status.scripts_dir);
  Ok(())
}

pub fn run(options: &Options<'_>) -> Result<(), String> {
  let file = options.unnamed();
  let source = match (options.value("--eval"), file) {
    (Some(code), _) => code.to_owned(),
    (None, Some(file)) => fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))?,
    (None, None) => return Err("run: give a script file, or --eval \"<code>\"".to_owned()),
  };
  // What the run is called while it lasts: the file's name.
  let name = file.and_then(|file| Path::new(file).file_name()?.to_str());
  let timeout_ms = match options.value("--timeout") {
    Some(text) => text
      .parse()
      .map_err(|_| format!("--timeout {text}: expected milliseconds"))?,
    None => DEFAULT_TIMEOUT_MS,
  };
  let evaluation = client()
    .eval(&source, name, Duration::from_millis(timeout_ms))
    .map_err(|error| error.to_string())?;
  match evaluation {
    Evaluation::Returned { value } => {
      println!("{value}");
      Ok(())
    }
    Evaluation::Threw { error } => Err(error),
    Evaluation::Rejected { reason } => Err(format!("the code does not compile: {reason}")),
    Evaluation::Running { .. } => Err(format!(
      "still running after {timeout_ms} ms: it goes on in the game, and what it comes to goes to the log"
    )),
    Evaluation::Stopped => Err("it was stopped before it finished".to_owned()),
  }
}

pub fn reload(_options: &Options<'_>) -> Result<(), String> {
  let scripts = client().reload().map_err(|error| error.to_string())?;
  println!("{} scripts loaded: {}", scripts.len(), scripts.join(", "));
  Ok(())
}

pub fn log(options: &Options<'_>) -> Result<(), String> {
  let after = match options.value("--after") {
    Some(text) => text
      .parse()
      .map_err(|_| format!("--after {text}: expected a line number"))?,
    None => 0,
  };
  let output = client().output(after).map_err(|error| error.to_string())?;
  if output.lost {
    println!("(older lines are gone: the scripthook keeps the latest in memory, and all of them in its log file)");
  }
  for line in &output.lines {
    print_line(line);
  }
  Ok(())
}

fn print_line(line: &LogLine) {
  let level = match line.level {
    Level::Error => "ERROR",
    Level::Warn => "WARN",
    Level::Info => "INFO",
    Level::Debug => "DEBUG",
    Level::Trace => "TRACE",
  };
  println!("{:>6} {level:<5} {}: {}", line.number, line.source, line.text);
}

fn client() -> Client {
  Client::new(PIPE)
}
