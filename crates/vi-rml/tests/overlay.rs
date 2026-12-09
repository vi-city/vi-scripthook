//! An overlay over a window of the test's own that is never shown: the overlay is made whole (its window, its
//! swap chain, its thread), and nothing of it comes to the screen, since what it covers is not in front.
#![allow(unsafe_code)] // the window the overlay covers is made here

use std::{
  ptr, thread,
  time::{Duration, Instant},
};

use parking_lot::{Mutex, MutexGuard};
use vi_rml::{Overlay, OverlayError, WindowHandle};
use windows_sys::Win32::{
  Foundation::HWND,
  UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
};

/// A process has one `Ui` at a time, and so one overlay.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
  ONE_AT_A_TIME.lock()
}

/// A window that is never shown, of the class Windows has for a piece of text.
struct Hidden(HWND);

impl Hidden {
  fn new() -> Self {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: the class's name lives for the call, and every other pointer may be null.
    let window = unsafe {
      CreateWindowExW(
        0,
        class.as_ptr(),
        ptr::null(),
        WS_POPUP,
        0,
        0,
        320,
        200,
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::null(),
      )
    };
    assert!(!window.is_null(), "Windows made the window");
    Self(window)
  }

  fn handle(&self) -> WindowHandle {
    WindowHandle::from_raw(self.0 as isize)
  }

  fn close(&mut self) {
    if !self.0.is_null() {
      // SAFETY: the window is this thread's own, and not used again.
      unsafe { DestroyWindow(self.0) };
      self.0 = ptr::null_mut();
    }
  }
}

impl Drop for Hidden {
  fn drop(&mut self) {
    self.close();
  }
}

const DOCUMENT: &str = "<rml><head><style>body { display: block; } div { display: block; }</style></head>\
                        <body><div id=\"line\"/></body></rml>";

#[test]
fn an_overlay_does_work_on_its_own_thread_and_gives_back_what_the_work_returned() {
  let _alone = alone();
  let covered = Hidden::new();
  let overlay = Overlay::over(covered.handle()).expect("an overlay");

  let here = thread::current().id();
  let there = overlay.with(|_| thread::current().id()).expect("the overlay's thread");
  assert_ne!(here, there);

  let document = overlay
    .with(|ui| ui.load_document_text(DOCUMENT, "test.rml"))
    .expect("the overlay took the work")
    .expect("the document");
  overlay
    .with(move |ui| ui.set_inner_rml(document, "line", "one"))
    .expect("the overlay took the work")
    .expect("the element");
  let missing = overlay
    .with(move |ui| ui.set_inner_rml(document, "nobody", "two"))
    .expect("the overlay took the work");
  assert!(matches!(missing, Err(vi_rml::Error::NotFound)));
}

#[test]
fn an_overlay_ends_with_the_window_it_covers() {
  let _alone = alone();
  let mut covered = Hidden::new();
  let overlay = Overlay::over(covered.handle()).expect("an overlay");
  overlay.with(|_| ()).expect("it works while the window is there");

  covered.close();
  let began = Instant::now();
  while overlay.with(|_| ()).is_ok() {
    assert!(
      began.elapsed() < Duration::from_secs(5),
      "the overlay outlived its window"
    );
    thread::sleep(Duration::from_millis(20));
  }
  assert!(matches!(overlay.with(|_| ()), Err(OverlayError::Stopped)));
}

#[test]
fn there_is_no_overlay_over_what_is_no_window() {
  let _alone = alone();
  let mut gone = Hidden::new();
  let handle = gone.handle();
  gone.close();
  assert!(matches!(Overlay::over(handle), Err(OverlayError::Stopped)));

  // And the failed start left nothing behind: the next overlay has the process to itself.
  let covered = Hidden::new();
  Overlay::over(covered.handle()).expect("an overlay");
}
