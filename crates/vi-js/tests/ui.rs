use std::{
  fs,
  path::{Path, PathBuf},
  time::{Duration, Instant},
};

use parking_lot::{Mutex, MutexGuard};
use vi_js::{Engine, ui};

/// What the scripts asked of the stand-in for what draws documents, in order.
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The scripts of every test here ask the same stand-in: a test has it to itself while it runs.
static ALONE: Mutex<()> = Mutex::new(());

fn note(asked: String) {
  ASKED.lock().push(asked);
}

/// An engine whose scripts' documents go to the stand-in, for as long as the guard is kept.
fn engine() -> (Engine, MutexGuard<'static, ()>) {
  let alone = ALONE.lock();
  // Set by whichever test runs first, to the same stand-in.
  let _ = ui::set_host(ui::Host {
    load: |document, file| note(format!("load {document} {}", file.display())),
    close: |document| note(format!("close {document}")),
    show: |document, visible| note(format!("show {document} {visible}")),
    set_content: |document, id, rml| note(format!("content {document} {id} {rml}")),
    set_class: |document, id, class, on| note(format!("class {document} {id} {class} {on}")),
    set_style: |document, id, property, value| note(format!("style {document} {id} {property} {value}")),
    load_font: |file| note(format!("font {}", file.display())),
  });
  ASKED.lock().clear();
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  (engine, alone)
}

fn run(engine: &Engine, source: &str) -> Result<String, String> {
  let id = engine.eval(source, None, Instant::now()).expect("the code compiles");
  engine.eval_result(id).expect("it finished at once")
}

/// A document's file in a folder of the test's own, by its full path as a script writes it.
fn document(test: &str) -> (PathBuf, String) {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui").join(test);
  fs::create_dir_all(&dir).expect("a folder for the test");
  let file = dir.join("menu.rml");
  fs::write(&file, "<rml><body/></rml>").expect("the document's file");
  let written = file.display().to_string().replace('\\', "/");
  (file, written)
}

#[test]
fn a_script_loads_a_document_and_changes_it_by_the_number_it_was_given() {
  let (engine, _alone) = engine();
  let (_, written) = document("changes");
  let source = format!(
    "const menu = ui.load('{written}'); ui.setContent(menu, 'clock', '<b>12:00</b>'); \
     ui.setClass(menu, 'row', 'selected', true); ui.setStyle(menu, 'row', 'left', '12px'); ui.show(menu, false); \
     ui.close(menu); return typeof menu"
  );
  assert_eq!(run(&engine, &source), Ok("\"number\"".to_owned()));

  let asked = ASKED.lock().clone();
  let number = asked[0].split(' ').nth(1).expect("the document's number").to_owned();
  assert_eq!(
    asked,
    [
      format!("load {number} {written}"),
      format!("content {number} clock <b>12:00</b>"),
      format!("class {number} row selected true"),
      format!("style {number} row left 12px"),
      format!("show {number} false"),
      format!("close {number}"),
    ]
  );
}

#[test]
fn what_is_no_document_of_the_script_throws_and_asks_nothing() {
  let (engine, _alone) = engine();
  let thrown = run(&engine, "ui.setContent(987654, 'clock', 'x')").expect_err("no such document");
  assert!(
    thrown.contains("987654 is no document this script has open"),
    "{thrown}"
  );
  let thrown = run(&engine, "ui.load('menu.rml')").expect_err("no folder to look in");
  assert!(thrown.contains("names a file by its full path"), "{thrown}");
  let thrown = run(&engine, "ui.load('C:/no/such/menu.rml')").expect_err("no such file");
  assert!(thrown.contains("there is no file"), "{thrown}");
  assert!(ASKED.lock().is_empty(), "{:?}", ASKED.lock());

  let (_, written) = document("closed");
  let source = format!("const menu = ui.load('{written}'); ui.close(menu); ui.show(menu, true)");
  let thrown = run(&engine, &source).expect_err("the document is closed");
  assert!(thrown.contains("is no document this script has open"), "{thrown}");
}

#[test]
fn a_script_brings_a_font_as_a_file_and_one_that_is_not_there_throws() {
  let (engine, _alone) = engine();
  let (_, written) = document("font");
  let font = written.replace("menu.rml", "menu.ttf");
  fs::write(&font, "not read here: the host reads it").expect("the font's file");
  run(&engine, &format!("ui.loadFont('{font}')")).expect("the file is there");
  assert_eq!(*ASKED.lock(), [format!("font {font}")]);

  let thrown = run(&engine, "ui.loadFont('C:/no/such/font.ttf')").expect_err("no such file");
  assert!(thrown.contains("there is no file"), "{thrown}");
  let thrown = run(&engine, "ui.loadFont('font.ttf')").expect_err("no folder to look in");
  assert!(thrown.contains("names a file by its full path"), "{thrown}");
  assert_eq!(ASKED.lock().len(), 1, "{:?}", ASKED.lock());
}

#[test]
fn the_documents_a_script_left_open_are_closed_with_its_engine() {
  let (engine, _alone) = engine();
  let (_, written) = document("left open");
  run(&engine, &format!("ui.load('{written}'); ui.load('{written}')")).expect("both load");
  assert_eq!(ASKED.lock().len(), 2);

  drop(engine);
  let asked = ASKED.lock().clone();
  assert_eq!(asked.len(), 4, "{asked:?}");
  assert!(asked[2..].iter().all(|asked| asked.starts_with("close ")), "{asked:?}");
}

#[test]
fn stopping_a_run_closes_its_documents_and_an_open_document_keeps_its_run_from_being_over() {
  let (engine, _alone) = engine();
  let (_, written) = document("stopped");
  let load = format!("ui.load('{written}')");
  let kept = engine.eval(&load, None, Instant::now()).expect("the code compiles");
  let stopped = engine.eval(&load, None, Instant::now()).expect("the code compiles");
  let number = |run| {
    let loaded = engine
      .eval_result(run)
      .expect("it finished at once")
      .expect("it loaded");
    loaded.parse::<u32>().expect("the document's number")
  };
  let (kept_document, stopped_document) = (number(kept), number(stopped));
  let lasting = |engine: &Engine| engine.runs().iter().map(|run| run.id).collect::<Vec<_>>();
  assert_eq!(
    lasting(&engine),
    [kept, stopped],
    "their code is done, and each has a document open"
  );

  ASKED.lock().clear();
  assert!(engine.stop_run(stopped));
  assert_eq!(*ASKED.lock(), [format!("close {stopped_document}")]);
  assert_eq!(lasting(&engine), [kept]);

  let close = format!("ui.close({kept_document})");
  run(&engine, &close).expect("a run closes what another loaded: they share an engine");
  assert_eq!(
    lasting(&engine),
    Vec::<u32>::new(),
    "with its document closed, the run is over"
  );
}
