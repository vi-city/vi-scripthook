//! Everything the window asks for, with no window in it: the game through the link, and the folders on disk.

use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
  time::Duration,
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use vi_link::LinkError;

use crate::{
  game::{Game, GameState, Lasting, Log, Run},
  resources::{History, Monitor},
  snippets::{SnippetError, Snippets},
};

pub struct Desk {
  game: Game,
  settings_file: PathBuf,
  places: Mutex<Places>,
  costs: Mutex<History>,
}

/// One of the two folders of `.js` files the app edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
  /// What is run on request, once.
  Snippets,
  /// What the game loads at start and on a reload.
  Scripts,
}

/// Where the two folders are, as the game last said. Kept between runs of the app, so that both can be edited
/// without the game.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Places {
  snippets_dir: Option<PathBuf>,
  scripts_dir: Option<PathBuf>,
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
}

impl fmt::Display for DeskError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      DeskError::NoFolder(Place::Snippets) => {
        f.write_str("the snippets folder is found once the game has been running")
      }
      DeskError::NoFolder(Place::Scripts) => f.write_str("the scripts folder is found once the game has been running"),
      DeskError::Snippet(error) => error.fmt(f),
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
    let places = read_places(&settings_file);
    Self {
      game: Game::new(pipe),
      settings_file,
      places: Mutex::new(places),
      costs: Mutex::new(History::default()),
    }
  }

  pub fn state(&self) -> GameState {
    let state = self.game.state();
    if let GameState::Present { scripts_dir, .. } = &state {
      self.note_scripts_folder(PathBuf::from(scripts_dir));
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
        Ok(costs) => self.costs.lock().take(costs),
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
    let off = match place {
      Place::Scripts => vi_js::turned_off::read(files.dir()).map_err(SnippetError::Io)?,
      Place::Snippets => Vec::new(),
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
  /// script is what is at the top of the scripts folder.
  fn follow_turned_off(&self, place: Place, from: &str, to: Option<&str>) -> Result<(), DeskError> {
    if place != Place::Scripts || from.contains('/') {
      return Ok(());
    }
    let to = to.filter(|to| !to.contains('/'));
    vi_js::turned_off::renamed(self.files(place)?.dir(), from, to).map_err(SnippetError::Io)?;
    Ok(())
  }

  /// Turns the script `name` off or on: from now on, at every start and reload, until changed. With the game there
  /// it is also unloaded, or loaded, at once: the scripts loaded after it, `None` without the game.
  pub fn turn(&self, name: &str, on: bool) -> Result<Option<Vec<String>>, DeskError> {
    let scripts = self.files(Place::Scripts)?;
    vi_js::turned_off::set(scripts.dir(), name, !on).map_err(SnippetError::Io)?;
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

  /// The folders known so far, each with its place.
  pub fn dirs(&self) -> Vec<(Place, PathBuf)> {
    let places = self.places.lock();
    [
      (Place::Snippets, places.snippets_dir.clone()),
      (Place::Scripts, places.scripts_dir.clone()),
    ]
    .into_iter()
    .filter_map(|(place, dir)| Some((place, dir?)))
    .collect()
  }

  fn files(&self, place: Place) -> Result<Snippets, DeskError> {
    let places = self.places.lock();
    let dir = match place {
      Place::Snippets => places.snippets_dir.clone(),
      Place::Scripts => places.scripts_dir.clone(),
    };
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

  /// The scripts folder is where the scripthook says, and the snippets folder beside it.
  fn note_scripts_folder(&self, scripts: PathBuf) {
    let found = Places {
      snippets_dir: vi_link::snippets_dir(&scripts),
      scripts_dir: Some(scripts),
    };
    let mut places = self.places.lock();
    if *places != found {
      // Not kept if this fails: the folders are then found again the next time the game is seen.
      let _ = write_places(&self.settings_file, &found);
      *places = found;
    }
  }
}

fn read_places(file: &Path) -> Places {
  // A missing or broken file is the same as none: the folders are found again from the game.
  fs::read_to_string(file)
    .ok()
    .and_then(|text| serde_json::from_str(&text).ok())
    .unwrap_or_default()
}

fn write_places(file: &Path, places: &Places) -> io::Result<()> {
  if let Some(dir) = file.parent() {
    fs::create_dir_all(dir)?;
  }
  fs::write(file, serde_json::to_string_pretty(places).map_err(io::Error::other)?)
}
