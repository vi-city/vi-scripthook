use std::{
  collections::HashSet,
  ffi::OsString,
  fs, io,
  path::{Path, PathBuf},
  process::Command,
};

use vi_natives_gen::Inputs;

use crate::{Options, workspace_root};

const GENERATED: &str = "crates/vi-natives/src/generated";
const STAGING: &str = "target/natives";

pub fn run(options: &Options<'_>) -> Result<(), String> {
  let prototypes = options.beside_workspace("--prototypes", "vi-decompiler/native-prototypes.json");
  let names = match options.value("--names") {
    Some(path) => PathBuf::from(path),
    None => prototypes.with_file_name("native-names.tsv"),
  };
  let read = |path: &Path| fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()));
  let aliases = match options.value("--aliases") {
    Some(path) => PathBuf::from(path),
    None => prototypes.with_file_name("native-aliases.tsv"),
  };
  let subtypes = match options.value("--subtypes") {
    Some(path) => PathBuf::from(path),
    None => prototypes.with_file_name("native-subtypes.tsv"),
  };
  let tasks = match options.value("--tasks") {
    Some(path) => PathBuf::from(path),
    None => prototypes.with_file_name("native-tasks.tsv"),
  };
  // Only the prototypes must be there: without the other tables, a command has no score, alias or wider type, and
  // an async command no kind of task.
  let optional = |path: &Path| if path.exists() { read(path).map(Some) } else { Ok(None) };
  let (names_text, aliases_text, subtypes_text) = (optional(&names)?, optional(&aliases)?, optional(&subtypes)?);
  let tasks_text = optional(&tasks)?;
  let files = vi_natives_gen::generate(&Inputs {
    prototypes: &read(&prototypes)?,
    names: names_text.as_deref(),
    aliases: aliases_text.as_deref(),
    subtypes: subtypes_text.as_deref(),
    tasks: tasks_text.as_deref(),
  })
  .map_err(|error| format!("{}: {error}", prototypes.display()))?;

  // Written and formatted outside the source tree, then copied in where they differ. Formatting them in place
  // failed now and then, with editors and scanners watching the files it had just created.
  let staging = workspace_root().join(STAGING);
  let fail = |path: &Path| {
    let path = path.to_owned();
    move |error: io::Error| format!("{}: {error}", path.display())
  };
  if staging.exists() {
    fs::remove_dir_all(&staging).map_err(fail(&staging))?;
  }
  fs::create_dir_all(&staging).map_err(fail(&staging))?;
  for file in &files {
    fs::write(staging.join(&file.name), &file.source).map_err(fail(&staging))?;
  }
  format(&staging.join("mod.rs"))?;

  let dir = workspace_root().join(GENERATED);
  fs::create_dir_all(&dir).map_err(fail(&dir))?;
  let names: HashSet<OsString> = files.iter().map(|file| OsString::from(&file.name)).collect();
  let changed = install(&staging, &dir, &names).map_err(fail(&dir))?;
  println!("{} files in {}, {changed} changed", files.len(), dir.display());
  Ok(())
}

/// Formats the module at `root` and the files of its submodules, as the rest of the source is formatted.
fn format(root: &Path) -> Result<(), String> {
  // rustfmt.toml uses nightly-only options (tools/check.ps1).
  let toolchain = std::env::var("VI_RUSTFMT_TOOLCHAIN").unwrap_or_else(|_| "nightly".to_owned());
  let config: PathBuf = workspace_root().join("rustfmt.toml");
  let status = Command::new("rustup")
    .args(["run", &toolchain, "rustfmt", "--config-path"])
    .arg(config)
    .arg(root)
    .status()
    .map_err(|error| format!("could not run rustup: {error}"))?;
  if status.success() {
    Ok(())
  } else {
    Err(format!("rustfmt ({toolchain}) failed on the generated files"))
  }
}

/// Makes `dir` hold exactly the files `names` of `staging`. Returns how many files it wrote or removed.
fn install(staging: &Path, dir: &Path, names: &HashSet<OsString>) -> io::Result<usize> {
  let mut changed = 0;
  for name in names {
    let source = fs::read(staging.join(name))?;
    let target = dir.join(name);
    // A file that cannot be read is one to write.
    if fs::read(&target).ok().as_ref() != Some(&source) {
      fs::write(&target, source)?;
      changed += 1;
    }
  }
  // A file the generator no longer writes must not stay behind.
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    if !names.contains(&entry.file_name()) {
      fs::remove_file(entry.path())?;
      changed += 1;
    }
  }
  Ok(changed)
}
