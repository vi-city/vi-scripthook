//! The keyboard and the mouse as the process's window is given them, an event at a time. Asking for the state of a
//! key once a frame misses a click shorter than a frame, and cannot tell of the wheel, of how far the mouse moved,
//! or of the characters typed: these come as messages to the window's thread, which a hook on that thread reads.
//!
//! `unsafe`: the hook, the windows of the process and raw input, through FFI.

#![allow(unsafe_code)]

use std::{
  ffi::c_void,
  fmt, io, mem, ptr,
  sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering},
};

use parking_lot::Mutex;
use windows_sys::Win32::{
  Foundation::{HWND, LPARAM, LRESULT, WPARAM},
  System::Threading::GetCurrentProcessId,
  UI::{
    Input::{GetRawInputData, RAWINPUT, RAWINPUTHEADER, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE},
    WindowsAndMessaging::{
      CallNextHookEx, EnumWindows, GetWindowThreadProcessId, IsWindowVisible, MSG, PM_REMOVE, SetWindowsHookExW,
      WH_GETMESSAGE, WM_CHAR, WM_INPUT, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
      WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
      WM_XBUTTONDOWN, WM_XBUTTONUP,
    },
  },
};

use crate::input::{MOUSE_BUTTONS, MouseButton};

/// More events than this, waiting to be taken, and the oldest go: nobody is taking them.
const MOST_WAITING: usize = 4096;
/// One notch of a wheel, as Windows counts it.
const WHEEL_NOTCH: f32 = 120.0;

/// In `RAWMOUSE::usButtonFlags`: a bit for each button going down and the next one for it coming up, the five
/// buttons in the order of `MOUSE_BUTTONS`; then the wheel, whose turn is in `usButtonData`.
const RAW_WHEEL: u16 = 0x0400;
/// In `RAWMOUSE::usFlags`: the position is the pointer's, not how far the mouse moved.
const RAW_ABSOLUTE: u16 = 0x0001;
/// In `RAWKEYBOARD::Flags`: the key came up.
const RAW_KEY_UP: u16 = 0x0001;
/// The key code raw input gives for what is no key of its own: a part of a longer scan code.
const RAW_NO_KEY: u16 = 0xFF;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
  /// A key or a mouse button, by Windows' virtual-key code, went down or came up.
  Key {
    code: u16,
    down: bool,
  },
  /// The wheel turned by so many notches: away from the person above zero.
  Wheel(f32),
  /// The mouse moved by so many counts: right and down above zero.
  Moved {
    x: i32,
    y: i32,
  },
  Typed(char),
}

#[derive(Debug)]
pub enum ListenError {
  /// The process has no window yet.
  NoWindow,
  Hook(io::Error),
}

impl fmt::Display for ListenError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      ListenError::NoWindow => f.write_str("the process has no window to listen at yet"),
      ListenError::Hook(error) => write!(f, "the window's messages cannot be listened to: {error}"),
    }
  }
}

impl std::error::Error for ListenError {}

static EVENTS: Mutex<Vec<Event>> = Mutex::new(Vec::new());
/// The hook, kept for the process's life. Zero until there is one.
static HOOK: AtomicUsize = AtomicUsize::new(0);
/// Whether the window is given raw input from the mouse, or from the keyboard: its buttons and keys are then taken
/// from there alone, as the same press also comes as a message of the older kind.
static RAW_MOUSE: AtomicBool = AtomicBool::new(false);
static RAW_KEYBOARD: AtomicBool = AtomicBool::new(false);
/// Where the pointer was at the last message of its moving, to tell how far it moved; `i32::MIN` before the first.
static POINTER_X: AtomicI32 = AtomicI32::new(i32::MIN);
static POINTER_Y: AtomicI32 = AtomicI32::new(i32::MIN);
/// The first half of a character that takes two messages, waiting for the second.
static HALF_TYPED: AtomicU32 = AtomicU32::new(0);

/// Starts listening at the process's window, if it is not listened at yet. The game makes its window some time after
/// the process starts: until then this is `NoWindow`, to be tried again.
pub fn start() -> Result<(), ListenError> {
  if HOOK.load(Ordering::Acquire) != 0 {
    return Ok(());
  }
  let thread = window_thread().ok_or(ListenError::NoWindow)?;
  // SAFETY: the procedure is in this process and of the signature a message hook has; a thread of this process is
  // hooked with no module named, as Windows asks for that case.
  let hook = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(on_message), ptr::null_mut(), thread) };
  if hook.is_null() {
    return Err(ListenError::Hook(io::Error::last_os_error()));
  }
  HOOK.store(hook as usize, Ordering::Release);
  Ok(())
}

/// The events since they were last taken, oldest first. None when the window's thread is adding one this instant:
/// they come with the next taking.
pub fn take() -> Vec<Event> {
  EVENTS
    .try_lock()
    .map(|mut events| mem::take(&mut *events))
    .unwrap_or_default()
}

fn tell(event: Event) {
  let mut events = EVENTS.lock();
  if events.len() >= MOST_WAITING {
    events.remove(0);
  }
  events.push(event);
}

/// The thread of the first visible window of this process.
fn window_thread() -> Option<u32> {
  unsafe extern "system" fn visit(window: HWND, found: LPARAM) -> i32 {
    let mut process = 0;
    // SAFETY: the window is the one Windows is enumerating, and `found` the `u32` `window_thread` passed.
    unsafe {
      let thread = GetWindowThreadProcessId(window, &mut process);
      if process != GetCurrentProcessId() || IsWindowVisible(window) == 0 {
        return 1;
      }
      *(found as *mut u32) = thread;
    }
    0
  }
  let mut thread = 0u32;
  // SAFETY: `visit` is given the address of `thread`, which outlives the call. That it stops the enumeration by
  // returning zero makes the call report a failure, which is none.
  unsafe { EnumWindows(Some(visit), &raw mut thread as LPARAM) };
  (thread != 0).then_some(thread)
}

/// Windows calls this on the window's thread for every message it takes off its queue, before the window has it.
unsafe extern "system" fn on_message(code: i32, removed: WPARAM, message: LPARAM) -> LRESULT {
  // Only a message being taken, not one being looked at: that one comes again.
  if code >= 0 && removed == PM_REMOVE as WPARAM && message != 0 {
    // SAFETY: for this hook Windows passes the address of the message, good for the call.
    let message = unsafe { &*(message as *const MSG) };
    if message.message == WM_INPUT {
      raw(message.lParam);
    } else {
      of_message(message.message, message.wParam, message.lParam)
        .into_iter()
        .for_each(tell);
    }
  }
  // SAFETY: the arguments are those Windows gave, passed on to the hooks after this one.
  unsafe { CallNextHookEx(ptr::null_mut(), code, removed, message) }
}

/// What a message of the older kind tells, when the same is not told by raw input.
pub fn of_message(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
  let raw_mouse = RAW_MOUSE.load(Ordering::Relaxed);
  let raw_keyboard = RAW_KEYBOARD.load(Ordering::Relaxed);
  let high = (wparam >> 16) as u16;
  let button = |button: MouseButton, down: bool| {
    (!raw_mouse).then_some(Event::Key {
      code: button.code(),
      down,
    })
  };
  // The fourth and fifth buttons share their messages, and say which they are.
  let extra = |down: bool| {
    MOUSE_BUTTONS
      .get(2 + usize::from(high))
      .and_then(|extra| button(*extra, down))
  };
  match message {
    WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if !raw_keyboard => Some(Event::Key {
      code: wparam as u16,
      down: matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN),
    }),
    WM_CHAR => typed(wparam as u16),
    WM_LBUTTONDOWN => button(MouseButton::Left, true),
    WM_LBUTTONUP => button(MouseButton::Left, false),
    WM_RBUTTONDOWN => button(MouseButton::Right, true),
    WM_RBUTTONUP => button(MouseButton::Right, false),
    WM_MBUTTONDOWN => button(MouseButton::Middle, true),
    WM_MBUTTONUP => button(MouseButton::Middle, false),
    WM_XBUTTONDOWN => extra(true),
    WM_XBUTTONUP => extra(false),
    WM_MOUSEWHEEL if !raw_mouse => Some(Event::Wheel(f32::from(high as i16) / WHEEL_NOTCH)),
    WM_MOUSEMOVE if !raw_mouse => moved_to(lparam as i16 as i32, (lparam >> 16) as i16 as i32),
    _ => None,
  }
}

/// A character from the units Windows types it in: most take one, some two.
fn typed(unit: u16) -> Option<Event> {
  if (0xD800..0xDC00).contains(&unit) {
    HALF_TYPED.store(u32::from(unit), Ordering::Relaxed);
    return None;
  }
  let first = HALF_TYPED.swap(0, Ordering::Relaxed) as u16;
  let units = if first == 0 { vec![unit] } else { vec![first, unit] };
  let character = char::decode_utf16(units).next()?.ok()?;
  // Enter, Backspace and the like are keys here, not characters.
  (!character.is_control()).then_some(Event::Typed(character))
}

/// How far the pointer moved since the message before, which a window without raw input is all there is to go by.
fn moved_to(x: i32, y: i32) -> Option<Event> {
  let before = (
    POINTER_X.swap(x, Ordering::Relaxed),
    POINTER_Y.swap(y, Ordering::Relaxed),
  );
  if before.0 == i32::MIN {
    return None;
  }
  let moved = (x.saturating_sub(before.0), y.saturating_sub(before.1));
  (moved != (0, 0)).then_some(Event::Moved { x: moved.0, y: moved.1 })
}

/// Reads the raw input a `WM_INPUT` message names, and tells what it holds.
fn raw(input: LPARAM) {
  let mut data: RAWINPUT = unsafe { mem::zeroed() };
  let mut size = mem::size_of::<RAWINPUT>() as u32;
  let header = mem::size_of::<RAWINPUTHEADER>() as u32;
  // SAFETY: `data` is `size` bytes that may be written, enough for a mouse or a keyboard; a larger input, of another
  // kind of device, fails and is left alone. The handle is the one the message came with.
  let read = unsafe {
    GetRawInputData(
      input as *mut c_void,
      RID_INPUT,
      (&raw mut data).cast(),
      &mut size,
      header,
    )
  };
  if read == u32::MAX || read < header {
    return;
  }
  match data.header.dwType {
    RIM_TYPEMOUSE => {
      RAW_MOUSE.store(true, Ordering::Relaxed);
      // SAFETY: the header says the input is a mouse's, so that is the part of the union that was written.
      let mouse = unsafe { data.data.mouse };
      // SAFETY: both ways of reading the buttons are plain numbers over the same bytes.
      let buttons = unsafe { mouse.Anonymous.Anonymous };
      let relative = mouse.usFlags & RAW_ABSOLUTE == 0;
      of_raw_mouse(
        buttons.usButtonFlags,
        buttons.usButtonData,
        (mouse.lLastX, mouse.lLastY),
        relative,
      )
      .into_iter()
      .for_each(tell);
    }
    RIM_TYPEKEYBOARD => {
      RAW_KEYBOARD.store(true, Ordering::Relaxed);
      // SAFETY: the header says the input is a keyboard's, so that is the part of the union that was written.
      let keyboard = unsafe { data.data.keyboard };
      of_raw_key(keyboard.VKey, keyboard.Flags).into_iter().for_each(tell);
    }
    _ => {}
  }
}

/// What one raw input of a mouse tells: its buttons, its wheel, and how far it moved.
pub fn of_raw_mouse(flags: u16, wheel: u16, moved: (i32, i32), relative: bool) -> Vec<Event> {
  let mut events = Vec::new();
  for (at, button) in MOUSE_BUTTONS.iter().enumerate() {
    let (down, up) = (1 << (2 * at), 2 << (2 * at));
    for (bit, down) in [(down, true), (up, false)] {
      if flags & bit != 0 {
        events.push(Event::Key {
          code: button.code(),
          down,
        });
      }
    }
  }
  if flags & RAW_WHEEL != 0 {
    events.push(Event::Wheel(f32::from(wheel as i16) / WHEEL_NOTCH));
  }
  if relative && moved != (0, 0) {
    events.push(Event::Moved { x: moved.0, y: moved.1 });
  }
  events
}

/// What one raw input of a keyboard tells.
pub fn of_raw_key(code: u16, flags: u16) -> Option<Event> {
  (code != 0 && code < RAW_NO_KEY).then_some(Event::Key {
    code,
    down: flags & RAW_KEY_UP == 0,
  })
}
