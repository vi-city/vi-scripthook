//! The snippets: files of code run on request, kept in a folder beside the game's scripts folder, as the desktop app
//! keeps them. Named by their paths in it with `/`: `heal.js`, `tests/water.js`.

use std::{
  fs, io,
  path::{Component, Path, PathBuf},
};

use crate::game::{Game, sentence};

impl Game {
  /// Every snippet, and how many runs of each still go on in the game.
  pub fn snippets(&self) -> Result<String, String> {
    let dir = self.snippets_dir()?;
    let mut names = Vec::new();
    files(&dir, "", &mut names).map_err(|error| unreadable(&dir, &error))?;
    if names.is_empty() {
      return Ok(format!("The snippets folder {} has no snippet.", dir.display()));
    }
    names.sort();
    let runs = self.client.runs().map_err(sentence)?;
    let rows: Vec<String> = names
      .iter()
      .map(
        |name| match runs.iter().filter(|run| run.name.as_deref() == Some(name)).count() {
          0 => name.clone(),
          1 => format!("{name}: running in the game"),
          lasting => format!("{name}: {lasting} runs going on in the game"),
        },
      )
      .collect();
    Ok(format!("The snippets of {}:\n{}", dir.display(), rows.join("\n")))
  }

  pub fn read_snippet(&self, name: &str) -> Result<String, String> {
    let path = snippet_path(&self.snippets_dir()?, name)?;
    fs::read_to_string(&path).map_err(|error| match error.kind() {
      io::ErrorKind::NotFound => format!("There is no snippet {name}: `list_snippets` names them."),
      _ => format!("{name} could not be read: {error}."),
    })
  }

  /// Writes the snippet `name`, made if it is not there, and its folders with it.
  pub fn write_snippet(&self, name: &str, source: &str) -> Result<String, String> {
    let path = snippet_path(&self.snippets_dir()?, name)?;
    let made = !path.exists();
    path
      .parent()
      .map_or(Ok(()), fs::create_dir_all)
      .and_then(|()| fs::write(&path, source))
      .map_err(|error| format!("{name} was not written: {error}."))?;
    Ok(if made {
      format!("{name} is made. `run_snippet` runs it.")
    } else {
      format!("{name} is written over. `run_snippet` runs it.")
    })
  }

  /// Runs the snippet `name` as it is on disk, as `run_script` runs code.
  pub fn run_snippet(&self, name: &str, timeout_ms: Option<u64>) -> Result<String, String> {
    let source = self.read_snippet(name)?;
    self.run_named(&source, Some(name), timeout_ms)
  }

  /// Stops every run of the snippet `name` that goes on in the game.
  pub fn stop_snippet(&self, name: &str) -> Result<String, String> {
    let runs = self.client.runs().map_err(sentence)?;
    let mut stopped = 0;
    for run in runs.iter().filter(|run| run.name.as_deref() == Some(name)) {
      if self.client.stop(run.id).map_err(sentence)? {
        stopped += 1;
      }
    }
    Ok(match stopped {
      0 => format!("No run of {name} goes on in the game: nothing to stop."),
      1 => format!("The run of {name} is stopped: its waits and timers are gone."),
      many => format!("{many} runs of {name} are stopped: their waits and timers are gone."),
    })
  }

  fn snippets_dir(&self) -> Result<PathBuf, String> {
    let status = self.client.status().map_err(sentence)?;
    vi_link::snippets_dir(Path::new(&status.scripts_dir)).ok_or_else(|| {
      format!(
        "The scripts folder {} has no folder above it to keep snippets in.",
        status.scripts_dir
      )
    })
  }
}

/// Where the snippet `name` is, if it is a name a snippet can have: a path in the folder, with no way out of it,
/// that ends in `.js`.
fn snippet_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
  let relative = Path::new(name);
  let inside = relative.components().all(|part| matches!(part, Component::Normal(_)));
  if name.is_empty() || !inside || !name.ends_with(".js") {
    return Err(format!(
      "{name} is no snippet's name: it is a path in the snippets folder with `/`, ending in .js, as `tests/water.js`."
    ));
  }
  Ok(dir.join(relative))
}

/// The `.js` files of `dir`, at any depth, by their paths with `/` after `prefix`. A folder not there has none.
fn files(dir: &Path, prefix: &str, found: &mut Vec<String>) -> io::Result<()> {
  let items = match fs::read_dir(dir) {
    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
    items => items?,
  };
  for item in items {
    let item = item?;
    let name = format!("{prefix}{}", item.file_name().to_string_lossy());
    if item.file_type()?.is_dir() {
      files(&item.path(), &format!("{name}/"), found)?;
    } else if name.ends_with(".js") {
      found.push(name);
    }
  }
  Ok(())
}

fn unreadable(dir: &Path, error: &io::Error) -> String {
  format!("The snippets folder {} could not be read: {error}.", dir.display())
}
