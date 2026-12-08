use std::time::{Duration, Instant};

use parking_lot::{Mutex, MutexGuard};
use vi_js::{
  Engine,
  keys::{self, Frame, KeySet},
};

const F6: u16 = 0x75;
const A: u16 = 0x41;
const MOUSE1: u16 = 1;

/// The scripts of every test here are told of the same keyboard: a test has it to itself while it runs.
static KEYBOARD: Mutex<()> = Mutex::new(());

/// A keyboard with F6 and A, a mouse with its first button, and nothing else.
fn named(name: &str) -> Option<u16> {
  match name {
    "F6" => Some(F6),
    "A" => Some(A),
    "Mouse1" => Some(MOUSE1),
    _ => None,
  }
}

fn of(keys: &[u16]) -> KeySet {
  let mut set = KeySet::new();
  keys.iter().for_each(|key| set.insert(*key));
  set
}

/// An engine whose scripts are told `frame`, for as long as the guard is kept.
fn engine(frame: Frame) -> (Engine, MutexGuard<'static, ()>) {
  let alone = KEYBOARD.lock();
  // Set by whichever test runs first, to the same names.
  let _ = keys::set_namer(named);
  keys::set_frame(frame);
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  (engine, alone)
}

fn run(engine: &Engine, source: &str) -> Result<String, String> {
  let id = engine.eval(source, None, Instant::now()).expect("the code compiles");
  engine.eval_result(id).expect("it finished at once")
}

#[test]
fn a_script_asks_of_a_key_or_a_mouse_button_by_its_name() {
  let frame = Frame {
    held: of(&[F6, MOUSE1]),
    pressed: of(&[MOUSE1, A]),
    released: of(&[A]),
    ..Frame::default()
  };
  let (engine, _alone) = engine(frame);
  let asked = "[keys.isDown('F6'), keys.isDown('A'), keys.isDown('Mouse1'), keys.pressed('Mouse1'), \
               keys.pressed('F6'), keys.pressed('A'), keys.released('A'), keys.released('F6')].join(' ')";
  assert_eq!(
    run(&engine, asked),
    Ok("\"true false true true false true true false\"".to_owned())
  );
}

#[test]
fn a_script_is_told_what_was_typed_and_what_the_mouse_did() {
  let frame = Frame {
    typed: "їж".to_owned(),
    wheel: -1.5,
    moved: (12, -3),
    pointer: Some((640, 360)),
    ..Frame::default()
  };
  let (engine, _alone) = engine(frame);
  let asked = "const moved = mouse.moved(), at = mouse.position(); \
               return [keys.typed(), mouse.wheel(), moved.x, moved.y, at.x, at.y].join(' ')";
  assert_eq!(run(&engine, asked), Ok("\"їж -1.5 12 -3 640 360\"".to_owned()));

  keys::set_frame(Frame::default());
  let nothing = "[keys.typed(), mouse.wheel(), mouse.moved().x, mouse.position()].join('|')";
  assert_eq!(
    run(&engine, nothing),
    Ok("\"|0|0|\"".to_owned()),
    "the next frame tells none of it again"
  );
}

#[test]
fn a_name_that_is_no_key_throws_what_a_key_is_named() {
  let (engine, _alone) = engine(Frame::default());
  for asked in [
    "keys.isDown('Hyper')",
    "keys.pressed('Hyper')",
    "keys.released('Hyper')",
  ] {
    let thrown = run(&engine, asked).expect_err("no such key");
    assert!(thrown.contains("\"Hyper\" is no key"), "{thrown}");
    assert!(thrown.contains("F1 to F24"), "{thrown}");
    assert!(thrown.contains("Mouse1 to Mouse5"), "{thrown}");
  }
}

#[test]
fn a_key_set_holds_the_keys_below_256_and_no_other() {
  let set = of(&[0, 63, 64, 255, 256, 9999]);
  assert!([0, 63, 64, 255].iter().all(|key| set.contains(*key)));
  assert!(![1, 65, 254, 256, 9999].iter().any(|key| set.contains(*key)));
}
