use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
};

use crate::{Options, workspace_root};

const PROXIES: &[&str] = &["xinput1_4", "winmm"];

pub const SCRIPTHOOK: &str = "vi_scripthook.dll";
/// The MCP server, which the scripthook starts from beside itself.
const MCP: &str = "vi-mcp.exe";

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
  mcp: PathBuf,
}

/// Builds into the workspace's `target`.
pub fn build(proxy: &str) -> Result<Built, String> {
  build_in(proxy, &workspace_root().join("target"))
}

/// Builds into the folder `target`, for a build that must not touch the files of the usual one.
pub fn build_in(proxy: &str, target: &Path) -> Result<Built, String> {
  let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
  let status = Command::new(cargo)
    .current_dir(workspace_root())
    .args([
      "build",
      "--release",
      "-p",
      "vi-loader",
      "-p",
      "vi-scripthook",
      "-p",
      "vi-mcp",
    ])
    .env("VI_PROXY_DLL", proxy)
    .env("CARGO_TARGET_DIR", target)
    .status()
    .map_err(|error| format!("could not run cargo: {error}"))?;
  if !status.success() {
    return Err("the build failed".to_owned());
  }
  let release = target.join("release");
  Ok(Built {
    loader: release.join("vi_loader.dll"),
    scripthook: release.join(SCRIPTHOOK),
    mcp: release.join(MCP),
  })
}

pub struct Installed {
  pub loader: PathBuf,
  pub scripthook: PathBuf,
  pub mcp: PathBuf,
}

pub fn install(built: &Built, root: &Path, proxy: &str) -> Result<Installed, String> {
  let installed = Installed {
    loader: root.join("bin").join(format!("{proxy}.dll")),
    scripthook: root.join("mods").join(SCRIPTHOOK),
    mcp: root.join("mods").join(MCP),
  };
  for (from, to) in [
    (&built.loader, &installed.loader),
    (&built.scripthook, &installed.scripthook),
    (&built.mcp, &installed.mcp),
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
