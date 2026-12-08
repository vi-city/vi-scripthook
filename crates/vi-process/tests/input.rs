use std::time::Instant;

use vi_process::input::{self, MOUSE_BUTTONS};

#[test]
fn a_key_is_found_by_its_name_as_on_it_in_any_case() {
  // Windows' own codes: a letter's and a digit's are its upper-case character, F1 is 0x70, the space bar 0x20.
  assert_eq!(input::key_named("a"), Some(u16::from(b'A')));
  assert_eq!(input::key_named("7"), Some(u16::from(b'7')));
  assert_eq!(input::key_named("F1"), Some(0x70));
  assert_eq!(input::key_named("f6"), Some(0x75));
  assert_eq!(input::key_named("F24"), Some(0x87));
  assert_eq!(input::key_named(" Space "), Some(0x20));
  assert_eq!(input::key_named("PageDown"), Some(0x22));
  // The number pad's 7 is 0x67, the left Shift 0xA0, the key of the minus sign 0xBD.
  assert_eq!(input::key_named("Num7"), Some(0x67));
  assert_eq!(input::key_named("LShift"), Some(0xA0));
  assert_eq!(input::key_named("Minus"), Some(0xBD));
}

#[test]
fn a_mouse_button_is_named_by_its_number_and_is_a_key_to_windows() {
  // Windows' codes of the five buttons: left, right, the wheel pressed, back, forward.
  let codes = [0x01, 0x02, 0x04, 0x05, 0x06];
  for (number, code) in (1..).zip(codes) {
    assert_eq!(input::key_named(&format!("Mouse{number}")), Some(code));
  }
  assert_eq!(MOUSE_BUTTONS.map(|button| button.code()), codes);
}

#[test]
fn a_name_that_is_no_key_is_none() {
  for name in [
    "", "F0", "F25", "Hyper", "ab", "!", "Mouse0", "Mouse6", "Num10", "Mouse",
  ] {
    assert_eq!(input::key_named(name), None, "{name:?}");
  }
}

#[test]
fn asking_which_keys_are_held_is_quick_enough_to_do_a_few_times_a_second() {
  let began = Instant::now();
  let rounds = 100;
  for _ in 0..rounds {
    assert!(input::keys_down().iter().all(|key| (1..input::KEY_CODES).contains(key)));
  }
  let each = began.elapsed() / rounds;
  // About a tenth of a millisecond on its own; the bound leaves room for a machine busy with other tests.
  assert!(each.as_millis() < 2, "one asking took {each:?}");
}
