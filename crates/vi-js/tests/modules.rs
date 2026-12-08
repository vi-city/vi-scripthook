use std::{
  fs,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use vi_js::Engine;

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
  let id = engine.eval(code, Instant::now()).map_err(|error| error.0)?;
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
