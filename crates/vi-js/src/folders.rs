//! Where the scripts are taken from: the folders of a list, in its order. A script is a `.js` file at the top of one,
//! or a folder there with a `main.js`; its name is one among all the folders, so the first folder to have it keeps
//! it.

use std::{
  fs, io,
  path::{Path, PathBuf},
};

use crate::{scripts::MAIN, turned_off};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
  pub dir: PathBuf,
  /// The scripts taken from it, by name (`racing`, `hello.js` or `hello`); all of them without.
  pub only: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
  /// The first is the person's own: where new scripts are made.
  pub folders: Vec<Folder>,
  /// Where the list of the scripts turned off is kept (`turned_off`), for all the folders.
  pub off_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
  pub name: String,
  /// The folder it is in.
  pub dir: PathBuf,
  /// The folder earlier in the list with a script of this name, which is the one that is loaded.
  pub shadowed_by: Option<PathBuf>,
}

/// The scripts of the folders, in the folders' order and by name within each, and the folders that could not be
/// read.
pub struct Listing {
  pub scripts: Vec<Listed>,
  pub unread: Vec<(PathBuf, io::Error)>,
}

impl Folders {
  /// One folder, with the list of its scripts turned off in it.
  pub fn one(dir: &Path) -> Self {
    Self {
      folders: vec![Folder {
        dir: dir.to_owned(),
        only: None,
      }],
      off_dir: dir.to_owned(),
    }
  }

  /// Every script of the folders, turned off or not. One left out by its folder's `only` is not among them.
  pub fn scripts(&self) -> Listing {
    let mut listing = Listing {
      scripts: Vec::new(),
      unread: Vec::new(),
    };
    for folder in &self.folders {
      let names = match script_names(&folder.dir) {
        Ok(names) => names,
        Err(error) => {
          listing.unread.push((folder.dir.clone(), error));
          continue;
        }
      };
      for name in names.into_iter().filter(|name| folder.takes(name)) {
        let shadowed_by = listing
          .scripts
          .iter()
          .find(|listed| listed.name == name && listed.shadowed_by.is_none())
          .map(|listed| listed.dir.clone());
        listing.scripts.push(Listed {
          name,
          dir: folder.dir.clone(),
          shadowed_by,
        });
      }
    }
    listing
  }

  /// The names of the scripts turned off.
  pub fn off(&self) -> io::Result<Vec<String>> {
    turned_off::read(&self.off_dir)
  }
}

impl Folder {
  fn takes(&self, name: &str) -> bool {
    self.only.as_ref().is_none_or(|only| {
      only
        .iter()
        .any(|wanted| wanted == name || name.strip_suffix(".js") == Some(wanted))
    })
  }
}

/// The names of the scripts of `dir`, in name order: each `.js` file, and each folder with a `main.js` in it.
fn script_names(dir: &Path) -> io::Result<Vec<String>> {
  let mut names = Vec::new();
  for item in fs::read_dir(dir)? {
    let item = item?;
    let name = item.file_name().to_string_lossy().into_owned();
    let script = if item.file_type()?.is_dir() {
      item.path().join(MAIN).is_file()
    } else {
      name.ends_with(".js")
    };
    if script {
      names.push(name);
    }
  }
  names.sort();
  Ok(names)
}
