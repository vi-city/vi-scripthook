use std::{
  fs,
  path::{Path, PathBuf},
  sync::mpsc,
  time::Duration,
};

use vi_desktop::{
  desk::Place,
  watch::{Changed, Watch},
};

/// Long enough for the watcher to gather a burst and tell it, on a slow machine too.
const TOLD_WITHIN: Duration = Duration::from_secs(5);

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("watch").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the test's folder can be made");
  dir
}

/// A watch on `dirs`, and what it tells, as it tells it.
fn watching(dirs: Vec<(Place, PathBuf)>) -> (Watch, mpsc::Receiver<Changed>) {
  let (send, told) = mpsc::channel();
  let watch = Watch::start(dirs, move |changed| {
    // The test may have ended, and the receiver with it.
    let _ = send.send(changed);
  })
  .expect("the folders can be watched");
  (watch, told)
}

/// What is told until `name` is among the names of `place`.
fn until_told(told: &mpsc::Receiver<Changed>, place: Place, name: &str) -> Changed {
  loop {
    let changed = told.recv_timeout(TOLD_WITHIN).expect("the change is told");
    if changed.place == place && changed.names.iter().any(|told| told == name) {
      return changed;
    }
  }
}

#[test]
fn watch_tells_a_file_written_by_its_path_in_its_folder() {
  let scripts = folder("written");
  fs::create_dir_all(scripts.join("racing/track")).expect("the folder can be made");
  let (_watch, told) = watching(vec![(Place::Scripts, scripts.clone())]);

  fs::write(scripts.join("racing/track/layout.js"), "export const laps = 3;\n").expect("the file can be written");

  until_told(&told, Place::Scripts, "racing/track/layout.js");
}

#[test]
fn watch_tells_a_file_removed() {
  let snippets = folder("removed");
  fs::write(snippets.join("heal.js"), "1\n").expect("the file can be written");
  let (_watch, told) = watching(vec![(Place::Snippets, snippets.clone())]);

  fs::remove_file(snippets.join("heal.js")).expect("the file can be removed");

  until_told(&told, Place::Snippets, "heal.js");
}

#[test]
fn watch_tells_each_folder_by_its_own_place() {
  let root = folder("two");
  let (snippets, scripts) = (root.join("snippets"), root.join("scripts"));
  fs::create_dir_all(&snippets).expect("the folder can be made");
  fs::create_dir_all(&scripts).expect("the folder can be made");
  let (_watch, told) = watching(vec![(Place::Snippets, snippets), (Place::Scripts, scripts.clone())]);

  fs::write(scripts.join("hud.js"), "1\n").expect("the file can be written");

  let changed = until_told(&told, Place::Scripts, "hud.js");
  assert_eq!(
    changed.names,
    ["hud.js"],
    "nothing of the snippets folder is told as the scripts'"
  );
}

#[test]
fn watch_fails_on_a_folder_that_is_not_there() {
  let missing = folder("missing").join("not-made");

  assert!(Watch::start(vec![(Place::Scripts, missing)], |_| {}).is_err());
}
