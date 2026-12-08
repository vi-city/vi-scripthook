use std::{
  fs,
  path::{Path, PathBuf},
  sync::{Arc, Mutex},
  thread,
};

use vi_link::{Answer, Evaluation, Output, Request, Run, ScriptFolder, Server, Status};
use vi_mcp::game::Game;

/// The folder the game would have, `mods`, of the test's own: its scripts folder is made in it, empty.
fn mods(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("folders").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(dir.join("scripts")).expect("the test's folder can be made");
  dir
}

/// A stand-in for the scripthook whose scripts folder is that of `mods`, with `loaded` loaded. Each request but
/// `Status` is kept in `asked` and answered by `answer`.
fn game(
  test: &str,
  mods: &Path,
  loaded: &[&str],
  answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
) -> (Game, Arc<Mutex<Vec<Request>>>) {
  let status = Status {
    version: "0.1.0".to_owned(),
    protocol: vi_link::PROTOCOL,
    build: None,
    tick: None,
    scripts: loaded.iter().map(|name| (*name).to_owned()).collect(),
    scripts_dir: mods.join("scripts").display().to_string(),
    folders: Vec::new(),
    off_dir: String::new(),
  };
  serve(test, status, answer)
}

/// A stand-in for the scripthook that tells `status`.
fn serve(
  test: &str,
  status: Status,
  answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
) -> (Game, Arc<Mutex<Vec<Request>>>) {
  let pipe = format!(r"\\.\pipe\vi-mcp-test-{}-{test}", std::process::id());
  let server = Server::bind(&pipe).expect("the pipe is free");
  let asked = Arc::new(Mutex::new(Vec::new()));
  let kept = asked.clone();
  thread::spawn(move || {
    server.run(move |request| {
      if request == Request::Status {
        return Answer::Status(status.clone());
      }
      let answer = answer(&request);
      kept.lock().expect("no holder panics").push(request);
      answer
    })
  });
  (Game::new(pipe), asked)
}

fn write(path: &Path, text: &str) {
  fs::create_dir_all(path.parent().expect("a file is in a folder")).expect("the folder can be made");
  fs::write(path, text).expect("the file can be written");
}

#[test]
fn the_scripts_are_listed_loaded_failed_or_turned_off() {
  let mods = mods("list");
  let scripts = mods.join("scripts");
  write(&scripts.join("racing/main.js"), "");
  write(&scripts.join("drift/notes.js"), "");
  write(&scripts.join("hud.js"), "");
  write(&scripts.join("broken.js"), "");
  vi_js::turned_off::set(&scripts, "racing", true).expect("the list can be written");
  let (game, _) = game("list", &mods, &["hud.js"], |_| Answer::NotTicking);

  let listed = game.scripts().expect("listed");

  assert!(
    listed.ends_with("broken.js: not loaded: it failed, and the log says why\nhud.js: loaded\nracing: turned off"),
    "a folder with no main.js is no script: {listed}"
  );
}

#[test]
fn a_script_is_turned_off_and_on_at_once_and_for_later() {
  let mods = mods("turn");
  let scripts = mods.join("scripts");
  write(&scripts.join("racing/main.js"), "");
  let (game, asked) = game("turn", &mods, &["racing"], |request| match request {
    Request::ReloadScript { name } => Answer::Reload {
      scripts: vec![name.clone()],
    },
    _ => Answer::Reload { scripts: Vec::new() },
  });

  game.turn("racing", false).expect("turned off");
  assert_eq!(vi_js::turned_off::read(&scripts).expect("readable"), ["racing"]);
  let on = game.turn("racing", true).expect("turned on");
  assert_eq!(on, "racing is turned on and loaded.");
  assert!(vi_js::turned_off::read(&scripts).expect("readable").is_empty());
  assert_eq!(
    *asked.lock().expect("no holder panics"),
    [
      Request::Unload {
        name: "racing".to_owned()
      },
      Request::ReloadScript {
        name: "racing".to_owned()
      },
    ]
  );

  let unknown = game.turn("racer", false).expect_err("no such script");
  assert!(
    unknown.contains("There is no script racer") && unknown.ends_with(": racing."),
    "{unknown}"
  );
}

#[test]
fn a_script_turned_off_is_not_reloaded_alone() {
  let mods = mods("reload-off");
  let scripts = mods.join("scripts");
  write(&scripts.join("hud.js"), "");
  vi_js::turned_off::set(&scripts, "hud.js", true).expect("the list can be written");
  let (game, asked) = game("reload-off", &mods, &[], |_| Answer::Reload { scripts: Vec::new() });

  let refused = game.reload_script("hud.js").expect_err("it is turned off");

  assert!(refused.contains("Turn it on with `turn_script`"), "{refused}");
  assert!(
    asked.lock().expect("no holder panics").is_empty(),
    "nothing was asked of the game"
  );
}

#[test]
fn a_snippet_is_written_listed_read_and_run_by_its_name() {
  let mods = mods("snippet");
  let (game, asked) = game("snippet", &mods, &[], |request| match request {
    Request::Runs => Answer::Runs {
      runs: vec![Run {
        id: 4,
        name: Some("tests/water.js".to_owned()),
      }],
    },
    Request::Output { .. } => Answer::Output(Output {
      lines: Vec::new(),
      lost: false,
      last: 0,
    }),
    _ => Answer::Eval(Evaluation::Returned { value: "7".to_owned() }),
  });

  assert_eq!(
    game.write_snippet("tests/water.js", "return 7;").expect("written"),
    "tests/water.js is made. `run_snippet` runs it."
  );
  write(&mods.join("snippets/heal.js"), "1");
  assert!(
    game
      .snippets()
      .expect("listed")
      .ends_with("heal.js\ntests/water.js: running in the game"),
    "with the run the game told of"
  );
  assert_eq!(game.read_snippet("tests/water.js").expect("read"), "return 7;");

  assert!(
    game
      .run_snippet("tests/water.js", None)
      .expect("ran")
      .starts_with("Returned:\n7")
  );
  assert!(asked.lock().expect("no holder panics").iter().any(|request| matches!(
    request,
    Request::Eval { source, name: Some(name), .. } if source == "return 7;" && name == "tests/water.js"
  )));
}

#[test]
fn a_snippet_named_out_of_its_folder_is_refused() {
  let mods = mods("snippet-names");
  let (game, _) = game("snippet-names", &mods, &[], |_| Answer::NotTicking);

  for name in ["../scripts/evil.js", r"C:\evil.js", "notes.txt", ""] {
    let refused = game.write_snippet(name, "").expect_err("no snippet's name");
    assert!(refused.contains("is no snippet's name"), "{name}: {refused}");
  }
  assert!(!mods.join("scripts/evil.js").exists());
}

#[test]
fn stopping_a_snippet_stops_every_run_of_it_and_no_other() {
  let mods = mods("stop");
  let (game, asked) = game("stop", &mods, &[], |request| match request {
    Request::Runs => Answer::Runs {
      runs: vec![
        Run {
          id: 1,
          name: Some("heal.js".to_owned()),
        },
        Run { id: 2, name: None },
        Run {
          id: 3,
          name: Some("heal.js".to_owned()),
        },
      ],
    },
    _ => Answer::Stop { stopped: true },
  });

  assert_eq!(
    game.stop_snippet("heal.js").expect("stopped"),
    "2 runs of heal.js are stopped: their waits and timers are gone."
  );
  let stops: Vec<u32> = asked
    .lock()
    .expect("no holder panics")
    .iter()
    .filter_map(|request| match request {
      Request::Stop { run } => Some(*run),
      _ => None,
    })
    .collect();
  assert_eq!(stops, [1, 3]);
}

#[test]
fn scripts_of_several_folders_are_listed_by_folder_and_turned_off_in_one_list() {
  let mods = mods("several");
  let (mine, theirs) = (mods.join("scripts"), mods.join("vi-scripts"));
  write(&mine.join("hud.js"), "");
  write(&theirs.join("hud.js"), "");
  write(&theirs.join("noclip/main.js"), "");
  write(&theirs.join("unwanted.js"), "");
  let folder = |dir: &Path, only: Option<&str>| ScriptFolder {
    dir: dir.display().to_string(),
    only: only.map(|name| vec![name.to_owned(), "hud".to_owned()]),
  };
  let status = Status {
    version: "0.1.0".to_owned(),
    protocol: vi_link::PROTOCOL,
    build: None,
    tick: None,
    scripts: vec!["hud.js".to_owned(), "noclip".to_owned()],
    scripts_dir: mine.display().to_string(),
    folders: vec![folder(&mine, None), folder(&theirs, Some("noclip"))],
    off_dir: mods.display().to_string(),
  };
  let (game, _) = serve("several", status, |_| Answer::Reload { scripts: Vec::new() });

  let listed = game.scripts().expect("listed");
  let rows: Vec<&str> = listed.lines().skip(1).collect();
  let (mine_shown, theirs_shown) = (mine.display().to_string(), theirs.display().to_string());
  assert_eq!(
    rows,
    [
      format!("{mine_shown}:"),
      "  hud.js: loaded".to_owned(),
      format!("{theirs_shown} (only noclip, hud):"),
      format!("  hud.js: not loaded: {mine_shown} has a script of this name, which is the one loaded"),
      "  noclip: loaded".to_owned(),
    ]
  );

  game.turn("noclip", false).expect("a script of the second folder");
  assert_eq!(
    vi_js::turned_off::read(&mods).expect("readable"),
    ["noclip"],
    "kept where the scripthook says, not in a folder of scripts"
  );
  assert!(!theirs.join(vi_js::turned_off::FILE).exists());
  let unwanted = game.turn("unwanted.js", false).expect_err("left out by `only`");
  assert!(unwanted.contains("There is no script unwanted.js"), "{unwanted}");
}
