use std::{
  fs::{self, File},
  io::{self, Write},
  path::{Path, PathBuf},
  process::Command,
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{Options, install, workspace_root};

const DESKTOP: &str = "vi-desktop.exe";
const FRONT_END: &str = "crates/vi-desktop/ui";
const EXAMPLES: &str = "examples";
/// What a script sees, for an editor other than the desktop app's.
const DECLARATIONS: &str = "vi-scripthook.d.ts";

/// What the person reads first in the package.
const README: &str = include_str!("dist_readme.txt");

pub fn run(options: &Options<'_>) -> Result<(), String> {
  let proxy = install::proxy(options)?;
  let version = options.value("--version").unwrap_or(env!("CARGO_PKG_VERSION"));
  let name = format!("vi-scripthook-{}", version.trim_start_matches('v'));
  let out = workspace_root().join("target").join("dist");
  // A target of its own: the usual one's exes may be running, and a release is built clean.
  let target = out.join("build");

  build_front_end()?;
  let built = install::build_in(proxy, &target)?;
  let desktop = build_desktop(&target)?;

  let stage = out.join(&name);
  if stage.exists() {
    fs::remove_dir_all(&stage).map_err(failed(&stage))?;
  }
  let larp = stage.join("Larp");
  let installed = install::install(&built, &larp, proxy)?;
  copy(&desktop, &stage.join(DESKTOP))?;
  write_declarations(&desktop, &stage.join(DECLARATIONS))?;
  copy(&workspace_root().join("LICENSE"), &stage.join("LICENSE.txt"))?;
  copy_examples(&stage.join(EXAMPLES))?;
  let readme = stage.join("README.txt");
  fs::write(&readme, README.replace("{proxy}", proxy).replace("{version}", version)).map_err(failed(&readme))?;

  let archive = out.join(format!("{name}.zip"));
  zip_folder(&stage, &archive).map_err(failed(&archive))?;
  for file in [&installed.loader, &installed.scripthook, &installed.mcp] {
    println!("packed {}", file.strip_prefix(&stage).unwrap_or(file).display());
  }
  println!("packed {DESKTOP}, {DECLARATIONS}, {EXAMPLES}\\, README.txt, LICENSE.txt");
  println!("{}", archive.display());
  Ok(())
}

fn failed(path: &Path) -> impl FnOnce(io::Error) -> String + '_ {
  move |error| format!("{}: {error}", path.display())
}

/// The desktop app carries its front end, which Node builds.
fn build_front_end() -> Result<(), String> {
  let dir = workspace_root().join(FRONT_END);
  for args in [&["install", "--frozen-lockfile"][..], &["build"][..]] {
    // pnpm is a `.cmd` on Windows, which `Command` runs only through the shell.
    let status = Command::new("cmd")
      .args(["/C", "pnpm"])
      .args(args)
      .current_dir(&dir)
      .status()
      .map_err(|error| format!("could not run pnpm: {error}"))?;
    if !status.success() {
      return Err(format!("pnpm {} failed in {}", args.join(" "), dir.display()));
    }
  }
  Ok(())
}

fn build_desktop(target: &Path) -> Result<PathBuf, String> {
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let status = Command::new(cargo)
    .current_dir(workspace_root())
    .args(["build", "--release", "-p", "vi-desktop"])
    .env("CARGO_TARGET_DIR", target)
    .status()
    .map_err(|error| format!("could not run cargo: {error}"))?;
  if !status.success() {
    return Err("the desktop app's build failed".to_owned());
  }
  Ok(target.join("release").join(DESKTOP))
}

/// What a script sees, as TypeScript, written by the desktop app just built: the same file its editor checks with.
fn write_declarations(desktop: &Path, to: &Path) -> Result<(), String> {
  let status = Command::new(desktop)
    .arg("--declarations")
    .arg(to)
    .status()
    .map_err(|error| format!("could not run {}: {error}", desktop.display()))?;
  if !status.success() || !to.is_file() {
    return Err(format!("{} did not write {}", desktop.display(), to.display()));
  }
  Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
  if let Some(dir) = to.parent() {
    fs::create_dir_all(dir).map_err(failed(dir))?;
  }
  fs::copy(from, to)
    .map(|_| ())
    .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))
}

fn copy_examples(to: &Path) -> Result<(), String> {
  let from = workspace_root().join(EXAMPLES);
  for entry in fs::read_dir(&from).map_err(failed(&from))? {
    let path = entry.map_err(failed(&from))?.path();
    if path.extension().is_some_and(|extension| extension == "js") {
      copy(&path, &to.join(path.file_name().expect("a listed file has a name")))?;
    }
  }
  Ok(())
}

/// The folder `dir` as a zip whose entries start with the folder's own name, so that it unpacks into one folder.
fn zip_folder(dir: &Path, archive: &Path) -> io::Result<()> {
  let root = dir.parent().expect("the staged folder is inside target\\dist");
  let mut zip = ZipWriter::new(File::create(archive)?);
  let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
  let mut pending = vec![dir.to_owned()];
  while let Some(folder) = pending.pop() {
    let mut entries = fs::read_dir(&folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
      let path = entry.path();
      // Zip entries are named with forward slashes, whatever the system's separator.
      let name = path
        .strip_prefix(root)
        .map_err(io::Error::other)?
        .to_string_lossy()
        .replace('\\', "/");
      if entry.file_type()?.is_dir() {
        zip.add_directory(name, options)?;
        pending.push(path);
      } else {
        zip.start_file(name, options)?;
        zip.write_all(&fs::read(&path)?)?;
      }
    }
  }
  zip.finish()?;
  Ok(())
}
