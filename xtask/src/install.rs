use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use crate::{Options, workspace_root};

const PROXIES: &[&str] = &["xinput1_4", "winmm"];

pub const SCRIPTHOOK: &str = "vi_scripthook.dll";

pub fn proxy<'a>(options: &Options<'a>) -> Result<&'a str, String> {
  let proxy = options.value("--proxy").unwrap_or(PROXIES[0]);
  if PROXIES.contains(&proxy) {
    Ok(proxy)
  } else {
    Err(format!("--proxy {proxy}: expected one of {}", PROXIES.join(", ")))
  }
}

pub struct Built {
  loader: PathBuf,
  scripthook: PathBuf,
}

pub fn build(proxy: &str) -> Result<Built, String> {
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let status = Command::new(cargo)
    .current_dir(workspace_root())
    .args(["build", "--release", "-p", "vi-loader", "-p", "vi-scripthook"])
    .env("VI_PROXY_DLL", proxy)
    .status()
    .map_err(|error| format!("could not run cargo: {error}"))?;
  if !status.success() {
    return Err("the build failed".to_owned());
  }
  let release = workspace_root().join("target").join("release");
  Ok(Built {
    loader: release.join("vi_loader.dll"),
    scripthook: release.join(SCRIPTHOOK),
  })
}

pub struct Installed {
  pub loader: PathBuf,
  pub scripthook: PathBuf,
}

pub fn install(built: &Built, root: &Path, proxy: &str) -> Result<Installed, String> {
  let installed = Installed {
    loader: root.join("bin").join(format!("{proxy}.dll")),
    scripthook: root.join("mods").join(SCRIPTHOOK),
  };
  for (from, to) in [
    (&built.loader, &installed.loader),
    (&built.scripthook, &installed.scripthook),
  ] {
    let dir = to.parent().expect("an installed file has a folder");
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    fs::copy(from, to).map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))?;
  }
  Ok(installed)
}

pub fn is_loader(path: &Path) -> Result<bool, String> {
  let data = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
  let marker = SCRIPTHOOK.as_bytes();
  Ok(data.windows(marker.len()).any(|window| window == marker))
}
