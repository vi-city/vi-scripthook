//! The folders of `.js` files the app edits, and where they are: the snippets, and every folder the game takes its
//! scripts from.

use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use vi_link::ScriptFolder;

/// One of the folders the app edits. To the window it is a name: `snippets`, `scripts`, `scripts.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Place {
  /// What is run on request, once.
  Snippets,
  /// The first of the folders the game loads its scripts from: the person's own, where new scripts are made.
  Scripts,
  /// A folder of scripts after the first, by its place in the scripthook's list: 1 is the second.
  More(usize),
}

impl Place {
  pub fn of_scripts(self) -> bool {
    self != Self::Snippets
  }
}

impl fmt::Display for Place {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Snippets => f.write_str("snippets"),
      Self::Scripts => f.write_str("scripts"),
      Self::More(at) => write!(f, "scripts.{at}"),
    }
  }
}

impl From<Place> for String {
  fn from(place: Place) -> Self {
    place.to_string()
  }
}

impl TryFrom<String> for Place {
  type Error = String;

  fn try_from(name: String) -> Result<Self, Self::Error> {
    let more = || name.strip_prefix("scripts.")?.parse().ok().filter(|at| *at > 0);
    match name.as_str() {
      "snippets" => Ok(Self::Snippets),
      "scripts" => Ok(Self::Scripts),
      _ => more()
        .map(Self::More)
        .ok_or(format!("{name} is no folder of the app's")),
    }
  }
}

/// A place as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlaceInfo {
  pub place: Place,
  /// `None` until the game has been seen once: the folders are found through it.
  pub dir: Option<String>,
  /// For a folder of scripts, the scripts the game takes from it; all of them without.
  pub only: Option<Vec<String>>,
}

/// Where the folders are, as the game last said. Kept between runs of the app, so that they can be edited without
/// the game.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Places {
  snippets_dir: Option<PathBuf>,
  /// The first folder of scripts.
  scripts_dir: Option<PathBuf>,
  /// Where the list of the scripts turned off is kept. Places kept by an app from before it have none: the list was
  /// in the scripts folder.
  #[serde(default)]
  off_dir: Option<PathBuf>,
  /// The scripts the game takes from the first folder; all of them without.
  #[serde(default)]
  only: Option<Vec<String>>,
  /// The folders of scripts after the first.
  #[serde(default)]
  more: Vec<ScriptFolder>,
}

impl Places {
  /// The folders of scripts the scripthook tells, of which there is one at least, and the snippets beside the
  /// first.
  pub fn found(folders: &[ScriptFolder], off_dir: &str) -> Self {
    let first = folders.first();
    let scripts_dir = first.map(|folder| PathBuf::from(&folder.dir));
    Self {
      snippets_dir: scripts_dir.as_deref().and_then(vi_link::snippets_dir),
      scripts_dir,
      off_dir: Some(PathBuf::from(off_dir)),
      only: first.and_then(|folder| folder.only.clone()),
      more: folders.iter().skip(1).cloned().collect(),
    }
  }

  pub fn dir(&self, place: Place) -> Option<PathBuf> {
    match place {
      Place::Snippets => self.snippets_dir.clone(),
      Place::Scripts => self.scripts_dir.clone(),
      Place::More(at) => {
        let folder = self.more.get(at.checked_sub(1)?)?;
        Some(PathBuf::from(&folder.dir))
      }
    }
  }

  /// Where the list of the scripts turned off is kept, known once the scripts folder is.
  pub fn off_dir(&self) -> Option<PathBuf> {
    self.off_dir.clone().or_else(|| self.scripts_dir.clone())
  }

  /// Every place: the snippets, the first folder of scripts, and the others in their order.
  pub fn all(&self) -> Vec<PlaceInfo> {
    let shown = |dir: &Option<PathBuf>| dir.as_ref().map(|dir| dir.display().to_string());
    let mut all = vec![
      PlaceInfo {
        place: Place::Snippets,
        dir: shown(&self.snippets_dir),
        only: None,
      },
      PlaceInfo {
        place: Place::Scripts,
        dir: shown(&self.scripts_dir),
        only: self.only.clone(),
      },
    ];
    all.extend(self.more.iter().enumerate().map(|(at, folder)| PlaceInfo {
      place: Place::More(at + 1),
      dir: Some(folder.dir.clone()),
      only: folder.only.clone(),
    }));
    all
  }

  pub fn read(file: &Path) -> Self {
    // A missing or broken file is the same as none: the folders are found again from the game.
    fs::read_to_string(file)
      .ok()
      .and_then(|text| serde_json::from_str(&text).ok())
      .unwrap_or_default()
  }

  pub fn write(&self, file: &Path) -> io::Result<()> {
    if let Some(dir) = file.parent() {
      fs::create_dir_all(dir)?;
    }
    fs::write(file, serde_json::to_string_pretty(self).map_err(io::Error::other)?)
  }
}
