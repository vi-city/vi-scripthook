use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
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

/// The folder code run on request names its files in, as the stand-in answers.
fn of_runs() -> PathBuf {
  Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui")
}

/// An engine with the scripts of `scripts`, whose documents go to the stand-in for as long as the guard is kept.
fn engine_of(scripts: &Path) -> (Engine, MutexGuard<'static, ()>) {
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
    folders: |_scripts| Some(of_runs()),
  });
  ASKED.lock().clear();
  fs::create_dir_all(of_runs()).expect("the folder of code run on request");
  fs::create_dir_all(scripts).expect("the scripts folder");
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  engine
    .run_dir(scripts, Instant::now())
    .expect("the scripts folder is read");
  (engine, alone)
}

/// An engine with no script, for code run on request.
fn engine() -> (Engine, MutexGuard<'static, ()>) {
  engine_of(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui no scripts"))
}

fn run(engine: &Engine, source: &str) -> Result<String, String> {
  let id = engine.eval(source, None, Instant::now()).expect("the code compiles");
  engine.eval_result(id).expect("it finished at once")
}

/// A document's file in a folder of the test's own: as code run on request names it, and as the host is given it.
fn document(test: &str) -> (String, String) {
  let name = format!("{test}/menu.rml");
  let file = of_runs().join(&name);
  fs::create_dir_all(of_runs().join(test)).expect("a folder for the test");
  fs::write(&file, "<rml><body/></rml>").expect("the document's file");
  (name, file.display().to_string())
}

#[test]
fn a_script_loads_a_document_and_changes_it_by_the_number_it_was_given() {
  let (engine, _alone) = engine();
  let (name, given) = document("changes");
  let source = format!(
    "const menu = ui.load('{name}'); ui.setContent(menu, 'clock', '<b>12:00</b>'); \
     ui.setClass(menu, 'row', 'selected', true); ui.setStyle(menu, 'row', 'left', '12px'); ui.show(menu, false); \
     ui.close(menu); return typeof menu"
  );
  assert_eq!(run(&engine, &source), Ok("\"number\"".to_owned()));

  let asked = ASKED.lock().clone();
  let number = asked[0].split(' ').nth(1).expect("the document's number").to_owned();
  assert_eq!(
    asked,
    [
      format!("load {number} {given}"),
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
  let thrown = run(&engine, "ui.load('no such/menu.rml')").expect_err("no such file");
  assert!(thrown.contains("there is no file"), "{thrown}");
  assert!(ASKED.lock().is_empty(), "{:?}", ASKED.lock());

  let (name, _) = document("closed");
  let source = format!("const menu = ui.load('{name}'); ui.close(menu); ui.show(menu, true)");
  let thrown = run(&engine, &source).expect_err("the document is closed");
  assert!(thrown.contains("is no document this script has open"), "{thrown}");
}

#[test]
fn a_file_outside_the_folder_is_refused_whether_it_is_there_or_not() {
  let (engine, _alone) = engine();
  let (_, given) = document("outside");
  let outside = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui beside");
  fs::create_dir_all(&outside).expect("a folder beside the one of code run on request");
  fs::write(outside.join("menu.rml"), "<rml><body/></rml>").expect("a document out there");
  let full = given.replace('\\', "/");
  let asked = [
    format!("ui.load('{full}')"),
    "ui.load('C:/no/such/menu.rml')".to_owned(),
    "ui.load('../ui beside/menu.rml')".to_owned(),
    "ui.load('outside/../../ui beside/menu.rml')".to_owned(),
    "ui.loadFont('../ui beside/menu.rml')".to_owned(),
    "ui.loadFont('//server/share/font.ttf')".to_owned(),
  ];
  for source in asked {
    let thrown = run(&engine, &source).expect_err("it leads out of the folder");
    assert!(thrown.contains("is no path inside the folder"), "{source}: {thrown}");
  }

  // A junction of the folder that leads out of it is followed before the file is taken.
  let junction = of_runs().join("outside").join("leads out");
  // Left by a run before this one: there is nothing to remove the first time.
  let _ = fs::remove_dir(&junction);
  let made = Command::new("cmd")
    .args(["/C", "mklink", "/J"])
    .args([&junction, &outside])
    .output()
    .expect("cmd runs");
  assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
  let thrown = run(&engine, "ui.load('outside/leads out/menu.rml')").expect_err("it leads out by a junction");
  assert!(thrown.contains("is no path inside the folder"), "{thrown}");
  assert!(ASKED.lock().is_empty(), "{:?}", ASKED.lock());
}

#[test]
fn a_script_brings_a_font_as_a_file_and_one_that_is_not_there_throws() {
  let (engine, _alone) = engine();
  document("font");
  let font = of_runs().join("font/menu.ttf");
  fs::write(&font, "not read here: the host reads it").expect("the font's file");
  run(&engine, "ui.loadFont('font/menu.ttf')").expect("the file is there");
  assert_eq!(*ASKED.lock(), [format!("font {}", font.display())]);

  let thrown = run(&engine, "ui.loadFont('font/no such.ttf')").expect_err("no such file");
  assert!(thrown.contains("there is no file"), "{thrown}");
  assert_eq!(ASKED.lock().len(), 1, "{:?}", ASKED.lock());
}

#[test]
fn a_script_that_is_a_folder_names_its_own_files_and_one_that_is_a_file_has_none() {
  let scripts = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ui scripts");
  let menu = scripts.join("menu");
  fs::create_dir_all(menu.join("fonts")).expect("the script's folder");
  fs::write(menu.join("menu.rml"), "<rml><body/></rml>").expect("its document");
  fs::write(menu.join("fonts/own.ttf"), "not read here").expect("its font");
  // The font is asked for a second time only if the path out of the folder threw.
  let main = "ui.load('menu.rml'); ui.loadFont('fonts/own.ttf'); \
              try { ui.load('../alone.js'); } catch { ui.loadFont('fonts/own.ttf'); }";
  fs::write(menu.join("main.js"), main).expect("the script");
  fs::write(scripts.join("alone.js"), "ui.load('menu/menu.rml');").expect("a script that is one file");

  let (_engine, _alone) = engine_of(&scripts);
  let asked = ASKED.lock().clone();
  let font = format!("font {}", menu.join("fonts/own.ttf").display());
  assert_eq!(asked.len(), 3, "{asked:?}");
  assert!(
    asked[0].starts_with("load ") && asked[0].ends_with(&menu.join("menu.rml").display().to_string()),
    "{asked:?}"
  );
  assert_eq!(asked[1..], [font.clone(), font]);
}

#[test]
fn the_documents_a_script_left_open_are_closed_with_its_engine() {
  let (engine, _alone) = engine();
  let (name, _) = document("left open");
  run(&engine, &format!("ui.load('{name}'); ui.load('{name}')")).expect("both load");
  assert_eq!(ASKED.lock().len(), 2);

  drop(engine);
  let asked = ASKED.lock().clone();
  assert_eq!(asked.len(), 4, "{asked:?}");
  assert!(asked[2..].iter().all(|asked| asked.starts_with("close ")), "{asked:?}");
}

#[test]
fn stopping_a_run_closes_its_documents_and_an_open_document_keeps_its_run_from_being_over() {
  let (engine, _alone) = engine();
  let (name, _) = document("stopped");
  let load = format!("ui.load('{name}')");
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
