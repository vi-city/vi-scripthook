//! `unsafe`: the keyboard and the foreground window through FFI.

#![allow(unsafe_code)]

pub use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F11;
use windows_sys::Win32::{
  System::Threading::GetCurrentProcessId,
  UI::{
    Input::KeyboardAndMouse::GetAsyncKeyState,
    WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
  },
};

/// Whether the key is held right now, in whatever program has the keyboard.
pub fn is_key_down(virtual_key: u16) -> bool {
  // SAFETY: takes a key code and returns its state; any code is allowed.
  let state = unsafe { GetAsyncKeyState(i32::from(virtual_key)) };
  // The top bit is "down now"; the low bit is a leftover of older Windows.
  state < 0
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
