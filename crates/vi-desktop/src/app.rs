//! The window, and the commands its front end calls. Each command is a thin call into `desk`, run off the window's
//! thread: a request to the game waits for the game.

use std::{process::Command, thread, time::Duration};

use tauri::{AppHandle, Emitter, Manager, async_runtime};
use vi_link::PIPE;

use crate::{
  desk::{Desk, DeskError, Folder, Found, Installed, Place, PlaceInfo},
  game::{GameState, Lasting, Log, Run},
  resources::Monitor,
  search::Query,
  snippets::Content,
  typings,
  watch::Watch,
};

const SETTINGS_FILE: &str = "settings.json";
/// The event the window hears when files of its folders change on disk.
const FILES_CHANGED: &str = "files-changed";
const LOOK_AT_FOLDERS_EVERY: Duration = Duration::from_secs(1);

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
async fn monitor(app: AppHandle, seconds: u64, detail: Option<String>, ask: bool) -> Result<Option<Monitor>, String> {
  let stretch = Duration::from_secs(seconds);
  text(off_the_window(app, move |desk| desk.monitor(stretch, detail.as_deref(), ask)).await)
}

#[tauri::command]
async fn run(app: AppHandle, source: String, name: Option<String>, timeout_ms: u64) -> Result<Run, String> {
  let timeout = Duration::from_millis(timeout_ms);
  off_the_window(app, move |desk| desk.run(&source, name.as_deref(), timeout)).await
}

#[tauri::command]
async fn run_result(app: AppHandle, run: u32) -> Result<Run, String> {
  off_the_window(app, move |desk| desk.run_result(run)).await
}

#[tauri::command]
async fn runs(app: AppHandle) -> Result<Vec<Lasting>, String> {
  text(off_the_window(app, Desk::runs).await)
}

#[tauri::command]
async fn run_stop(app: AppHandle, run: u32) -> Result<bool, String> {
  text(off_the_window(app, move |desk| desk.stop_run(run)).await)
}

#[tauri::command]
async fn reload(app: AppHandle) -> Result<Vec<String>, String> {
  text(off_the_window(app, Desk::reload).await)
}

#[tauri::command]
async fn places(app: AppHandle) -> Result<Vec<PlaceInfo>, String> {
  off_the_window(app, Desk::places).await
}

#[tauri::command]
async fn folder(app: AppHandle, place: Place) -> Result<Folder, String> {
  text(off_the_window(app, move |desk| desk.folder(place)).await)
}

#[tauri::command]
async fn file_read(app: AppHandle, place: Place, name: String) -> Result<Content, String> {
  text(off_the_window(app, move |desk| desk.content(place, &name)).await)
}

/// Opens the file's folder in Windows' own file manager, with the file picked in it.
#[tauri::command]
async fn file_reveal(app: AppHandle, place: Place, name: String) -> Result<(), String> {
  let shown = off_the_window(app, move |desk| {
    let file = desk.place_of(place, &name)?;
    // Explorer answers with a code that says nothing of whether it showed the file: only its start can fail.
    Command::new("explorer.exe")
      .arg("/select,")
      .arg(file)
      .spawn()
      .map(drop)
      .map_err(|error| DeskError::Snippet(error.into()))
  });
  text(shown.await)
}

#[tauri::command]
async fn search(app: AppHandle, query: Query) -> Result<Found, String> {
  text(off_the_window(app, move |desk| desk.search(&query)).await)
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

/// Watches the folders the desk knows, and those alone: they are found through the game, and the snippets folder
/// may be made later. Each change is told to the window as `FILES_CHANGED`.
fn follow_folders(app: AppHandle) {
  thread::spawn(move || {
    let mut watch: Option<Watch> = None;
    loop {
      let dirs: Vec<_> = app
        .state::<Desk>()
        .dirs()
        .into_iter()
        .filter(|(_, dir)| dir.is_dir())
        .collect();
      if watch.as_ref().map(Watch::dirs) != Some(dirs.as_slice()) {
        let window = app.clone();
        // A watch that could not start is tried again at the next look.
        watch = Watch::start(dirs, move |changed| {
          // A window that is closing has nothing to show it on.
          let _ = window.emit(FILES_CHANGED, changed);
        })
        .ok();
      }
      thread::sleep(LOOK_AT_FOLDERS_EVERY);
    }
  });
}

pub fn run_app() -> tauri::Result<()> {
  tauri::Builder::default()
    .setup(|app| {
      let settings = app.path().app_config_dir()?.join(SETTINGS_FILE);
      app.manage(Desk::new(PIPE, settings));
      follow_folders(app.handle().clone());
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      game_state,
      log,
      monitor,
      run,
      run_result,
      runs,
      run_stop,
      reload,
      places,
      folder,
      file_read,
      file_reveal,
      file_write,
      search,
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
