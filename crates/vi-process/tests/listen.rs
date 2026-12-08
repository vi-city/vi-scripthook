use vi_process::listen::{self, Event, ListenError};

// Windows' numbers of the messages a window is sent.
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_PAINT: u32 = 0x000F;

fn key(code: u16, down: bool) -> Option<Event> {
  Some(Event::Key { code, down })
}

#[test]
fn a_message_of_a_key_or_a_mouse_button_tells_which_and_whether_it_went_down() {
  assert_eq!(listen::of_message(WM_KEYDOWN, 0x75, 0), key(0x75, true));
  assert_eq!(listen::of_message(WM_KEYUP, 0x75, 0), key(0x75, false));
  // Alt and what is pressed with it come as "system" keys.
  assert_eq!(listen::of_message(WM_SYSKEYDOWN, 0x12, 0), key(0x12, true));
  assert_eq!(listen::of_message(WM_LBUTTONDOWN, 0, 0), key(0x01, true));
  assert_eq!(listen::of_message(WM_RBUTTONUP, 0, 0), key(0x02, false));
  // The fourth and the fifth button say which they are in the upper half of the first number.
  assert_eq!(listen::of_message(WM_XBUTTONDOWN, 1 << 16, 0), key(0x05, true));
  assert_eq!(listen::of_message(WM_XBUTTONDOWN, 2 << 16, 0), key(0x06, true));
  assert_eq!(listen::of_message(WM_XBUTTONDOWN, 3 << 16, 0), None);
  assert_eq!(listen::of_message(WM_PAINT, 0, 0), None);
}

#[test]
fn the_wheel_is_told_in_notches_and_the_pointer_by_how_far_it_moved() {
  // One notch is 120, in the upper half of the first number; toward the person it is below zero.
  assert_eq!(listen::of_message(WM_MOUSEWHEEL, 120 << 16, 0), Some(Event::Wheel(1.0)));
  let toward = (-60i16 as u16 as usize) << 16;
  assert_eq!(listen::of_message(WM_MOUSEWHEEL, toward, 0), Some(Event::Wheel(-0.5)));

  // x in the lower half of the second number, y in the upper: the first message only says where the pointer is.
  let at = |x: i16, y: i16| ((y as u16 as isize) << 16) | (x as u16 as isize);
  assert_eq!(listen::of_message(WM_MOUSEMOVE, 0, at(100, 50)), None);
  assert_eq!(
    listen::of_message(WM_MOUSEMOVE, 0, at(112, 47)),
    Some(Event::Moved { x: 12, y: -3 })
  );
  assert_eq!(
    listen::of_message(WM_MOUSEMOVE, 0, at(112, 47)),
    None,
    "it did not move"
  );
  assert_eq!(
    listen::of_message(WM_MOUSEMOVE, 0, at(-8, 47)),
    Some(Event::Moved { x: -120, y: 0 }),
    "left of the window, while the mouse is captured"
  );
}

#[test]
fn what_is_typed_is_told_a_character_at_a_time_and_a_key_is_no_character() {
  assert_eq!(listen::of_message(WM_CHAR, 'ї' as usize, 0), Some(Event::Typed('ї')));
  // A character beyond the first 65 536 takes two messages.
  let mut units = [0u16; 2];
  '😀'.encode_utf16(&mut units);
  assert_eq!(listen::of_message(WM_CHAR, usize::from(units[0]), 0), None);
  assert_eq!(
    listen::of_message(WM_CHAR, usize::from(units[1]), 0),
    Some(Event::Typed('😀'))
  );
  // Enter and Backspace are typed as control characters: they are keys here.
  assert_eq!(listen::of_message(WM_CHAR, 0x0D, 0), None);
  assert_eq!(listen::of_message(WM_CHAR, 0x08, 0), None);
}

#[test]
fn raw_input_of_a_mouse_tells_its_buttons_its_wheel_and_how_far_it_moved() {
  // Left down (0x1), right up (0x8), fifth down (0x100), the wheel (0x400) one notch toward the person.
  let flags = 0x0001 | 0x0008 | 0x0100 | 0x0400;
  let events = listen::of_raw_mouse(flags, -120i16 as u16, (5, -2), true);
  let expected = [
    Event::Key { code: 0x01, down: true },
    Event::Key {
      code: 0x02,
      down: false,
    },
    Event::Key { code: 0x06, down: true },
    Event::Wheel(-1.0),
    Event::Moved { x: 5, y: -2 },
  ];
  assert_eq!(events, expected);
  assert_eq!(listen::of_raw_mouse(0, 0, (0, 0), true), []);
  assert_eq!(
    listen::of_raw_mouse(0, 0, (900, 500), false),
    [],
    "a position, as a tablet gives, is no motion"
  );
}

#[test]
fn raw_input_of_a_keyboard_tells_the_key_and_leaves_out_what_is_none() {
  assert_eq!(listen::of_raw_key(0x41, 0), key(0x41, true));
  assert_eq!(listen::of_raw_key(0x41, 1), key(0x41, false));
  // With the bit of an extended key set too.
  assert_eq!(listen::of_raw_key(0x25, 2 | 1), key(0x25, false));
  assert_eq!(listen::of_raw_key(0xFF, 0), None);
  assert_eq!(listen::of_raw_key(0, 0), None);
}

#[test]
fn a_process_with_no_window_has_nothing_to_listen_at() {
  assert!(matches!(listen::start(), Err(ListenError::NoWindow)));
  assert_eq!(listen::take(), []);
}
