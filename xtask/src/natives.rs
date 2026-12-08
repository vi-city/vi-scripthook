use std::{fs, path::Path, process::Command};

use crate::{Options, workspace_root};

const GENERATED: &str = "crates/vi-natives/src/generated";

pub fn run(options: &Options<'_>) -> Result<(), String> {
  let catalog = options.path("--catalog", "natives/natives.json");
  let patches = catalog.with_file_name("native-patches.json");
  let read = |path: &Path| fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()));
  let patches_text = if patches.exists() { Some(read(&patches)?) } else { None };
  let files = vi_natives_gen::generate(&read(&catalog)?, patches_text.as_deref())
    .map_err(|error| format!("{}: {error}", catalog.display()))?;

  let dir = workspace_root().join(GENERATED);
  let fail = |error: std::io::Error| format!("{}: {error}", dir.display());
  // A namespace the catalog no longer has must not leave its file behind.
  if dir.exists() {
    fs::remove_dir_all(&dir).map_err(fail)?;
  }
  fs::create_dir_all(&dir).map_err(fail)?;
  for file in &files {
    fs::write(dir.join(&file.name), &file.source).map_err(fail)?;
  }
  format()?;
  println!("wrote {} files to {}", files.len(), dir.display());
  Ok(())
}

/// The generated files are checked like the rest of the source, so they are formatted like it.
fn format() -> Result<(), String> {
  // rustfmt.toml uses nightly-only options (tools/check.ps1).
  let toolchain = std::env::var("VI_RUSTFMT_TOOLCHAIN").unwrap_or_else(|_| "nightly".to_owned());
  let status = Command::new("rustup")
    .current_dir(workspace_root())
    .args(["run", &toolchain, "cargo", "fmt", "-p", "vi-natives"])
    .status()
    .map_err(|error| format!("could not run rustup: {error}"))?;
  if status.success() {
    Ok(())
  } else {
    Err(format!("rustfmt ({toolchain}) failed on the generated files"))
  }
}
