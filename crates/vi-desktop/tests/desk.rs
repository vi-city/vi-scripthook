use std::{
  collections::HashSet,
  fs,
  path::{Path, PathBuf},
  sync::Arc,
  thread,
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use vi_desktop::{
  desk::{Desk, Installed, Place},
  game::{GameState, Outcome, in_the_codes_own_lines},
  snippets::{SnippetError, Snippets},
  typings,
};
use vi_js::Engine;
use vi_link::{Answer, Costs, Evaluation, Level, LogLine, Output, Request, ScriptCost, Server, Status, Tick, Timers};

fn pipe(test: &str) -> String {
  format!(r"\\.\pipe\vi-desktop-test-{}-{test}", std::process::id())
}

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("desk").join(test);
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
  })
}

#[test]
fn without_the_game_the_state_says_so_and_nothing_runs() {
  let desk = Desk::new(&pipe("nobody"), folder("nobody").join("settings.json"));
  assert_eq!(desk.state(), GameState::Absent);
  assert_eq!(desk.log(0).expect("no game is not a failure"), None);
  assert_eq!(desk.run("1", None, Duration::from_secs(1)).outcome, Outcome::NoGame);
  let minute = Duration::from_secs(60);
  assert_eq!(
    desk.monitor(minute, None, true).expect("no game is not a failure"),
    None
  );
  assert!(desk.reload().is_err());
  assert_eq!(
    desk.folder(Place::Snippets).expect("no folder is not a failure").dir,
    None
  );
}

#[test]
fn the_state_tells_a_game_that_runs_scripts_from_one_that_does_not() {
  let dir = folder("state");
  let scripts = dir.join("scripts");
  let stale = Arc::new(Mutex::new(false));
  let is_stale = stale.clone();
  let pipe = scripthook("state", move |_| {
    let ago_ms = if *is_stale.lock() { 60_000 } else { 16 };
    status(&scripts, Some(Tick { frame: 48211, ago_ms }))
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  let GameState::Present {
    frame, ticking, build, ..
  } = desk.state()
  else {
    panic!("the game is there");
  };
  assert_eq!((frame, ticking, build.as_deref()), (Some(48211), true, Some("1.0.2.1")));

  *stale.lock() = true;
  assert!(matches!(desk.state(), GameState::Present { ticking: false, .. }));
}

#[test]
fn the_snippets_folder_is_beside_the_scripts_and_remembered_without_the_game() {
  let dir = folder("places");
  let scripts = dir.join("mods").join("scripts");
  let settings = dir.join("config").join("settings.json");
  let pipe = scripthook("places", move |_| status(&scripts, None));

  let desk = Desk::new(&pipe, settings.clone());
  assert_eq!(
    desk.folder(Place::Snippets).expect("readable").dir,
    None,
    "not known before the game is seen"
  );
  desk.state();
  let snippets = dir.join("mods").join("snippets");
  assert_eq!(
    desk.folder(Place::Snippets).expect("readable").dir,
    Some(snippets.display().to_string())
  );
  assert!(snippets.is_dir(), "listing the folder makes it");

  let later = Desk::new(&self::pipe("places-nobody"), settings);
  assert_eq!(
    later.folder(Place::Snippets).expect("readable").dir,
    Some(snippets.display().to_string())
  );
}

#[test]
fn a_run_gives_the_value_or_the_error_in_the_codes_own_lines() {
  let pipe = scripthook("run", |request| match request {
    // Run as the snippet it is of, which the game calls the run by.
    Request::Eval { source, name, .. } if source == "1 + 1" && name.as_deref() == Some("sum.js") => {
      Answer::Eval(Evaluation::Returned { value: "2".to_owned() })
    }
    Request::Eval { source, .. } if source == "wait" => Answer::NotTicking,
    Request::Stop { run } => Answer::Stop { stopped: run == 7 },
    Request::Runs => Answer::Runs {
      runs: vec![vi_link::Run {
        id: 7,
        name: Some("sum.js".to_owned()),
      }],
    },
    Request::Eval { .. } => Answer::Eval(Evaluation::Threw {
      error: "TypeError: cannot read property 'x' of null\n    at anonymous (<input>:5:1)\n    at value \
              (eval_script:22:7)"
        .to_owned(),
    }),
    _ => Answer::Refused {
      reason: "not asked in this test".to_owned(),
    },
  });
  let desk = Desk::new(&pipe, folder("run").join("settings.json"));
  let returned = desk.run("1 + 1", Some("sum.js"), Duration::from_secs(1));
  assert_eq!(
    (returned.outcome, returned.text.as_str(), returned.line),
    (Outcome::Returned, "2", None)
  );

  let threw = desk.run("null.x", None, Duration::from_secs(1));
  assert_eq!(threw.outcome, Outcome::Threw);
  assert_eq!(
    threw.text,
    "TypeError: cannot read property 'x' of null\n    at anonymous line 3"
  );
  assert_eq!(threw.line, Some(3));

  assert_eq!(
    desk.run("wait", None, Duration::from_secs(1)).outcome,
    Outcome::NotTicking
  );

  let lasting = desk.runs().expect("the link holds");
  assert_eq!((lasting[0].id, lasting[0].name.as_deref()), (7, Some("sum.js")));
  assert!(desk.stop_run(7).expect("the link holds"));
  assert!(!desk.stop_run(8).expect("the link holds"), "no such run");
}

#[test]
fn the_engine_reports_a_position_two_lines_below_the_codes_own() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let now = Instant::now();
  let id = engine
    .eval("const one = 1;\nconst two = 2;\nnull.missing;", None, now)
    .expect("the code compiles");
  let thrown = engine.eval_result(id).expect("it has thrown").expect_err("it throws");
  assert_eq!(in_the_codes_own_lines(&thrown).1, Some(3), "{thrown}");

  let rejected = engine
    .eval("const one = 1;\nconst two = ;", None, now)
    .expect_err("it does not compile");
  let (text, line) = in_the_codes_own_lines(&rejected.to_string());
  assert_eq!(line, Some(2), "{rejected}");
  assert!(
    !text.contains("eval_script"),
    "the engine's own frames are left out: {text}"
  );
}

#[test]
fn the_log_comes_in_lines_after_the_one_asked_from() {
  let pipe = scripthook("log", |request| match request {
    Request::Output { after } => Answer::Output(Output {
      lines: (after + 1..=3)
        .map(|number| LogLine {
          number,
          level: Level::Info,
          source: "script".to_owned(),
          text: format!("line {number}"),
        })
        .collect(),
      lost: false,
      last: 3,
    }),
    _ => Answer::NotTicking,
  });
  let desk = Desk::new(&pipe, folder("log").join("settings.json"));
  let log = desk.log(1).expect("the link works").expect("the game is there");
  let texts: Vec<&str> = log.lines.iter().map(|line| line.text.as_str()).collect();
  assert_eq!((texts, log.last), (vec!["line 2", "line 3"], 3));
}

#[test]
fn the_costs_are_asked_for_from_where_the_last_answer_ended_and_kept_between() {
  let asked = Arc::new(Mutex::new(Vec::new()));
  let seen = asked.clone();
  // A game that tells of four more frames each time it is asked, in the measuring 7.
  let pipe = scripthook("costs", move |request| {
    let Request::Costs { series, after, detail } = request else {
      return Answer::NotTicking;
    };
    seen.lock().push((series, after, detail));
    let script = |name: &str, micros: u32| ScriptCost {
      name: name.to_owned(),
      run: None,
      first_tick: after + 1,
      turns: vec![micros; 4],
      commands: 0,
      command_micros: 0,
      by_command: Vec::new(),
      timers: Timers::default(),
      memory: None,
    };
    Answer::Costs(Costs {
      series: 7,
      budget_ms: 200,
      first_tick: after + 1,
      frames: vec![10_000; 4],
      totals: vec![2000; 4],
      scripts: vec![script("racing", 2000)],
      runs: Vec::new(),
    })
  });
  let desk = Desk::new(&pipe, folder("costs").join("settings.json"));
  let minute = Duration::from_secs(60);
  let ask = |stretch: Duration, detail: Option<&str>, ask: bool| {
    let monitor = desk.monitor(stretch, detail, ask).expect("the link holds");
    monitor.expect("the game is there")
  };

  let first = ask(minute, None, true);
  assert_eq!((first.frames, first.per_frame_ms, first.frame_ms), (4, 2.0, 10.0));
  assert_eq!(ask(minute, Some("racing"), true).frames, 8);
  // Not asked, the game is left alone, and what is known is worked out for the stretch.
  assert_eq!(ask(Duration::from_millis(15), None, false).frames, 2);
  assert_eq!(*asked.lock(), [(0, 0, None), (7, 4, Some("racing".to_owned()))]);

  let paused = scripthook("costs-paused", |_| Answer::NotTicking);
  let desk = Desk::new(&paused, folder("costs-paused").join("settings.json"));
  assert_eq!(
    desk
      .monitor(minute, None, true)
      .expect("a paused game is not a failure"),
    None
  );
}

#[test]
fn a_script_is_edited_where_the_game_loads_it_from_with_the_game_or_without() {
  let dir = folder("scripts");
  let scripts = dir.join("mods").join("scripts");
  fs::create_dir_all(&scripts).expect("the scripts folder can be made");
  fs::write(scripts.join("position.js"), "console.log('here');").expect("writable");
  let settings = dir.join("settings.json");
  let reported = scripts.clone();
  let pipe = scripthook("scripts", move |_| status(&reported, None));

  let desk = Desk::new(&pipe, settings.clone());
  assert_eq!(
    desk.folder(Place::Scripts).expect("readable").dir,
    None,
    "not known before the game is seen"
  );
  desk.state();
  let folder = desk.folder(Place::Scripts).expect("readable");
  assert_eq!(folder.dir, Some(scripts.display().to_string()));
  assert_eq!(folder.names, ["position.js"]);
  assert_eq!(
    desk.read(Place::Scripts, "position.js").expect("readable"),
    "console.log('here');"
  );

  desk
    .write(Place::Scripts, "position.js", "console.log('there');")
    .expect("writable");
  assert_eq!(
    fs::read_to_string(scripts.join("position.js")).expect("written"),
    "console.log('there');"
  );
  assert_eq!(
    desk.folder(Place::Snippets).expect("readable").names,
    [""; 0],
    "the snippets are another folder"
  );

  let later = Desk::new(&self::pipe("scripts-nobody"), settings);
  later.create(Place::Scripts, "new.js").expect("a new name");
  later.rename(Place::Scripts, "new.js", "newer.js").expect("a free name");
  assert_eq!(
    later.folder(Place::Scripts).expect("readable").names,
    ["newer.js", "position.js"]
  );
  later.delete(Place::Scripts, "newer.js").expect("it is there");
  assert!(!scripts.join("newer.js").exists());
}

#[test]
fn installing_copies_the_snippet_into_the_scripts_and_reloads_asking_before_it_replaces() {
  let dir = folder("install");
  let scripts = dir.join("mods").join("scripts");
  fs::create_dir_all(&scripts).expect("the scripts folder can be made");
  let reported = scripts.clone();
  let loaded = scripts.clone();
  let pipe = scripthook("install", move |request| match request {
    Request::Status => status(&reported, None),
    // As the scripthook does: what loads is what is in the folder, but for a file that does not parse.
    Request::Reload => Answer::Reload {
      scripts: Snippets::new(&loaded)
        .list()
        .expect("readable")
        .into_iter()
        .filter(|name| name != "broken.js")
        .collect(),
    },
    _ => Answer::NotTicking,
  });
  let desk = Desk::new(&pipe, dir.join("settings.json"));
  desk.state();
  desk.create(Place::Snippets, "hello.js").expect("a new name");
  desk
    .write(Place::Snippets, "hello.js", "console.log('hello');")
    .expect("writable");

  let done = Installed::Done {
    loaded: true,
    scripts: vec!["hello.js".to_owned()],
  };
  assert_eq!(desk.install("hello.js", false).expect("installs"), done);
  assert_eq!(
    fs::read_to_string(scripts.join("hello.js")).expect("copied"),
    "console.log('hello');"
  );

  desk
    .write(Place::Snippets, "hello.js", "console.log('again');")
    .expect("writable");
  assert_eq!(desk.install("hello.js", false).expect("asks first"), Installed::Exists);
  assert_eq!(
    fs::read_to_string(scripts.join("hello.js")).expect("untouched"),
    "console.log('hello');"
  );
  assert_eq!(desk.install("hello.js", true).expect("replaces"), done);
  assert_eq!(
    fs::read_to_string(scripts.join("hello.js")).expect("replaced"),
    "console.log('again');"
  );

  desk.write(Place::Snippets, "broken.js", "return 1;").expect("writable");
  let Installed::Done { loaded, .. } = desk.install("broken.js", false).expect("copied all the same") else {
    panic!("nothing of that name was there");
  };
  assert!(!loaded, "the reload did not load it");
}

#[test]
fn a_file_is_a_js_file_of_the_folder_or_of_a_folder_in_it_and_nothing_else() {
  let snippets = Snippets::new(folder("names"));
  for name in [
    "",
    ".js",
    "a.txt",
    r"..\a.js",
    "../a.js",
    "sub/../a.js",
    "/a.js",
    "a//b.js",
    r"sub\a.js",
    "a:b.js",
    " a.js",
    "a..js",
    "con?.js",
    ".hidden/a.js",
    "sub/",
  ] {
    assert!(
      matches!(snippets.create(name), Err(SnippetError::Name(_))),
      "{name:?} is not a snippet's name"
    );
  }
  snippets.create("b.js").expect("a new name");
  snippets.create("A.js").expect("a new name");
  assert!(matches!(snippets.create("b.js"), Err(SnippetError::Exists(_))));
  fs::write(snippets.dir().join("notes.txt"), "not a snippet").expect("writable");
  assert_eq!(snippets.list().expect("readable"), ["A.js", "b.js"]);

  assert!(matches!(snippets.rename("A.js", "b.js"), Err(SnippetError::Exists(_))));
  snippets.rename("A.js", "a.js").expect("a change of case is no clash");
  snippets.rename("a.js", "c.js").expect("a free name");
  snippets.delete("b.js").expect("it is there");
  assert_eq!(snippets.list().expect("readable"), ["c.js"]);

  snippets.create("racing/track/layout.js").expect("its folders are made");
  snippets
    .write("racing/main.js", "import './track/layout.js';")
    .expect("writable");
  assert_eq!(
    snippets.list().expect("readable"),
    ["c.js", "racing/main.js", "racing/track/layout.js"]
  );
  snippets
    .rename("racing/track/layout.js", "racing/layout.js")
    .expect("moved up");
  let (files, folders) = snippets.tree().expect("readable");
  assert_eq!(files, ["c.js", "racing/layout.js", "racing/main.js"]);
  assert_eq!(folders, ["racing", "racing/track"], "a folder left empty stays");

  snippets.create_folder("racing/audio").expect("an empty folder");
  assert!(matches!(
    snippets.create_folder("racing/audio"),
    Err(SnippetError::Exists(_))
  ));
  for bad in ["", "../out", "racing/../out", "racing//x", ".hidden"] {
    assert!(
      matches!(snippets.create_folder(bad), Err(SnippetError::Name(_))),
      "{bad:?}"
    );
  }
  snippets.rename_folder("racing/audio", "racing/sound").expect("renamed");
  snippets
    .rename_folder("racing", "drift")
    .expect("renamed with what is in it");
  assert_eq!(snippets.files_in("drift").expect("readable"), 2);
  assert_eq!(snippets.delete_folder("drift").expect("deleted"), 2);
  assert_eq!(
    snippets.tree().expect("readable"),
    (vec!["c.js".to_owned()], Vec::new())
  );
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
fn the_declarations_name_every_command_and_what_a_script_has_beside_them() {
  let text = typings::declarations();
  let members: HashSet<&str> = text
    .lines()
    .filter_map(|line| line.strip_prefix("  ")?.split_once('('))
    .map(|(name, _)| name)
    .collect();
  for native in vi_natives::NATIVES {
    assert!(
      members.contains(vi_js::declare::name(native).as_str()),
      "{} is declared",
      native.name
    );
  }
  assert!(text.contains("  getEntityCoords(entity: Entity | null, alive: boolean): Vector3;"));
  let coords = text
    .find("`GET_ENTITY_COORDS` `0x6C660BB25792A0F9` in ENTITY")
    .expect("its documentation");
  let coords = &text[coords..text[coords..].find("*/").map_or(text.len(), |end| coords + end)];
  assert!(coords.contains("@param entity an entity handle"), "{coords}");
  assert!(coords.contains("@param alive true or false"), "{coords}");
  assert!(coords.contains("@returns a position { x, y, z }"), "{coords}");
  assert!(coords.contains("@confidence "), "{coords}");
  assert!(text.contains("declare function wait(ms: number): Promise<void>;"));
  assert!(text.contains("declare const console: {"));
  let by_hash = text.find("Known only by its hash").expect("some commands have no name");
  assert!(text[by_hash..].contains("@confidence unnamed"));
}
