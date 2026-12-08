//! The scripts the person has turned off: not loaded at a start or a reload until turned on again. They are kept in
//! a file of the scripts folder, one name a line, so that the scripthook and the desktop app read the same list.

use std::{fs, io, path::Path};

/// Its name starts with a dot and has no `.js`: no script can be named so, and the engine looks past it.
pub const FILE: &str = ".turned-off";

/// The names of the scripts turned off in the scripts folder `dir`, as the scripts are named: `hello.js`, `racing`.
pub fn read(dir: &Path) -> io::Result<Vec<String>> {
  match fs::read_to_string(dir.join(FILE)) {
    Ok(text) => Ok(
      text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect(),
    ),
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
    Err(error) => Err(error),
  }
}

/// Turns the script `name` of `dir` off, or on again. The file goes when nothing is turned off.
pub fn set(dir: &Path, name: &str, off: bool) -> io::Result<()> {
  let mut names = read(dir)?;
  names.retain(|listed| listed != name);
  if off {
    names.push(name.to_owned());
    names.sort();
  }
  let file = dir.join(FILE);
  if names.is_empty() {
    return match fs::remove_file(file) {
      Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
      _ => Ok(()),
    };
  }
  fs::write(file, names.join("\n") + "\n")
}
