use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
};

const EXTENSION: &str = ".js";
const LONGEST_NAME: usize = 100;
/// What Windows does not take in a file name, with the separators of a path among them.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// One folder of `.js` files: the snippets, or the game's scripts.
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

  /// The `.js` files of the folder, in name order. The folder is made if it is not there.
  pub fn list(&self) -> Result<Vec<String>, SnippetError> {
    fs::create_dir_all(&self.dir)?;
    let mut names = Vec::new();
    for entry in fs::read_dir(&self.dir)? {
      let entry = entry?;
      let name = entry.file_name().to_string_lossy().into_owned();
      if entry.file_type()?.is_file() && checked(&name).is_ok() {
        names.push(name);
      }
    }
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
    fs::create_dir_all(&self.dir)?;
    Ok(fs::write(path, text)?)
  }

  /// An empty snippet under a name nothing has yet.
  pub fn create(&self, name: &str) -> Result<(), SnippetError> {
    let path = self.path(name)?;
    fs::create_dir_all(&self.dir)?;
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
    Ok(fs::rename(from, to_path)?)
  }

  pub fn delete(&self, name: &str) -> Result<(), SnippetError> {
    Ok(fs::remove_file(self.path(name)?)?)
  }

  fn path(&self, name: &str) -> Result<PathBuf, SnippetError> {
    Ok(self.dir.join(checked(name)?))
  }
}

/// A name is one file of the folder and nothing else: no path can be made of it.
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
