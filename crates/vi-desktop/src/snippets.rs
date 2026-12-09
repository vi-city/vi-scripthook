use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
};

const LONGEST_NAME: usize = 100;
/// A file larger than this is not opened as text, whatever it holds.
const LARGEST_TEXT: u64 = 2 << 20;
const LONGEST_PATH: usize = 240;
/// What Windows does not take in a file name, with the separators of a path among them.
const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Below this, a folder is not looked into: a tree that deep is no script's.
const DEEPEST: usize = 8;

/// One folder of files, and of folders of them: the snippets, or the game's scripts with whatever else they are
/// made of (documents, style sheets, fonts). A file is named by its path from the folder, with `/`:
/// `racing/track/layout.js`.
pub struct Snippets {
  dir: PathBuf,
}

/// What a file holds, as the editor can take it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
  Text(String),
  /// Not text the editor shows (a font, a picture, or text too long for it): how many bytes it is.
  Bytes(u64),
}

#[derive(Debug)]
pub enum SnippetError {
  /// Not a name a file may have, and why.
  Name(&'static str),
  Exists(String),
  /// The file is none the editor shows as text.
  NotText(String),
  Io(io::Error),
}

impl fmt::Display for SnippetError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      SnippetError::Name(problem) => write!(f, "the name {problem}"),
      SnippetError::Exists(name) => write!(f, "there is a {name} already"),
      SnippetError::NotText(name) => write!(f, "{name} is not a text file"),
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

  /// The files of the folder and of the folders in it, in name order: all but those a dot hides. The folder is made
  /// if it is not there.
  pub fn list(&self) -> Result<Vec<String>, SnippetError> {
    Ok(self.tree()?.0)
  }

  /// The files, as `list` gives them, and every folder, empty ones too, by its path with `/`: `racing/track`.
  pub fn tree(&self) -> Result<(Vec<String>, Vec<String>), SnippetError> {
    fs::create_dir_all(&self.dir)?;
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    collect(&self.dir, "", 0, &mut files, &mut folders)?;
    files.sort_by_key(|name| name.to_lowercase());
    folders.sort_by_key(|name| name.to_lowercase());
    Ok((files, folders))
  }

  /// An empty folder, with the folders above it.
  pub fn create_folder(&self, folder: &str) -> Result<(), SnippetError> {
    let path = self.folder_path(folder)?;
    if path.exists() {
      return Err(SnippetError::Exists(folder.to_owned()));
    }
    Ok(fs::create_dir_all(path)?)
  }

  pub fn rename_folder(&self, from: &str, to: &str) -> Result<(), SnippetError> {
    let (from, to_path) = (self.folder_path(from)?, self.folder_path(to)?);
    let same_folder = from.to_string_lossy().to_lowercase() == to_path.to_string_lossy().to_lowercase();
    if to_path.exists() && !same_folder {
      return Err(SnippetError::Exists(to.to_owned()));
    }
    make_folder_of(&to_path)?;
    Ok(fs::rename(from, to_path)?)
  }

  /// Deletes the folder and everything in it. How many files went with it.
  pub fn delete_folder(&self, folder: &str) -> Result<usize, SnippetError> {
    let path = self.folder_path(folder)?;
    let files = self.files_in(folder)?;
    fs::remove_dir_all(path)?;
    Ok(files)
  }

  /// How many files the folder holds, at any depth.
  pub fn files_in(&self, folder: &str) -> Result<usize, SnippetError> {
    let prefix = format!("{folder}/");
    Ok(self.list()?.iter().filter(|name| name.starts_with(&prefix)).count())
  }

  pub fn has(&self, name: &str) -> Result<bool, SnippetError> {
    Ok(self.path(name)?.exists())
  }

  /// The file's text; an error for one that is not text.
  pub fn read(&self, name: &str) -> Result<String, SnippetError> {
    match self.content(name)? {
      Content::Text(text) => Ok(text),
      Content::Bytes(_) => Err(SnippetError::NotText(name.to_owned())),
    }
  }

  pub fn content(&self, name: &str) -> Result<Content, SnippetError> {
    let path = self.path(name)?;
    let bytes = fs::metadata(&path)?.len();
    if bytes > LARGEST_TEXT {
      return Ok(Content::Bytes(bytes));
    }
    Ok(String::from_utf8(fs::read(path)?).map_or(Content::Bytes(bytes), Content::Text))
  }

  /// Where the file is on the disk.
  pub fn place_of(&self, name: &str) -> Result<PathBuf, SnippetError> {
    self.path(name)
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
    Ok(fs::rename(&from, to_path)?)
  }

  /// Deletes the file. The folder it was in stays, empty or not.
  pub fn delete(&self, name: &str) -> Result<(), SnippetError> {
    Ok(fs::remove_file(self.path(name)?)?)
  }

  fn path(&self, name: &str) -> Result<PathBuf, SnippetError> {
    let mut path = self.dir.clone();
    for part in checked_path(name)?.split('/') {
      path.push(part);
    }
    Ok(path)
  }

  fn folder_path(&self, folder: &str) -> Result<PathBuf, SnippetError> {
    if folder.is_empty() || folder.len() > LONGEST_PATH {
      return Err(SnippetError::Name("is no folder's"));
    }
    let mut path = self.dir.clone();
    for part in folder.split('/') {
      checked_folder(part)?;
      path.push(part);
    }
    Ok(path)
  }
}

fn make_folder_of(path: &Path) -> io::Result<()> {
  path.parent().map_or(Ok(()), fs::create_dir_all)
}

fn collect(
  dir: &Path,
  prefix: &str,
  depth: usize,
  files: &mut Vec<String>,
  folders: &mut Vec<String>,
) -> io::Result<()> {
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    let name = entry.file_name().to_string_lossy().into_owned();
    let kind = entry.file_type()?;
    if kind.is_dir() && depth < DEEPEST && checked_folder(&name).is_ok() {
      folders.push(format!("{prefix}{name}"));
      collect(&entry.path(), &format!("{prefix}{name}/"), depth + 1, files, folders)?;
    } else if kind.is_file() && checked(&name).is_ok() {
      files.push(format!("{prefix}{name}"));
    }
  }
  Ok(())
}

/// A name is a path inside the folder: folders, then a file, by `/`, none of them leading out.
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
  if name.is_empty() || name.trim() != name || name.starts_with('.') || name.ends_with('.') || name.contains("..") {
    return Err(SnippetError::Name(
      "must be more than an ending, without spaces or dots around it or two dots in a row",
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
