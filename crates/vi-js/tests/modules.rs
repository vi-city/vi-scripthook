use std::{
  fs,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use vi_js::{Engine, Folder, Folders};

/// A scripts folder of the test's own, with `files` in it: paths from the scripts folder, and their text.
fn scripts(test: &str, files: &[(&str, &str)]) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("modules").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  for (path, text) in files {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().expect("a file has a folder")).expect("the folder can be made");
    fs::write(&path, text).expect("the file can be written");
  }
  dir
}

/// The scripts of `dir`, loaded, and the names of those that loaded.
fn load(dir: &Path) -> (Engine, Vec<String>) {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let loaded = engine.run_dir(dir, Instant::now()).expect("the folder is readable");
  (engine, loaded)
}

/// What `code`, run on request, comes to.
fn run(engine: &Engine, code: &str) -> Result<String, String> {
  let id = engine.eval(code, None, Instant::now()).map_err(|error| error.0)?;
  engine.eval_result(id).expect("it finished at once")
}

#[test]
fn a_script_is_a_folder_whose_main_imports_the_files_of_its_folder_at_any_depth() {
  let dir = scripts(
    "folder",
    &[
      (
        "racing/main.js",
        "import { laps } from './track/layout.js'; export function total() { return laps * 2; }",
      ),
      (
        "racing/track/layout.js",
        "import { three } from '../util/numbers.js'; export const laps = three;",
      ),
      ("racing/util/numbers.js", "export const three = 3;"),
      ("hello.js", "export function hello() { return 'hello'; }"),
      ("notes/readme.txt", "a folder without main.js is no script"),
    ],
  );
  let (engine, loaded) = load(&dir);
  assert_eq!(loaded, ["hello.js", "racing"]);
  assert_eq!(
    run(&engine, "return (await import('script:racing')).total();"),
    Ok("6".to_owned())
  );
  assert_eq!(
    run(&engine, "return (await import('script:hello')).hello();"),
    Ok("\"hello\"".to_owned())
  );
}

#[test]
fn a_script_imports_only_from_its_own_folder_and_names_other_scripts() {
  let dir = scripts(
    "outside",
    &[
      ("escapes/main.js", "import { x } from '../shared/x.js';"),
      ("shared/x.js", "export const x = 1;"),
      ("bare/main.js", "import lodash from 'lodash';"),
      ("noending/main.js", "import { x } from './x';"),
      ("noending/x.js", "export const x = 1;"),
      ("fine/main.js", "export function ok() { return true; }"),
    ],
  );
  let (_engine, loaded) = load(&dir);
  assert_eq!(loaded, ["fine"]);
}

#[test]
fn a_script_another_imports_is_loaded_first_whatever_its_name() {
  let dir = scripts(
    "order",
    &[
      (
        "a-hud/main.js",
        "import { lap } from 'script:z-racing'; export function shown() { return `lap ${lap(2)}`; }",
      ),
      ("z-racing/main.js", "export function lap(n) { return n + 1; }"),
    ],
  );
  let (engine, loaded) = load(&dir);
  assert_eq!(loaded, ["a-hud", "z-racing"]);
  assert_eq!(
    run(&engine, "return (await import('script:a-hud')).shown();"),
    Ok("\"lap 3\"".to_owned())
  );
}

#[test]
fn scripts_that_import_each_other_load_neither() {
  let dir = scripts(
    "circle",
    &[
      ("one/main.js", "import { b } from 'script:two'; export function a() {}"),
      ("two/main.js", "import { a } from 'script:one'; export function b() {}"),
      (
        "three/main.js",
        "import { gone } from 'script:missing'; export function c() {}",
      ),
      ("four/main.js", "export function d() {}"),
    ],
  );
  let (_engine, loaded) = load(&dir);
  assert_eq!(loaded, ["four"]);
}

#[test]
fn what_crosses_between_scripts_is_a_copy_of_data_and_only_that() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let now = Instant::now();
  let store = "
    const kept = { laps: [1, 2] };
    export function get() { return kept; }
    export function change(given) { given.laps.push(99); return given.laps.length; }
    export function later() { return Promise.resolve(1); }
    export function apply(f) { return f(); }
    export function big() { return 2n ** 40n; }
  ";
  engine.run("store.js", store, now).expect("the script loads");
  let call = |code: &str| run(&engine, &format!("const s = await import('script:store'); {code}"));

  assert_eq!(
    call("const mine = { laps: [1] }; s.change(mine); return mine.laps.length;"),
    Ok("1".to_owned()),
    "the callee changes its copy"
  );
  assert_eq!(
    call("const got = s.get(); got.laps.push(3); return s.get().laps.length;"),
    Ok("2".to_owned()),
    "the caller changes its copy"
  );
  assert_eq!(call("return s.big();"), Ok("\"1099511627776n\"".to_owned()));
  for refused in ["return s.later();", "return s.apply(() => 1);"] {
    let thrown = call(refused).expect_err("it cannot cross");
    assert!(thrown.contains("only data can"), "{refused}: {thrown}");
  }
}

#[test]
fn a_call_may_go_on_through_several_scripts() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let now = Instant::now();
  engine
    .run("ping.js", "export function hit() { return 'ping'; }", now)
    .expect("loads");
  engine
    .run(
      "pong.js",
      "import { hit } from 'script:ping'; export function back() { return `${hit()} pong`; }",
      now,
    )
    .expect("loads");
  // Code run on request calls pong, which calls ping.
  assert_eq!(
    run(&engine, "return (await import('script:pong')).back();"),
    Ok("\"ping pong\"".to_owned())
  );
}

#[test]
fn a_script_that_takes_too_much_memory_fails_alone() {
  let engine = Engine::new(Duration::from_millis(2000)).expect("the engine starts");
  let now = Instant::now();
  let greedy = engine.run("greedy.js", "globalThis.kept = 'x'.repeat(100 << 20);", now);
  assert!(greedy.is_err(), "100 MB is over the limit");
  engine
    .run(
      "modest.js",
      "export function size() { return 'x'.repeat(1 << 20).length; }",
      now,
    )
    .expect("loads");
  assert_eq!(
    run(&engine, "return (await import('script:modest')).size();"),
    Ok("1048576".to_owned())
  );
}

#[test]
fn a_script_turned_off_is_not_loaded_until_it_is_turned_on() {
  let dir = scripts(
    "turned-off",
    &[
      ("racing/main.js", "export function lap() { return 1; }"),
      (
        "hud.js",
        "import { lap } from 'script:racing'; export function shown() { return lap(); }",
      ),
      ("other.js", "export function fine() { return true; }"),
    ],
  );
  vi_js::turned_off::set(&dir, "racing", true).expect("the list can be written");
  let (engine, loaded) = load(&dir);
  assert_eq!(loaded, ["other.js"], "hud imports racing, which is off");

  vi_js::turned_off::set(&dir, "racing", false).expect("the list can be written");
  assert!(
    !dir.join(vi_js::turned_off::FILE).exists(),
    "nothing is off, so no list"
  );
  engine.reload_script("racing", Instant::now()).expect("it loads");
  engine.reload_script("hud.js", Instant::now()).expect("it loads now");
  assert_eq!(engine.loaded(), ["hud.js", "other.js", "racing"]);
  assert_eq!(
    run(&engine, "return (await import('script:hud')).shown();"),
    Ok("1".to_owned())
  );

  assert!(engine.unload("racing"));
  assert!(!engine.unload("racing"), "it is gone already");
  let thrown = run(&engine, "return (await import('script:hud')).shown();").expect_err("racing is gone");
  assert!(thrown.contains("racing is not loaded"), "{thrown}");

  fs::write(dir.join("racing/main.js"), "export function lap() { return 2; }").expect("writable");
  engine.reload_script("racing", Instant::now()).expect("it loads again");
  assert_eq!(
    run(&engine, "return (await import('script:hud')).shown();"),
    Ok("2".to_owned()),
    "hud calls the new racing without a reload of its own"
  );
}

#[test]
fn a_line_a_script_writes_in_a_call_from_another_says_from_which() {
  use std::{io, sync::Arc};

  #[derive(Clone, Default)]
  struct Lines(Arc<parking_lot::Mutex<Vec<u8>>>);
  impl io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
      self.0.lock().extend_from_slice(bytes);
      Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
      Ok(())
    }
  }

  let lines = Lines::default();
  let written = lines.clone();
  let subscriber = tracing_subscriber::fmt()
    .with_writer(move || written.clone())
    .with_ansi(false)
    .finish();
  tracing::subscriber::with_default(subscriber, || {
    let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
    let now = Instant::now();
    engine
      .run(
        "one.js",
        "console.log('own turn'); export function test() { console.log('called'); }",
        now,
      )
      .expect("loads");
    engine
      .run("two.js", "import { test } from 'script:one'; test();", now)
      .expect("loads");
  });
  let text = String::from_utf8(lines.0.lock().clone()).expect("text");
  let own = text
    .lines()
    .find(|line| line.contains("own turn"))
    .expect("the script wrote");
  assert!(own.contains("script=one.js") && !own.contains("from="), "{own}");
  let called = text
    .lines()
    .find(|line| line.contains("called"))
    .expect("the call wrote");
  assert!(
    called.contains("script=one.js") && called.contains("from=two.js"),
    "{called}"
  );
}

#[test]
fn code_run_on_request_imports_scripts_as_a_script_does() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let now = Instant::now();
  let racing = "export function lap() { return 3; } export default function name() { return 'racing'; }";
  engine.run("racing.js", racing, now).expect("loads");
  assert_eq!(
    run(&engine, "import { lap } from \"script:racing\";\n\nreturn lap();"),
    Ok("3".to_owned())
  );
  assert_eq!(
    run(
      &engine,
      "import name, { lap as l } from 'script:racing'\nreturn `${name()} ${l()}`;"
    ),
    Ok("\"racing 3\"".to_owned())
  );
  assert_eq!(
    run(
      &engine,
      "  import * as all from 'script:racing';\nreturn Object.keys(all).sort().join();"
    ),
    Ok("\"default,lap\"".to_owned())
  );
  assert_eq!(run(&engine, "import 'script:racing';\nreturn 1;"), Ok("1".to_owned()));
  // The lines are kept: an error is on the line of the code as written.
  let thrown = run(&engine, "import { lap } from 'script:racing';\n\nnull.x;").expect_err("it throws");
  assert!(thrown.contains("<input>:5"), "{thrown}");
}

/// Two folders of scripts and one that is not there: `hud.js` is in both, and the second gives `noclip` and `hud`
/// only.
fn several(test: &str) -> Folders {
  let mine = scripts(
    &format!("{test}/mine"),
    &[
      ("hud.js", "export const from = () => 'mine';"),
      (
        "racing/main.js",
        "import { from } from 'script:noclip'; export const flies = () => from();",
      ),
    ],
  );
  let theirs = scripts(
    &format!("{test}/theirs"),
    &[
      ("hud.js", "export const from = () => 'theirs';"),
      ("noclip/main.js", "export const from = () => 'theirs';"),
      ("unwanted.js", "export const from = () => 'left out';"),
      ("README.md", "a repository of scripts is a folder as it is"),
    ],
  );
  let folder = |dir: PathBuf, only: Option<&[&str]>| Folder {
    dir,
    only: only.map(|names| names.iter().map(|name| (*name).to_owned()).collect()),
  };
  Folders {
    folders: vec![
      folder(mine.clone(), None),
      folder(theirs, Some(&["noclip", "hud"])),
      folder(mine.join("not-there"), None),
    ],
    off_dir: mine,
  }
}

#[test]
fn scripts_come_from_several_folders_and_a_name_is_the_first_folders() {
  let folders = several("several");

  let listing = folders.scripts();
  let listed: Vec<(&str, bool)> = listing
    .scripts
    .iter()
    .map(|script| (script.name.as_str(), script.shadowed_by.is_some()))
    .collect();
  assert_eq!(
    listed,
    [
      ("hud.js", false),
      ("racing", false),
      ("hud.js", true),
      ("noclip", false)
    ],
    "what `only` leaves out is not listed, and the second hud.js is the first one's shadow"
  );
  assert_eq!(
    listing.unread.len(),
    1,
    "the folder that is not there, and the rest still listed"
  );

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let loaded = engine
    .run_folders(&folders, Instant::now())
    .expect("the list of scripts off is readable");
  assert_eq!(loaded, ["hud.js", "noclip", "racing"]);
  assert_eq!(
    run(&engine, "return (await import('script:hud')).from();"),
    Ok("\"mine\"".to_owned())
  );
  // A script of one folder imports a script of another, loaded before it though it is listed after.
  assert_eq!(
    run(&engine, "return (await import('script:racing')).flies();"),
    Ok("\"theirs\"".to_owned())
  );
}

#[test]
fn one_list_turns_off_the_scripts_of_every_folder() {
  let folders = several("several-off");
  vi_js::turned_off::set(&folders.off_dir, "noclip", true).expect("the list can be written");
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");

  let loaded = engine.run_folders(&folders, Instant::now()).expect("readable");

  assert_eq!(
    loaded,
    ["hud.js"],
    "racing imports what is turned off, and does not load"
  );
  vi_js::turned_off::set(&folders.off_dir, "noclip", false).expect("the list can be written");
  engine
    .reload_script("noclip", Instant::now())
    .expect("found in its folder");
  assert_eq!(engine.loaded(), ["hud.js", "noclip"]);
}
