//! Everything the window asks for, with no window in it: the game through the link, and the folders on disk.

use std::{fmt, path::PathBuf, time::Duration};

use parking_lot::Mutex;
use serde::Serialize;
use vi_link::LinkError;

pub use crate::places::{Place, PlaceInfo};
use crate::{
  game::{Game, GameState, Lasting, Log, Run},
  places::Places,
  resources::{History, Monitor},
  search::{Finder, Match, NotAPattern, Query},
  snippets::{Content, SnippetError, Snippets},
};

pub struct Desk {
  game: Game,
  settings_file: PathBuf,
  places: Mutex<Places>,
  costs: Mutex<History>,
}

/// A search tells this many matches, and says when there were more.
const MOST_FOUND: usize = 500;

/// What a search found, file by file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Found {
  pub files: Vec<FoundIn>,
  /// Whether there are more matches than are told here.
  pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundIn {
  pub place: Place,
  /// The file, by its path in the place with `/`.
  pub name: String,
  pub matches: Vec<Match>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folder {
  /// `None` until the game has been seen once: the folder is found through it.
  pub dir: Option<String>,
  /// The files, by their paths with `/`.
  pub names: Vec<String>,
  /// Every folder, empty ones too, by its path with `/`.
  pub folders: Vec<String>,
  /// The scripts turned off: not loaded until turned on. Empty for the snippets.
  pub off: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "installed", rename_all = "snake_case")]
pub enum Installed {
  /// The scripts folder has a file of that name, and it was not to be replaced.
  Exists,
  Done {
    /// Whether the script is among those the reload loaded.
    loaded: bool,
    scripts: Vec<String>,
  },
}

#[derive(Debug)]
pub enum DeskError {
  /// The game has not been seen yet, so where the folder is is not known.
  NoFolder(Place),
  Snippet(SnippetError),
  Link(LinkError),
  Pattern(NotAPattern),
}

impl fmt::Display for DeskError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      DeskError::NoFolder(Place::Snippets) => {
        f.write_str("the snippets folder is found once the game has been running")
      }
      DeskError::NoFolder(Place::Scripts) => f.write_str("the scripts folder is found once the game has been running"),
      DeskError::NoFolder(Place::More(_)) => {
        f.write_str("the scripthook no longer takes scripts from this folder: its settings have changed")
      }
      DeskError::Snippet(error) => error.fmt(f),
      DeskError::Pattern(error) => error.fmt(f),
      DeskError::Link(error) => error.fmt(f),
    }
  }
}

impl std::error::Error for DeskError {}

impl From<SnippetError> for DeskError {
  fn from(error: SnippetError) -> Self {
    DeskError::Snippet(error)
  }
}

impl Desk {
  /// `settings_file` need not exist.
  pub fn new(pipe: &str, settings_file: PathBuf) -> Self {
    let places = Places::read(&settings_file);
    Self {
      game: Game::new(pipe),
      settings_file,
      places: Mutex::new(places),
      costs: Mutex::new(History::default()),
    }
  }

  pub fn state(&self) -> GameState {
    let state = self.game.state();
    if let GameState::Present { folders, off_dir, .. } = &state {
      self.note_folders(Places::found(folders, off_dir));
    }
    state
  }

  /// `None` while the game is not there.
  pub fn log(&self, after: u64) -> Result<Option<Log>, DeskError> {
    match self.game.log(after) {
      Ok(log) => Ok(Some(log)),
      Err(LinkError::NoServer) => Ok(None),
      Err(error) => Err(DeskError::Link(error)),
    }
  }

  /// What the scripts cost over the last `stretch`, and the script `detail` in particular. With `ask`, the game is
  /// asked for what is new first, which keeps it measuring; without, this is what was last known. `None` while the
  /// game is not there to ask, or not running scripts.
  pub fn monitor(&self, stretch: Duration, detail: Option<&str>, ask: bool) -> Result<Option<Monitor>, DeskError> {
    if ask {
      let (series, after) = self.costs.lock().asked();
      match self.game.costs(series, after, detail) {
        Ok(costs) => self.costs.lock().take(costs, detail),
        Err(LinkError::NoServer | LinkError::NotTicking) => return Ok(None),
        Err(error) => return Err(DeskError::Link(error)),
      }
    }
    Ok(Some(self.costs.lock().view(stretch, detail)))
  }

  /// `name` is what the run is called while it lasts, where the costs are shown: the snippet's file.
  pub fn run(&self, source: &str, name: Option<&str>, timeout: Duration) -> Run {
    self.game.run(source, name, timeout)
  }

  /// What a run `run` told as still running came to; still running while it is.
  pub fn run_result(&self, run: u32) -> Run {
    self.game.result(run)
  }

  /// The code run on request that is not over. None while the game is not there, or not running scripts.
  pub fn runs(&self) -> Result<Vec<Lasting>, DeskError> {
    match self.game.runs() {
      Ok(runs) => Ok(runs),
      Err(LinkError::NoServer | LinkError::NotTicking) => Ok(Vec::new()),
      Err(error) => Err(DeskError::Link(error)),
    }
  }

  /// Stops the code run on request under the number `run`, as `runs` and the costs tell it. Whether there was such a
  /// run, not over yet.
  pub fn stop_run(&self, run: u32) -> Result<bool, DeskError> {
    self.game.stop(run).map_err(DeskError::Link)
  }

  pub fn reload(&self) -> Result<Vec<String>, DeskError> {
    self.game.reload().map_err(DeskError::Link)
  }

  pub fn folder(&self, place: Place) -> Result<Folder, DeskError> {
    let Ok(files) = self.files(place) else {
      return Ok(Folder {
        dir: None,
        names: Vec::new(),
        folders: Vec::new(),
        off: Vec::new(),
      });
    };
    let (names, folders) = files.tree()?;
    let off = if place.of_scripts() {
      vi_js::turned_off::read(&self.off_dir()?).map_err(SnippetError::Io)?
    } else {
      Vec::new()
    };
    Ok(Folder {
      names,
      folders,
      off,
      dir: Some(files.dir().display().to_string()),
    })
  }

  pub fn create_folder(&self, place: Place, folder: &str) -> Result<(), DeskError> {
    Ok(self.files(place)?.create_folder(folder)?)
  }

  pub fn rename_folder(&self, place: Place, from: &str, to: &str) -> Result<(), DeskError> {
    self.files(place)?.rename_folder(from, to)?;
    self.follow_turned_off(place, from, Some(to))
  }

  /// How many files went with the folder.
  pub fn delete_folder(&self, place: Place, folder: &str) -> Result<usize, DeskError> {
    let files = self.files(place)?.delete_folder(folder)?;
    self.follow_turned_off(place, folder, None)?;
    Ok(files)
  }

  /// A script turned off stays so under the name it is renamed to, and is no longer listed once it is no script: a
  /// script is what is at the top of a folder of scripts.
  fn follow_turned_off(&self, place: Place, from: &str, to: Option<&str>) -> Result<(), DeskError> {
    if !place.of_scripts() || from.contains('/') {
      return Ok(());
    }
    let to = to.filter(|to| !to.contains('/'));
    vi_js::turned_off::renamed(&self.off_dir()?, from, to).map_err(SnippetError::Io)?;
    Ok(())
  }

  /// Turns the script `name` off or on: from now on, at every start and reload, until changed. With the game there
  /// it is also unloaded, or loaded, at once: the scripts loaded after it, `None` without the game.
  pub fn turn(&self, name: &str, on: bool) -> Result<Option<Vec<String>>, DeskError> {
    vi_js::turned_off::set(&self.off_dir()?, name, !on).map_err(SnippetError::Io)?;
    let now = if on {
      self.game.reload_script(name)
    } else {
      self.game.unload(name)
    };
    match now {
      Ok(loaded) => Ok(Some(loaded)),
      Err(LinkError::NoServer) => Ok(None),
      Err(error) => Err(DeskError::Link(error)),
    }
  }

  /// Loads the script `name` again from its files; the others go on. The scripts loaded after it.
  pub fn reload_script(&self, name: &str) -> Result<Vec<String>, DeskError> {
    self.game.reload_script(name).map_err(DeskError::Link)
  }

  pub fn read(&self, place: Place, name: &str) -> Result<String, DeskError> {
    Ok(self.files(place)?.read(name)?)
  }

  /// Every match of `query` in the text files of every place, in the places' order: the first `MOST_FOUND` of them.
  pub fn search(&self, query: &Query) -> Result<Found, DeskError> {
    let mut found = Found::default();
    let Some(finder) = Finder::new(query).map_err(DeskError::Pattern)? else {
      return Ok(found);
    };
    let mut left = MOST_FOUND;
    for (place, dir) in self.dirs() {
      let files = Snippets::new(dir);
      for name in files.list()? {
        // A file that is not text, or gone since it was listed, has nothing to find.
        let Ok(Content::Text(text)) = files.content(&name) else {
          continue;
        };
        // One more than may be told, to know whether there are more.
        let mut matches = finder.matches(&text, left + 1);
        found.more = matches.len() > left;
        matches.truncate(left);
        left -= matches.len();
        if !matches.is_empty() {
          found.files.push(FoundIn { place, name, matches });
        }
        if found.more {
          return Ok(found);
        }
      }
    }
    Ok(found)
  }

  /// What the file holds: its text, or how large it is when it is none the editor shows.
  pub fn content(&self, place: Place, name: &str) -> Result<Content, DeskError> {
    Ok(self.files(place)?.content(name)?)
  }

  /// Where the file is on the disk, for Windows to show it in its folder.
  pub fn place_of(&self, place: Place, name: &str) -> Result<PathBuf, DeskError> {
    Ok(self.files(place)?.place_of(name)?)
  }

  pub fn write(&self, place: Place, name: &str, text: &str) -> Result<(), DeskError> {
    Ok(self.files(place)?.write(name, text)?)
  }

  pub fn create(&self, place: Place, name: &str) -> Result<(), DeskError> {
    Ok(self.files(place)?.create(name)?)
  }

  pub fn rename(&self, place: Place, from: &str, to: &str) -> Result<(), DeskError> {
    self.files(place)?.rename(from, to)?;
    self.follow_turned_off(place, from, Some(to))
  }

  pub fn delete(&self, place: Place, name: &str) -> Result<(), DeskError> {
    self.files(place)?.delete(name)?;
    self.follow_turned_off(place, name, None)
  }

  /// Every place, with where it is once that is known: the snippets, and each folder of scripts.
  pub fn places(&self) -> Vec<PlaceInfo> {
    self.places.lock().all()
  }

  /// The folders known so far, each with its place.
  pub fn dirs(&self) -> Vec<(Place, PathBuf)> {
    let known = self.places().into_iter();
    known
      .filter_map(|info| Some((info.place, PathBuf::from(info.dir?))))
      .collect()
  }

  fn files(&self, place: Place) -> Result<Snippets, DeskError> {
    let dir = self.places.lock().dir(place);
    dir.map(Snippets::new).ok_or(DeskError::NoFolder(place))
  }

  /// Copies the snippet into the game's scripts folder and reloads the scripts.
  pub fn install(&self, name: &str, replace: bool) -> Result<Installed, DeskError> {
    let text = self.read(Place::Snippets, name)?;
    let scripts = self.files(Place::Scripts)?;
    if !replace && scripts.has(name)? {
      return Ok(Installed::Exists);
    }
    scripts.write(name, &text)?;
    let loaded = self.reload()?;
    Ok(Installed::Done {
      loaded: loaded.iter().any(|script| script == name),
      scripts: loaded,
    })
  }

  /// Where the list of the scripts turned off is kept, known once the scripts folder is.
  fn off_dir(&self) -> Result<PathBuf, DeskError> {
    self.places.lock().off_dir().ok_or(DeskError::NoFolder(Place::Scripts))
  }

  /// The folders are where the scripthook says.
  fn note_folders(&self, found: Places) {
    let mut places = self.places.lock();
    if *places != found {
      // Not kept if this fails: the folders are then found again the next time the game is seen.
      let _ = found.write(&self.settings_file);
      *places = found;
    }
  }
}
