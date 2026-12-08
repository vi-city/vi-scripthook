use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
};

const EXTENSION: &str = ".js";
const LONGEST_NAME: usize = 100;
const LONGEST_PATH: usize = 240;
/// What Windows does not take in a file name, with the separators of a path among them.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Below this, a folder is not looked into: a tree that deep is no script's.
const DEEPEST: usize = 8;

/// One folder of `.js` files, and of folders of them: the snippets, or the game's scripts. A file is named by its
/// path from the folder, with `/`: `racing/track/layout.js`.
pub struct Snippets {
  dir: PathBuf,
}

#[derive(Debug)]
pub enum SnippetError {
  /// Not a name a snippet may have, and why.
  Name(&'static str),
  Exists(String),
  Io(io::Error),
}

impl fmt::Display for SnippetError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      SnippetError::Name(problem) => write!(f, "the name {problem}"),
      SnippetError::Exists(name) => write!(f, "there is a {name} already"),
      SnippetError::Io(error) => error.fmt(f),
    }
  }
}

impl std::error::Error for SnippetError {}

impl From<io::Error> for SnippetError {
  fn from(error: io::Error) -> Self {
    SnippetError::Io(error)
  }
}

impl Snippets {
  pub fn new(dir: impl Into<PathBuf>) -> Self {
    Self { dir: dir.into() }
  }

  pub fn dir(&self) -> &Path {
    &self.dir
  }

  /// The `.js` files of the folder and of the folders in it, in name order. The folder is made if it is not there.
  pub fn list(&self) -> Result<Vec<String>, SnippetError> {
    fs::create_dir_all(&self.dir)?;
    let mut names = Vec::new();
    collect(&self.dir, "", 0, &mut names)?;
    names.sort_by_key(|name| name.to_lowercase());
    Ok(names)
  }

  pub fn has(&self, name: &str) -> Result<bool, SnippetError> {
    Ok(self.path(name)?.exists())
  }

  pub fn read(&self, name: &str) -> Result<String, SnippetError> {
    Ok(fs::read_to_string(self.path(name)?)?)
  }

  pub fn write(&self, name: &str, text: &str) -> Result<(), SnippetError> {
    let path = self.path(name)?;
    make_folder_of(&path)?;
    Ok(fs::write(path, text)?)
  }

  /// An empty file under a name nothing has yet, with the folders its name has.
  pub fn create(&self, name: &str) -> Result<(), SnippetError> {
    let path = self.path(name)?;
    make_folder_of(&path)?;
    match fs::OpenOptions::new().write(true).create_new(true).open(path) {
      Ok(_) => Ok(()),
      Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(SnippetError::Exists(name.to_owned())),
      Err(error) => Err(error.into()),
    }
  }

  pub fn rename(&self, from: &str, to: &str) -> Result<(), SnippetError> {
    let (from, to_path) = (self.path(from)?, self.path(to)?);
    // Windows takes two spellings of one name for one file, so a change of case alone is not a clash.
    let same_file = from.to_string_lossy().to_lowercase() == to_path.to_string_lossy().to_lowercase();
    if to_path.exists() && !same_file {
      return Err(SnippetError::Exists(to.to_owned()));
    }
    make_folder_of(&to_path)?;
    fs::rename(&from, to_path)?;
    self.remove_empty_folders_of(&from);
    Ok(())
  }

  /// Deletes the file, and the folders it leaves empty.
  pub fn delete(&self, name: &str) -> Result<(), SnippetError> {
    let path = self.path(name)?;
    fs::remove_file(&path)?;
    self.remove_empty_folders_of(&path);
    Ok(())
  }

  fn path(&self, name: &str) -> Result<PathBuf, SnippetError> {
    let mut path = self.dir.clone();
    for part in checked_path(name)?.split('/') {
      path.push(part);
    }
    Ok(path)
  }

  /// A folder with nothing left in it is not shown, so it is not kept either.
  fn remove_empty_folders_of(&self, path: &Path) {
    let mut folder = path.parent();
    while let Some(dir) = folder.filter(|dir| *dir != self.dir && dir.starts_with(&self.dir)) {
      // A folder that is not empty is not removed, which is all this asks.
      if fs::remove_dir(dir).is_err() {
        break;
      }
      folder = dir.parent();
    }
  }
}

fn make_folder_of(path: &Path) -> io::Result<()> {
  path.parent().map_or(Ok(()), fs::create_dir_all)
}

fn collect(dir: &Path, prefix: &str, depth: usize, names: &mut Vec<String>) -> io::Result<()> {
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    let name = entry.file_name().to_string_lossy().into_owned();
    let kind = entry.file_type()?;
    if kind.is_dir() && depth < DEEPEST && checked_folder(&name).is_ok() {
      collect(&entry.path(), &format!("{prefix}{name}/"), depth + 1, names)?;
    } else if kind.is_file() && checked(&name).is_ok() {
      names.push(format!("{prefix}{name}"));
    }
  }
  Ok(())
}

/// A name is a path inside the folder: folders, then a `.js` file, by `/`, none of them leading out.
fn checked_path(name: &str) -> Result<&str, SnippetError> {
  if name.len() > LONGEST_PATH {
    return Err(SnippetError::Name("is too long"));
  }
  let file = match name.rsplit_once('/') {
    Some((folders, file)) => {
      folders.split('/').try_for_each(checked_folder)?;
      file
    }
    None => name,
  };
  checked(file)?;
  Ok(name)
}

fn checked_folder(name: &str) -> Result<(), SnippetError> {
  if name.is_empty() || name.trim() != name || name.starts_with('.') || name.ends_with('.') {
    return Err(SnippetError::Name(
      "has a folder that is empty, or has spaces or dots around it",
    ));
  }
  if name.len() > LONGEST_NAME
    || name.contains(|character: char| character.is_control() || FORBIDDEN.contains(&character))
  {
    return Err(SnippetError::Name("has a folder name a folder cannot have"));
  }
  Ok(())
}

/// One file's name, with no folder in it.
fn checked(name: &str) -> Result<&str, SnippetError> {
  let stem = name
    .strip_suffix(EXTENSION)
    .ok_or(SnippetError::Name("must end in .js"))?;
  if stem.is_empty() || stem.trim() != stem || stem.ends_with('.') {
    return Err(SnippetError::Name(
      "must be more than an ending, without spaces or dots around it",
    ));
  }
  if name.len() > LONGEST_NAME {
    return Err(SnippetError::Name("is too long"));
  }
  if name.contains(|character: char| character.is_control() || FORBIDDEN.contains(&character)) {
    return Err(SnippetError::Name("has a character a file name cannot have"));
  }
  Ok(name)
}
