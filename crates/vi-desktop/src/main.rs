// No console window behind the app's own, in a release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
  vi_desktop::run_app()
}
