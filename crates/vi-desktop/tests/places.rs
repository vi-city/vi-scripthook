use std::{
  fs,
  path::{Path, PathBuf},
  thread,
};

use vi_desktop::desk::{Desk, Place, PlaceInfo};
use vi_link::{Answer, Request, ScriptFolder, Server, Status};

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("places").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the test's folder can be made");
  dir
}

/// A desk whose scripthook, on a pipe of the test's own, takes its scripts from `folders` and keeps the list of
/// those turned off in `mods`.
fn desk(test: &str, dir: &Path, mods: &Path, folders: Vec<ScriptFolder>) -> Desk {
  let pipe = format!(r"\\.\pipe\vi-desktop-places-test-{}-{test}", std::process::id());
  let server = Server::bind(&pipe).expect("the pipe is free");
  let status = Status {
    version: "0.1.0".to_owned(),
    protocol: vi_link::PROTOCOL,
    build: None,
    tick: None,
    scripts: Vec::new(),
    scripts_dir: folders[0].dir.clone(),
    folders,
    off_dir: mods.display().to_string(),
  };
  thread::spawn(move || {
    server.run(move |request| match request {
      Request::Status => Answer::Status(status.clone()),
      _ => Answer::Reload { scripts: Vec::new() },
    })
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  desk.state();
  desk
}

fn script_folder(dir: &Path, only: Option<&str>) -> ScriptFolder {
  ScriptFolder {
    dir: dir.display().to_string(),
    only: only.map(|name| vec![name.to_owned()]),
  }
}

#[test]
fn every_folder_of_scripts_is_a_place_edited_like_the_first() {
  let dir = folder("several");
  let mods = dir.join("mods");
  let (mine, theirs) = (mods.join("scripts"), dir.join("vi-scripts"));
  fs::create_dir_all(&mine).expect("the folder can be made");
  fs::create_dir_all(theirs.join("noclip")).expect("the folder can be made");
  fs::write(theirs.join("noclip").join("main.js"), "// flies").expect("writable");
  let folders = vec![script_folder(&mine, None), script_folder(&theirs, Some("noclip"))];
  let desk = desk("several", &dir, &mods, folders);

  let shown = |dir: &Path| Some(dir.display().to_string());
  assert_eq!(
    desk.places(),
    [
      PlaceInfo {
        place: Place::Snippets,
        dir: shown(&mods.join("snippets")),
        only: None
      },
      PlaceInfo {
        place: Place::Scripts,
        dir: shown(&mine),
        only: None
      },
      PlaceInfo {
        place: Place::More(1),
        dir: shown(&theirs),
        only: Some(vec!["noclip".to_owned()])
      },
    ]
  );
  let second = Place::More(1);
  assert_eq!(desk.folder(second).expect("readable").names, ["noclip/main.js"]);
  assert_eq!(desk.read(second, "noclip/main.js").expect("readable"), "// flies");
  desk.write(second, "noclip/main.js", "// flies far").expect("writable");
  assert_eq!(
    fs::read_to_string(theirs.join("noclip").join("main.js")).expect("readable"),
    "// flies far"
  );

  // One list of scripts turned off, for the scripts of every folder.
  desk.turn("noclip", false).expect("turned off");
  assert_eq!(desk.folder(Place::Scripts).expect("readable").off, ["noclip"]);
  assert_eq!(desk.folder(second).expect("readable").off, ["noclip"]);
  desk.rename_folder(second, "noclip", "fly").expect("renamed");
  assert_eq!(desk.folder(second).expect("readable").off, ["fly"]);

  let later = Desk::new(r"\\.\pipe\vi-desktop-places-test-nobody", dir.join("settings.json"));
  assert_eq!(later.places().len(), 3, "remembered without the game");
  assert!(
    later.read(Place::More(2), "a.js").is_err(),
    "a folder the scripthook does not name is no place"
  );
}

#[test]
fn a_place_is_a_name_to_the_window() {
  let named = |place: Place| serde_json::to_string(&place).expect("a place is a string");
  assert_eq!(named(Place::Snippets), r#""snippets""#);
  assert_eq!(named(Place::Scripts), r#""scripts""#);
  assert_eq!(named(Place::More(2)), r#""scripts.2""#);
  let read = |name: &str| serde_json::from_str::<Place>(name);
  assert_eq!(read(r#""scripts.2""#).expect("a place"), Place::More(2));
  for wrong in [r#""scripts.0""#, r#""scripts.x""#, r#""mods""#] {
    assert!(read(wrong).is_err(), "{wrong}");
  }
}
