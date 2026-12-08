use std::{
  fs,
  path::{Path, PathBuf},
  thread,
};

use vi_desktop::desk::{Desk, Place};
use vi_link::{Answer, Request, Server, Status, Tick};

fn pipe(test: &str) -> String {
  format!(r"\\.\pipe\vi-desktop-off-test-{}-{test}", std::process::id())
}

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("turned-off").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the test's folder can be made");
  dir
}

/// A stand-in for the scripthook on a pipe of the test's own, answering with `answer`.
fn scripthook(test: &str, answer: impl Fn(Request) -> Answer + Send + Sync + 'static) -> String {
  let pipe = pipe(test);
  let server = Server::bind(&pipe).expect("the pipe is free");
  thread::spawn(move || server.run(answer));
  pipe
}

fn status(scripts_dir: &Path, tick: Option<Tick>) -> Answer {
  Answer::Status(Status {
    version: "0.1.0".to_owned(),
    protocol: vi_link::PROTOCOL,
    build: Some("1.0.2.1".to_owned()),
    tick,
    scripts: vec!["position.js".to_owned()],
    scripts_dir: scripts_dir.display().to_string(),
    folders: Vec::new(),
    off_dir: String::new(),
  })
}

#[test]
fn a_script_turned_off_stays_off_without_the_game_and_goes_at_once_with_it() {
  let dir = folder("turn");
  let scripts = dir.join("mods").join("scripts");
  fs::create_dir_all(scripts.join("racing")).expect("the scripts folder can be made");
  fs::write(scripts.join("racing").join("main.js"), "").expect("writable");
  let pipe = scripthook("turn", move |request| match request {
    Request::Status => status(&scripts, None),
    Request::Unload { name } => Answer::Reload {
      scripts: vec![format!("all but {name}")],
    },
    Request::ReloadScript { name } => Answer::Reload { scripts: vec![name] },
    _ => Answer::NotTicking,
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  desk.state();
  assert_eq!(
    desk.turn("racing", false).expect("turned off"),
    Some(vec!["all but racing".to_owned()])
  );
  assert_eq!(desk.folder(Place::Scripts).expect("readable").off, ["racing"]);
  assert_eq!(
    desk.turn("racing", true).expect("turned on"),
    Some(vec!["racing".to_owned()])
  );
  assert!(desk.folder(Place::Scripts).expect("readable").off.is_empty());

  let later = Desk::new(&self::pipe("turn-nobody"), dir.join("settings.json"));
  assert_eq!(
    later.turn("racing", false).expect("turned off"),
    None,
    "no game to unload it from"
  );
  assert_eq!(later.folder(Place::Scripts).expect("readable").off, ["racing"]);
}

#[test]
fn a_script_turned_off_stays_off_renamed_and_is_forgotten_once_no_script() {
  let dir = folder("turn-renamed");
  let scripts = dir.join("mods").join("scripts");
  fs::create_dir_all(scripts.join("racing")).expect("the scripts folder can be made");
  fs::write(scripts.join("racing").join("main.js"), "").expect("writable");
  fs::write(scripts.join("position.js"), "").expect("writable");
  let pipe = scripthook("turn-renamed", move |request| match request {
    Request::Status => status(&scripts, None),
    _ => Answer::Reload { scripts: Vec::new() },
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  desk.state();
  desk.turn("racing", false).expect("turned off");
  desk.turn("position.js", false).expect("turned off");
  let off = || desk.folder(Place::Scripts).expect("readable").off;

  desk.rename_folder(Place::Scripts, "racing", "race").expect("renamed");
  assert_eq!(off(), ["position.js", "race"]);

  desk
    .rename(Place::Scripts, "position.js", "race/position.js")
    .expect("moved into a script");
  assert_eq!(off(), ["race"], "a file of a script is no script of its own");

  desk.delete_folder(Place::Scripts, "race").expect("deleted");
  assert!(off().is_empty());
}

#[test]
fn the_scripts_turned_off_are_listed_where_the_scripthook_says() {
  let dir = folder("turn-elsewhere");
  let mods = dir.join("mods");
  let scripts = mods.join("mine").join("scripts");
  fs::create_dir_all(&scripts).expect("the scripts folder can be made");
  fs::write(scripts.join("position.js"), "").expect("writable");
  let (told_scripts, told_off) = (scripts.clone(), mods.clone());
  let pipe = scripthook("turn-elsewhere", move |request| match request {
    Request::Status => {
      let Answer::Status(mut status) = status(&told_scripts, None) else {
        unreachable!("`status` answers with a status")
      };
      status.off_dir = told_off.display().to_string();
      Answer::Status(status)
    }
    _ => Answer::Reload { scripts: Vec::new() },
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  desk.state();

  desk.turn("position.js", false).expect("turned off");

  assert_eq!(vi_js::turned_off::read(&mods).expect("readable"), ["position.js"]);
  assert!(
    !scripts.join(vi_js::turned_off::FILE).exists(),
    "not in the folder of scripts"
  );
  assert_eq!(desk.folder(Place::Scripts).expect("readable").off, ["position.js"]);
  let later = Desk::new(&self::pipe("turn-elsewhere-nobody"), dir.join("settings.json"));
  assert_eq!(
    later.folder(Place::Scripts).expect("readable").off,
    ["position.js"],
    "the place is remembered without the game"
  );
}
