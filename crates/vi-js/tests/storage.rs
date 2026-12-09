use std::{
  fs,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use vi_js::Engine;

/// What a script exports here, for the tests to ask it through code run on request.
const ASKED: &str = r#"
  export const get = (key) => localStorage.getItem(key);
  export const set = (key, value) => localStorage.setItem(key, value);
  export const keys = () => Array.from({ length: localStorage.length }, (_, index) => localStorage.key(index));
"#;

/// A scripts folder of the test's own, with `files` in it and nothing kept.
fn scripts(test: &str, files: &[(&str, &str)]) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("storage").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the folder can be made");
  for (name, text) in files {
    fs::write(dir.join(name), text).expect("the file can be written");
  }
  dir
}

fn load(dir: &Path, now: Instant) -> Engine {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  engine.run_dir(dir, now).expect("the folder is readable");
  engine
}

/// What `code`, run on request, comes to, as one line of JSON.
fn run(engine: &Engine, code: &str) -> Result<String, String> {
  let id = engine.eval(code, None, Instant::now()).map_err(|error| error.0)?;
  let value = engine.eval_result(id).expect("it finished at once");
  value.map(|text| text.replace(['\n', ' '], ""))
}

/// What the script `name` has under `key`.
fn kept(engine: &Engine, name: &str, key: &str) -> String {
  let code = format!("(await import('script:{name}')).get('{key}')");
  run(engine, &code).expect("the script answers")
}

#[test]
fn what_a_script_keeps_is_text_under_keys_in_their_order() {
  let dir = scripts("keys", &[]);
  let engine = load(&dir, Instant::now());
  let code = r#"
    localStorage.setItem("b", 2);
    localStorage.setItem("a", { toString: () => "one" });
    localStorage.setItem("c", "three");
    localStorage.removeItem("c");
    localStorage.removeItem("never");
    const kept = {
      length: localStorage.length,
      keys: [localStorage.key(0), localStorage.key(1), localStorage.key(2)],
      values: [localStorage.getItem("a"), localStorage.getItem("b"), localStorage.getItem("c")],
    };
    localStorage.clear();
    let refused = false;
    try { localStorage.lap = 3; } catch (error) { refused = error instanceof TypeError; }
    return { ...kept, cleared: [localStorage.length, localStorage.getItem("a")], refused };
  "#;
  assert_eq!(
    run(&engine, code),
    Ok(r#"{"length":2,"keys":["a","b",null],"values":["one","2",null],"cleared":[0,null],"refused":true}"#.to_owned())
  );
}

#[test]
fn a_script_reads_in_the_next_run_what_it_kept_and_each_script_has_its_own() {
  let dir = scripts("own", &[("first.js", ASKED), ("second.js", ASKED)]);
  let start = Instant::now();
  let engine = load(&dir, start);
  run(&engine, "(await import('script:first')).set('who', 'first')").expect("it is set");
  run(&engine, "(await import('script:second')).set('who', 'second')").expect("it is set");
  run(&engine, "localStorage.setItem('who', 'a run')").expect("it is set");
  assert_eq!(kept(&engine, "first", "who"), r#""first""#);
  drop(engine);

  let engine = load(&dir, start);
  assert_eq!(kept(&engine, "first", "who"), r#""first""#);
  assert_eq!(kept(&engine, "second", "who"), r#""second""#);
  assert_eq!(run(&engine, "localStorage.getItem('who')"), Ok(r#""arun""#.to_owned()));
  assert_eq!(
    run(&engine, "(await import('script:second')).keys()"),
    Ok(r#"["who"]"#.to_owned())
  );
}

#[test]
fn a_script_loaded_again_reads_what_its_engine_before_it_has_not_saved_yet() {
  let dir = scripts("again", &[("counter.js", ASKED)]);
  let start = Instant::now();
  let old = load(&dir, start);
  old.tick(start);
  run(&old, "(await import('script:counter')).set('count', '1')").expect("it is set");
  old.tick(start + Duration::from_millis(10));
  run(&old, "(await import('script:counter')).set('count', '2')").expect("it is set");
  // Less than a second after the last saving: the database has 1.
  old.tick(start + Duration::from_millis(20));

  let new = load(&dir, start);
  assert_eq!(kept(&new, "counter", "count"), r#""2""#);
  drop(old);
  drop(new);
  let later = load(&dir, start);
  assert_eq!(kept(&later, "counter", "count"), r#""2""#);
}

#[test]
fn a_script_keeps_no_more_than_the_limit_and_what_it_had_stays() {
  let dir = scripts("limit", &[]);
  let engine = load(&dir, Instant::now());
  let code = r#"
    const half = "x".repeat(512 * 1024);
    localStorage.setItem("a", half);
    let thrown;
    try { localStorage.setItem("b", half); } catch (error) { thrown = error; }
    localStorage.setItem("a", half.slice(1));
    localStorage.setItem("b", "y".repeat(512 * 1024 - 2));
    return [thrown instanceof DOMException, thrown.name, localStorage.getItem("a").length, localStorage.length];
  "#;
  assert_eq!(
    run(&engine, code),
    Ok(r#"[true,"QuotaExceededError",524287,2]"#.to_owned())
  );
}

#[test]
fn scripts_of_no_folder_keep_nothing_and_are_told_so() {
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let thrown = run(&engine, "localStorage.setItem('a', 'b')").expect_err("it throws");
  assert!(thrown.contains("the scripts are of no folder"), "{thrown}");
}

#[test]
fn a_file_that_is_no_database_is_said_and_left_as_it_is() {
  let dir = scripts("broken", &[("storage.redb", "not a database")]);
  let engine = load(&dir, Instant::now());
  let thrown = run(&engine, "localStorage.getItem('a')").expect_err("it throws");
  assert!(thrown.contains("storage.redb could not be read"), "{thrown}");
  drop(engine);
  let left = fs::read_to_string(dir.join("storage.redb")).expect("the file is there");
  assert_eq!(left, "not a database");
}
