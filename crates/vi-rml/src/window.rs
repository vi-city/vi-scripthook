//! Windows' windows, as the overlay needs them: finding the window to cover, seeing where it is, and a window of
//! the overlay's own, which lets every click through and has no surface but what is composed into it.
#![allow(unsafe_code)] // Windows' window functions

use std::{ffi::c_void, io, mem, ptr, time::Duration};

use windows_sys::Win32::{
  Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
  Graphics::Gdi::ClientToScreen,
  System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
  UI::{
    HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
    WindowsAndMessaging::{
      CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, GWL_EXSTYLE, GetClientRect,
      GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, HTTRANSPARENT, HWND_TOPMOST,
      IsIconic, IsWindow, IsWindowVisible, LWA_ALPHA, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
      PeekMessageW, PostThreadMessageW, QS_ALLINPUT, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
      SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage, WM_NCHITTEST, WM_NULL, WM_QUIT,
      WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
      WS_EX_TRANSPARENT, WS_POPUP,
    },
  },
};

use crate::ui::Size;

/// A window of Windows' (an `HWND`), which may be gone by the time it is used: Windows then refuses, and says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowHandle(isize);

impl WindowHandle {
  /// The handle Windows gave, as the number it is.
  pub fn from_raw(handle: isize) -> Self {
    Self(handle)
  }

  pub fn as_raw(self) -> isize {
    self.0
  }

  /// The largest window on the screen that belongs to the process of this number: a game's own, among the small
  /// ones a process also has.
  pub fn of_process(process: u32) -> Option<Self> {
    largest(|window| process_of(window) == process)
  }

  /// The largest window on the screen whose title has `part` in it, in any case.
  pub fn titled(part: &str) -> Option<Self> {
    let part = part.to_lowercase();
    largest(|window| title_of(window).to_lowercase().contains(&part))
  }

  pub(crate) fn as_ptr(self) -> *mut c_void {
    self.0 as *mut c_void
  }
}

fn largest(wanted: impl Fn(HWND) -> bool) -> Option<WindowHandle> {
  top_windows()
    .into_iter()
    .filter(|&window| covers(window) && wanted(window))
    .max_by_key(|&window| client_size(window).map_or(0, |size| u64::from(size.width) * u64::from(size.height)))
    .map(|window| WindowHandle(window as isize))
}

fn top_windows() -> Vec<HWND> {
  unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> i32 {
    // SAFETY: `windows` is the vector `top_windows` gave for this very call, which nothing else touches meanwhile.
    unsafe { (*(windows as *mut Vec<HWND>)).push(window) };
    1
  }
  let mut windows: Vec<HWND> = Vec::new();
  // SAFETY: the callback gets the vector's address, and the vector outlives the call. A failure leaves what was
  // collected so far, which is what there is to go by.
  unsafe { EnumWindows(Some(collect), (&raw mut windows) as LPARAM) };
  windows
}

/// Whether a window is one to cover: on the screen, and not itself an overlay that lets clicks through.
fn covers(window: HWND) -> bool {
  // SAFETY: both only read what Windows keeps of a window, and answer zero for one that is gone.
  let (visible, styles) = unsafe { (IsWindowVisible(window) != 0, GetWindowLongPtrW(window, GWL_EXSTYLE)) };
  visible && styles as u32 & WS_EX_TRANSPARENT == 0
}

fn process_of(window: HWND) -> u32 {
  let mut process = 0;
  // SAFETY: `process` lives for the call; a window that is gone leaves it zero, which is no process.
  unsafe { GetWindowThreadProcessId(window, &raw mut process) };
  process
}

fn title_of(window: HWND) -> String {
  let mut title = [0u16; 256];
  // SAFETY: the buffer is as long as said. Zero, for a window without a title or one that is gone, is an empty one.
  let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
  String::from_utf16_lossy(&title[..usize::try_from(length).unwrap_or(0)])
}

fn client_size(window: HWND) -> Option<Size> {
  let mut area: RECT = RECT {
    left: 0,
    top: 0,
    right: 0,
    bottom: 0,
  };
  // SAFETY: `area` lives for the call.
  if unsafe { GetClientRect(window, &raw mut area) } == 0 {
    return None;
  }
  Some(Size {
    width: u32::try_from(area.right).ok()?,
    height: u32::try_from(area.bottom).ok()?,
  })
}

/// Where a window's inside is on the screen, in the screen's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
  pub x: i32,
  pub y: i32,
  pub size: Size,
}

pub(crate) enum Seen {
  /// The window is no more.
  Gone,
  /// Minimized, hidden, or behind another program's window.
  Away,
  InFront(Placement),
}

pub(crate) fn see(window: WindowHandle) -> Seen {
  let handle = window.as_ptr();
  // SAFETY: these read what Windows keeps of a window, and answer zero for one that is gone.
  let (exists, shown, in_front) = unsafe {
    (
      IsWindow(handle) != 0,
      IsWindowVisible(handle) != 0 && IsIconic(handle) == 0,
      GetForegroundWindow() == handle,
    )
  };
  if !exists {
    return Seen::Gone;
  }
  let mut corner = POINT { x: 0, y: 0 };
  // SAFETY: `corner` lives for the call.
  let placed = shown && in_front && unsafe { ClientToScreen(handle, &raw mut corner) } != 0;
  match client_size(handle) {
    Some(size) if placed && size.width > 0 && size.height > 0 => Seen::InFront(Placement {
      x: corner.x,
      y: corner.y,
      size,
    }),
    _ => Seen::Away,
  }
}

/// Makes the thread see windows in the screen's own pixels, whatever scaling the process took for itself: the
/// frames are drawn pixel for pixel. Where Windows is too old to know of it, the thread stays as it was.
pub(crate) fn see_in_pixels() {
  // SAFETY: changes how this thread alone is told sizes and positions.
  unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub(crate) fn current_thread() -> u32 {
  // SAFETY: no arguments, cannot fail.
  unsafe { GetCurrentThreadId() }
}

/// Wakes a thread that waits in [`wait`].
pub(crate) fn wake(thread: u32) {
  // SAFETY: posts a message that means nothing. It fails when the thread is gone, and then nobody waits.
  unsafe { PostThreadMessageW(thread, WM_NULL, 0, 0) };
}

/// Takes the messages the thread's windows were sent. False once the thread was told to quit.
pub(crate) fn pump() -> bool {
  // SAFETY: an all-zero MSG is a valid one to be written over.
  let mut message: MSG = unsafe { mem::zeroed() };
  // SAFETY: `message` lives for the calls, and was filled by the one before.
  while unsafe { PeekMessageW(&raw mut message, ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
    if message.message == WM_QUIT {
      return false;
    }
    // SAFETY: as above.
    unsafe {
      TranslateMessage(&raw const message);
      DispatchMessageW(&raw const message);
    }
  }
  true
}

/// Sleeps until a message comes, or for `longest`.
pub(crate) fn wait(longest: Duration) {
  let milliseconds = u32::try_from(longest.as_millis()).unwrap_or(u32::MAX - 1);
  // SAFETY: waits on no handles, only on the thread's own messages.
  unsafe { MsgWaitForMultipleObjectsEx(0, ptr::null(), milliseconds, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
}

/// The overlay's window. It is made, used and dropped on one thread, as Windows asks of a window.
pub(crate) struct OverlayWindow(HWND);

/// "ViRmlOverlay", as Windows wants a name.
const CLASS: [u16; 13] = {
  let name = b"ViRmlOverlay\0";
  let mut wide = [0u16; 13];
  let mut at = 0;
  while at < name.len() {
    wide[at] = name[at] as u16;
    at += 1;
  }
  wide
};

impl OverlayWindow {
  pub(crate) fn create() -> io::Result<Self> {
    // SAFETY: null asks for the program's own module, which is there as long as the process is.
    let module = unsafe { GetModuleHandleW(ptr::null()) };
    let class = WNDCLASSEXW {
      cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
      lpfnWndProc: Some(on_message),
      hInstance: module,
      lpszClassName: CLASS.as_ptr(),
      // SAFETY: every other field of the structure may be zero: no icon, cursor, menu or brush.
      ..unsafe { mem::zeroed() }
    };
    // SAFETY: `class` and the name it points to live for the call. A second overlay in the process finds the
    // class registered, which is as good.
    if unsafe { RegisterClassExW(&raw const class) } == 0 && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
      return Err(io::Error::last_os_error());
    }
    // No surface of its own (the frames are composed into it), over every other window, and neither clicked nor
    // brought to the front: clicks go to what is under it.
    let styles = WS_EX_NOREDIRECTIONBITMAP
      | WS_EX_LAYERED
      | WS_EX_TRANSPARENT
      | WS_EX_NOACTIVATE
      | WS_EX_TOOLWINDOW
      | WS_EX_TOPMOST;
    // SAFETY: the class is registered and its name lives for the call; the other pointers may be null.
    let window = unsafe {
      CreateWindowExW(
        styles,
        CLASS.as_ptr(),
        CLASS.as_ptr(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        ptr::null_mut(),
        ptr::null_mut(),
        module,
        ptr::null(),
      )
    };
    if window.is_null() {
      return Err(io::Error::last_os_error());
    }
    let window = Self(window);
    // A layered window is shown only once it is told how see-through it is as a whole: not at all.
    // SAFETY: the window is this thread's own.
    if unsafe { SetLayeredWindowAttributes(window.0, 0, 255, LWA_ALPHA) } == 0 {
      return Err(io::Error::last_os_error());
    }
    Ok(window)
  }

  pub(crate) fn handle(&self) -> WindowHandle {
    WindowHandle(self.0 as isize)
  }

  /// Shows the window there, over every other.
  pub(crate) fn place(&self, at: &Placement) -> io::Result<()> {
    let width = i32::try_from(at.size.width).unwrap_or(i32::MAX);
    let height = i32::try_from(at.size.height).unwrap_or(i32::MAX);
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: the window is this thread's own.
    if unsafe { SetWindowPos(self.0, HWND_TOPMOST, at.x, at.y, width, height, flags) } == 0 {
      return Err(io::Error::last_os_error());
    }
    Ok(())
  }

  pub(crate) fn hide(&self) {
    // SAFETY: the window is this thread's own. What it returns is whether the window was shown before.
    unsafe { ShowWindow(self.0, SW_HIDE) };
  }
}

impl Drop for OverlayWindow {
  fn drop(&mut self) {
    // SAFETY: the window is this thread's own, and not used again. A failure leaves a hidden window that ends
    // with its thread.
    unsafe { DestroyWindow(self.0) };
  }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
  if message == WM_NCHITTEST {
    return HTTRANSPARENT as LRESULT;
  }
  // SAFETY: the arguments are those Windows called this function with.
  unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
