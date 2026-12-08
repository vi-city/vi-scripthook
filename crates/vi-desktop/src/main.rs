// No console window behind the app's own, in a release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
  // `--declarations <file>` writes what a script sees, as the editor knows it, for other editors, and opens no window:
  // the release package carries the file.
  let args: Vec<String> = std::env::args().skip(1).collect();
  if let [flag, file] = args.as_slice()
    && flag == "--declarations"
  {
    std::fs::write(file, vi_desktop::typings::declarations())?;
    return Ok(());
  }
  vi_desktop::run_app()
}
