//! Telling the window when the files of its two folders change on disk, by something other than the app: another
//! editor, the game's own package, a copy in the explorer.

use std::{
  path::{Path, PathBuf},
  time::Duration,
};

use notify_debouncer_full::{
  DebounceEventResult, Debouncer, RecommendedCache, new_debouncer,
  notify::{self, RecommendedWatcher, RecursiveMode},
};
use serde::Serialize;

use crate::desk::Place;

/// How long a burst of changes is gathered into one: an editor writes a file in several steps.
const GATHER: Duration = Duration::from_millis(250);

/// What changed in one folder: the paths in it, with `/`, of files and folders alike.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
  pub place: Place,
  pub names: Vec<String>,
}

/// Watches the folders it was started with for as long as it is kept.
pub struct Watch {
  dirs: Vec<(Place, PathBuf)>,
  _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

impl Watch {
  /// Calls `changed` once for each folder a burst of changes touched. Each of `dirs` must exist.
  pub fn start(dirs: Vec<(Place, PathBuf)>, changed: impl Fn(Changed) + Send + 'static) -> notify::Result<Self> {
    let roots = dirs.clone();
    let mut debouncer = new_debouncer(GATHER, None, move |result: DebounceEventResult| {
      // An error of the watcher leaves the window as it was: the next change is told as usual.
      let Ok(events) = result else { return };
      let paths: Vec<&Path> = events
        .iter()
        .flat_map(|event| event.paths.iter().map(PathBuf::as_path))
        .collect();
      for (place, root) in &roots {
        let mut names: Vec<String> = paths.iter().filter_map(|path| name_in(root, path)).collect();
        names.sort();
        names.dedup();
        if !names.is_empty() {
          changed(Changed { place: *place, names });
        }
      }
    })?;
    for (_, dir) in &dirs {
      debouncer.watch(dir, RecursiveMode::Recursive)?;
    }
    Ok(Self {
      dirs,
      _debouncer: debouncer,
    })
  }

  /// The folders it watches, to tell whether it has to start again for others.
  pub fn dirs(&self) -> &[(Place, PathBuf)] {
    &self.dirs
  }
}

/// `path` as a path in `root` with `/`, if it is in it and is not `root` itself.
fn name_in(root: &Path, path: &Path) -> Option<String> {
  let inside = path.strip_prefix(root).ok()?;
  let parts: Vec<&str> = inside.iter().map(|part| part.to_str()).collect::<Option<_>>()?;
  (!parts.is_empty()).then(|| parts.join("/"))
}
