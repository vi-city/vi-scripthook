//! `unsafe`: the keyboard, the mouse and the foreground window through FFI.

#![allow(unsafe_code)]

use windows_sys::Win32::{
  Foundation::POINT,
  Graphics::Gdi::ScreenToClient,
  System::Threading::GetCurrentProcessId,
  UI::{
    Input::KeyboardAndMouse::{
      GetAsyncKeyState, VK_ADD, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DECIMAL, VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END,
      VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LBUTTON, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_MBUTTON, VK_MENU,
      VK_MULTIPLY, VK_NEXT, VK_NUMLOCK, VK_NUMPAD0, VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6,
      VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS, VK_PAUSE, VK_PRIOR, VK_RBUTTON, VK_RCONTROL,
      VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_SCROLL, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_SUBTRACT, VK_TAB, VK_UP,
      VK_XBUTTON1, VK_XBUTTON2,
    },
    WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId},
  },
};

/// The key codes Windows has: a code is below this.
pub const KEY_CODES: u16 = 256;

/// A button of the mouse. `Mouse1` to `Mouse5` by name, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
  Left,
  Right,
  /// The wheel, pressed.
  Middle,
  Back,
  Forward,
}

pub const MOUSE_BUTTONS: [MouseButton; 5] = [
  MouseButton::Left,
  MouseButton::Right,
  MouseButton::Middle,
  MouseButton::Back,
  MouseButton::Forward,
];

impl MouseButton {
  /// The key code Windows gives the button: a mouse button is held and let go as a key is.
  pub fn code(self) -> u16 {
    match self {
      MouseButton::Left => VK_LBUTTON,
      MouseButton::Right => VK_RBUTTON,
      MouseButton::Middle => VK_MBUTTON,
      MouseButton::Back => VK_XBUTTON1,
      MouseButton::Forward => VK_XBUTTON2,
    }
  }
}

/// The keys named by a word, as written on them. The signs are named by what a keyboard with the American layout
/// has on them: another layout has other signs on the same keys.
const NAMED: [(&str, u16); 45] = [
  ("space", VK_SPACE),
  ("enter", VK_RETURN),
  ("escape", VK_ESCAPE),
  ("tab", VK_TAB),
  ("backspace", VK_BACK),
  ("shift", VK_SHIFT),
  ("ctrl", VK_CONTROL),
  ("alt", VK_MENU),
  ("lshift", VK_LSHIFT),
  ("rshift", VK_RSHIFT),
  ("lctrl", VK_LCONTROL),
  ("rctrl", VK_RCONTROL),
  ("lalt", VK_LMENU),
  ("ralt", VK_RMENU),
  ("up", VK_UP),
  ("down", VK_DOWN),
  ("left", VK_LEFT),
  ("right", VK_RIGHT),
  ("insert", VK_INSERT),
  ("delete", VK_DELETE),
  ("home", VK_HOME),
  ("end", VK_END),
  ("pageup", VK_PRIOR),
  ("pagedown", VK_NEXT),
  ("capslock", VK_CAPITAL),
  ("numlock", VK_NUMLOCK),
  ("scrolllock", VK_SCROLL),
  ("pause", VK_PAUSE),
  ("printscreen", VK_SNAPSHOT),
  ("numadd", VK_ADD),
  ("numsubtract", VK_SUBTRACT),
  ("nummultiply", VK_MULTIPLY),
  ("numdivide", VK_DIVIDE),
  ("numdecimal", VK_DECIMAL),
  ("minus", VK_OEM_MINUS),
  ("equals", VK_OEM_PLUS),
  ("comma", VK_OEM_COMMA),
  ("period", VK_OEM_PERIOD),
  ("slash", VK_OEM_2),
  ("semicolon", VK_OEM_1),
  ("quote", VK_OEM_7),
  ("leftbracket", VK_OEM_4),
  ("rightbracket", VK_OEM_6),
  ("backslash", VK_OEM_5),
  ("backquote", VK_OEM_3),
];

/// The key code of the function key `number`, 1 for F1. Windows numbers F1 to F24 in a row.
pub fn function_key(number: u8) -> u16 {
  VK_F1 + u16::from(number.saturating_sub(1))
}

/// The key code of the key or the mouse button named as on it, in any case: `F6`, `A`, `7`, `Space`, `Num7`,
/// `Mouse1`. `None` for a name that is neither.
pub fn key_named(name: &str) -> Option<u16> {
  let name = name.trim().to_ascii_lowercase();
  // A letter's or a digit's code is its upper-case character.
  if let [character] = name.as_bytes()
    && character.is_ascii_alphanumeric()
  {
    return Some(u16::from(character.to_ascii_uppercase()));
  }
  let numbered = |prefix: &str| name.strip_prefix(prefix).and_then(|number| number.parse::<u8>().ok());
  if let Some(number) = numbered("f")
    && (1..=24).contains(&number)
  {
    return Some(function_key(number));
  }
  if let Some(number) = numbered("num")
    && number <= 9
  {
    return Some(VK_NUMPAD0 + u16::from(number));
  }
  if let Some(number) = numbered("mouse")
    && let Some(button) = MOUSE_BUTTONS.get(usize::from(number).wrapping_sub(1))
  {
    return Some(button.code());
  }
  NAMED.iter().find(|(named, _)| *named == name).map(|(_, key)| *key)
}

/// Whether the key or the mouse button is held right now, in whatever program has the keyboard.
pub fn is_key_down(virtual_key: u16) -> bool {
  // SAFETY: takes a key code and returns its state; any code is allowed.
  let state = unsafe { GetAsyncKeyState(i32::from(virtual_key)) };
  // The top bit is "down now"; the low bit is a leftover of older Windows.
  state < 0
}

/// The codes of the keys and the mouse buttons held right now, in whatever program has the keyboard.
pub fn keys_down() -> Vec<u16> {
  (1..KEY_CODES).filter(|key| is_key_down(*key)).collect()
}

/// Whether the window the person is typing into belongs to this process.
pub fn has_foreground_window() -> bool {
  let mut owner = 0;
  // SAFETY: the window handle comes from Windows this instant, and a stale or null one only leaves `owner` zero.
  unsafe {
    GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
    owner != 0 && owner == GetCurrentProcessId()
  }
}

/// Where the pointer is in the window in front, in pixels from the top left of what the window shows. `None` when
/// that window is not this process's, or Windows does not say.
pub fn pointer() -> Option<(i32, i32)> {
  if !has_foreground_window() {
    return None;
  }
  let mut at = POINT { x: 0, y: 0 };
  // SAFETY: `at` is written by the first call and rewritten by the second; a window that went away between the
  // calls makes the second fail, which is told.
  let known = unsafe { GetCursorPos(&mut at) != 0 && ScreenToClient(GetForegroundWindow(), &mut at) != 0 };
  known.then_some((at.x, at.y))
}
