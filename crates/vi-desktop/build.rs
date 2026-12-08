use std::{fs, path::Path};

const NOT_BUILT: &str = "<!doctype html>
<meta charset=\"utf-8\">
<title>vi-scripthook</title>
<body style=\"font: 14px sans-serif; background: #0d0e11; color: #e4e6eb; padding: 32px\">
<p>The front end is not built into this exe.</p>
<p>Run <code>pnpm install</code> and <code>pnpm build</code> in <code>crates/vi-desktop/ui</code>, then build the
crate again.</p>
";

fn main() {
  // Tauri builds the front end into the exe. Where there is none yet (a fresh clone, a check on a machine without
  // Node), a page that says so stands in, so the crate still compiles.
  let dist = Path::new("ui/dist");
  if !dist.join("index.html").exists() {
    fs::create_dir_all(dist).expect("ui/dist can be created in the crate's own folder");
    fs::write(dist.join("index.html"), NOT_BUILT).expect("ui/dist/index.html can be written");
  }
  tauri_build::build();
}
