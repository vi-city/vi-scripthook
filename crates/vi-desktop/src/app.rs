//! The window, and the commands its front end calls. Each command is a thin call into `desk`, run off the window's
//! thread: a request to the game waits for the game.

use std::time::Duration;

use tauri::{AppHandle, Manager, async_runtime};
use vi_link::PIPE;

use crate::{
  desk::{Desk, Folder, Installed, Place},
  game::{GameState, Log, Run},
  typings,
};

const SETTINGS_FILE: &str = "settings.json";

async fn off_the_window<T: Send + 'static>(
  app: AppHandle,
  work: impl FnOnce(&Desk) -> T + Send + 'static,
) -> Result<T, String> {
  async_runtime::spawn_blocking(move || work(&app.state::<Desk>()))
    .await
    .map_err(|error| error.to_string())
}

fn text<T, E: ToString>(result: Result<Result<T, E>, String>) -> Result<T, String> {
  result?.map_err(|error| error.to_string())
}

#[tauri::command]
async fn game_state(app: AppHandle) -> Result<GameState, String> {
  off_the_window(app, Desk::state).await
}

#[tauri::command]
async fn log(app: AppHandle, after: u64) -> Result<Option<Log>, String> {
  text(off_the_window(app, move |desk| desk.log(after)).await)
}

#[tauri::command]
async fn run(app: AppHandle, source: String, timeout_ms: u64) -> Result<Run, String> {
  off_the_window(app, move |desk| desk.run(&source, Duration::from_millis(timeout_ms))).await
}

#[tauri::command]
async fn reload(app: AppHandle) -> Result<Vec<String>, String> {
  text(off_the_window(app, Desk::reload).await)
}

#[tauri::command]
async fn folder(app: AppHandle, place: Place) -> Result<Folder, String> {
  text(off_the_window(app, move |desk| desk.folder(place)).await)
}

#[tauri::command]
async fn file_read(app: AppHandle, place: Place, name: String) -> Result<String, String> {
  text(off_the_window(app, move |desk| desk.read(place, &name)).await)
}

#[tauri::command]
async fn file_write(app: AppHandle, place: Place, name: String, content: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.write(place, &name, &content)).await)
}

#[tauri::command]
async fn file_create(app: AppHandle, place: Place, name: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.create(place, &name)).await)
}

#[tauri::command]
async fn file_rename(app: AppHandle, place: Place, from: String, to: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.rename(place, &from, &to)).await)
}

#[tauri::command]
async fn file_delete(app: AppHandle, place: Place, name: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.delete(place, &name)).await)
}

#[tauri::command]
async fn folder_create(app: AppHandle, place: Place, folder: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.create_folder(place, &folder)).await)
}

#[tauri::command]
async fn folder_rename(app: AppHandle, place: Place, from: String, to: String) -> Result<(), String> {
  text(off_the_window(app, move |desk| desk.rename_folder(place, &from, &to)).await)
}

#[tauri::command]
async fn folder_delete(app: AppHandle, place: Place, folder: String) -> Result<usize, String> {
  text(off_the_window(app, move |desk| desk.delete_folder(place, &folder)).await)
}

#[tauri::command]
async fn script_turn(app: AppHandle, name: String, on: bool) -> Result<Option<Vec<String>>, String> {
  text(off_the_window(app, move |desk| desk.turn(&name, on)).await)
}

#[tauri::command]
async fn script_reload(app: AppHandle, name: String) -> Result<Vec<String>, String> {
  text(off_the_window(app, move |desk| desk.reload_script(&name)).await)
}

#[tauri::command]
async fn install(app: AppHandle, name: String, replace: bool) -> Result<Installed, String> {
  text(off_the_window(app, move |desk| desk.install(&name, replace)).await)
}

#[tauri::command]
async fn declarations() -> Result<String, String> {
  async_runtime::spawn_blocking(typings::declarations)
    .await
    .map_err(|error| error.to_string())
}

pub fn run_app() -> tauri::Result<()> {
  tauri::Builder::default()
    .setup(|app| {
      let settings = app.path().app_config_dir()?.join(SETTINGS_FILE);
      app.manage(Desk::new(PIPE, settings));
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      game_state,
      log,
      run,
      reload,
      folder,
      file_read,
      file_write,
      file_create,
      file_rename,
      file_delete,
      folder_create,
      folder_rename,
      folder_delete,
      script_turn,
      script_reload,
      install,
      declarations,
    ])
    .run(tauri::generate_context!())
}
