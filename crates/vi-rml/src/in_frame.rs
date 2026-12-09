//! A [`Ui`] laid over the frames its own process presents: inside a game, the documents are part of the game's
//! picture, seen by whatever records it and in any kind of full screen.
//!
//! A hook on DXGI's two `Present` functions (MinHook) runs on the thread that presents, just before each frame is
//! shown, and lays the `Ui`'s newest frame over the back buffer with the process's own Direct3D 12 device. The
//! `Ui` itself lives on a thread of this module's, which draws its frames into textures both devices see
//! (`cpp/frames.h`): the presenting thread does none of RmlUi's work, and never waits.
//!
//! The `Ui` comes to be at the first frame presented, since only then is it known which graphics card and what
//! size to draw for. Work sent before that waits for it.
#![allow(unsafe_code)] // MinHook's hooks, the detours DXGI's callers reach, and calls into the C++ layer

use std::{
  cell::Cell,
  ffi::c_void,
  fmt, io, mem, panic,
  ptr::{self, NonNull},
  sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU64, AtomicUsize, Ordering},
    mpsc::{self, Receiver, Sender, TryRecvError},
  },
  thread::{self, Thread},
  time::{Duration, Instant},
};

use minhook::MinHook;
use tracing::{error, info, warn};

use crate::{
  ffi,
  ui::{Error, Size, Ui},
};

/// How long the `Ui`'s thread sleeps when no frame is presented and no work comes.
const IDLE: Duration = Duration::from_millis(100);
/// How long after a `Ui` could not be made before it is tried again.
const TRY_AGAIN: Duration = Duration::from_secs(2);
/// A swap chain that has not presented for this long is no longer the one followed.
const FOLLOWED_FOR_MS: u64 = 1000;
/// `DXGI_PRESENT_TEST`: the caller only asks whether a frame could be shown, and shows none.
const PRESENT_TEST: u32 = 0x1;

type Work = Box<dyn FnOnce(&mut Ui) + Send>;
type Present = unsafe extern "system" fn(*mut c_void, u32, u32) -> i32;
type Present1 = unsafe extern "system" fn(*mut c_void, u32, u32, *const c_void) -> i32;

#[derive(Debug)]
pub enum InFrameError {
  /// The process has its frames hooked already.
  Installed,
  /// The frames' own state could not be made.
  Refused,
  /// DXGI's functions were not found, with this `HRESULT`.
  Graphics(i32),
  /// MinHook refused, with this status of its own.
  Hook(String),
  Thread(io::Error),
}

impl fmt::Display for InFrameError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Installed => f.write_str("the process has its frames hooked already"),
      Self::Refused => f.write_str("the frames' state could not be made"),
      Self::Graphics(hresult) => write!(f, "DXGI's Present was not found: {:#010X}", hresult.cast_unsigned()),
      Self::Hook(status) => write!(f, "MinHook refused: {status}"),
      Self::Thread(error) => write!(f, "the Ui's thread did not start: {error}"),
    }
  }
}

impl std::error::Error for InFrameError {}

/// The way to the `Ui` in the process's frames.
pub struct InFrame {
  work: Sender<Work>,
  ui_thread: Thread,
}

impl InFrame {
  /// Hooks the process's presenting, for good: once in a process.
  pub fn install() -> Result<Self, InFrameError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
      return Err(InFrameError::Installed);
    }
    // SAFETY: takes nothing, and gives a new object or null.
    let frames = NonNull::new(unsafe { ffi::vi_rml_frames_create() }).ok_or(InFrameError::Refused)?;
    let (work, inbox) = mpsc::channel();
    let ui_thread = thread::Builder::new()
      .name("vi-rml frames".to_owned())
      .spawn(move || run(&inbox))
      .map_err(InFrameError::Thread)?
      .thread()
      .clone();
    let shared = Shared {
      frames: FramesPtr(frames),
      ui_thread: ui_thread.clone(),
      began: Instant::now(),
      wanted_size: AtomicU64::new(0),
      wanted_adapter: AtomicI64::new(0),
      followed: AtomicUsize::new(0),
      followed_at_ms: AtomicU64::new(0),
      said: AtomicI32::new(0),
    };
    // `INSTALLED` let one caller through, so nothing was set before.
    let _ = SHARED.set(shared);
    ui_thread.unpark();

    let (mut present, mut present1, mut hresult) = (ptr::null_mut(), ptr::null_mut(), 0);
    // SAFETY: the three pointers are to values that live for the call.
    let status = unsafe { ffi::vi_rml_present_functions(&raw mut present, &raw mut present1, &raw mut hresult) };
    if status != ffi::OK {
      return Err(InFrameError::Graphics(hresult));
    }
    hook(present, on_present as *mut c_void, &PRESENT)?;
    hook(present1, on_present1 as *mut c_void, &PRESENT1)?;
    info!("the process's frames are hooked: a Ui is laid over them from the next one on");
    Ok(Self { work, ui_thread })
  }

  /// Has `work` done with the `Ui` on its thread, before the next frame is drawn. It does not wait for it: the
  /// thread that presents may be waiting for the caller, as a game's does for its scripts.
  pub fn send(&self, work: impl FnOnce(&mut Ui) + Send + 'static) {
    // The thread ends only when the last `InFrame` is dropped, and this one is not.
    let _ = self.work.send(Box::new(work));
    self.ui_thread.unpark();
  }
}

/// Puts `detour` in place of `target`, with the way to the original kept in `original` before any call can come.
fn hook(target: *mut c_void, detour: *mut c_void, original: &AtomicUsize) -> Result<(), InFrameError> {
  let refused = |status| InFrameError::Hook(format!("{status:?}"));
  // SAFETY: `target` is the start of a function of DXGI's, as its own table of functions gave it, and `detour`
  // has that function's signature.
  let trampoline = unsafe { MinHook::create_hook(target, detour) }.map_err(refused)?;
  original.store(trampoline as usize, Ordering::SeqCst);
  // SAFETY: the hook was made just above.
  unsafe { MinHook::enable_hook(target) }.map_err(refused)
}

static INSTALLED: AtomicBool = AtomicBool::new(false);
static SHARED: OnceLock<Shared> = OnceLock::new();
/// The original functions, past the hooks.
static PRESENT: AtomicUsize = AtomicUsize::new(0);
static PRESENT1: AtomicUsize = AtomicUsize::new(0);

thread_local! {
  /// Set while this thread is inside a hooked `Present`: one that calls the other is met once.
  static PRESENTING: Cell<bool> = const { Cell::new(false) };
}

struct FramesPtr(NonNull<ffi::Frames>);

// SAFETY: the object is made for two threads, one that presents and one that draws the Ui (`cpp/frames.h`), and
// each side here calls only its own half.
unsafe impl Send for FramesPtr {}
// SAFETY: as above.
unsafe impl Sync for FramesPtr {}

/// What the presenting thread and the `Ui`'s thread tell each other.
struct Shared {
  frames: FramesPtr,
  ui_thread: Thread,
  began: Instant,
  /// The size of the frames presented, width above height; zero before the first.
  wanted_size: AtomicU64,
  wanted_adapter: AtomicI64,
  /// The swap chain whose frames the `Ui` is laid over, and when it last presented.
  followed: AtomicUsize,
  followed_at_ms: AtomicU64,
  /// The last failure that was logged, so one that comes every frame is said once.
  said: AtomicI32,
}

impl Shared {
  /// Runs on the presenting thread, before a frame is shown.
  fn present(&self, swap_chain: *mut c_void) {
    let now_ms = u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX);
    let followed = self.followed.load(Ordering::Relaxed);
    let fresh = now_ms.saturating_sub(self.followed_at_ms.load(Ordering::Relaxed)) < FOLLOWED_FOR_MS;
    if followed != 0 && followed != swap_chain as usize && fresh {
      return;
    }
    let mut presented = ffi::Presented::default();
    let mut hresult = 0;
    // SAFETY: `swap_chain` is the one this thread is presenting, alive for the call; the other two live for it too.
    let status =
      unsafe { ffi::vi_rml_frames_present(self.frames.0.as_ptr(), swap_chain, &raw mut presented, &raw mut hresult) };
    if status == ffi::FOREIGN {
      return;
    }
    self.followed.store(swap_chain as usize, Ordering::Relaxed);
    self.followed_at_ms.store(now_ms, Ordering::Relaxed);
    if status != ffi::OK && self.said.swap(hresult, Ordering::Relaxed) != hresult {
      let hresult = format!("{:#010X}", hresult.cast_unsigned());
      error!(hresult, "the Ui could not be laid over a frame");
    }
    if let (Ok(width @ 1..), Ok(height @ 1..)) = (u32::try_from(presented.width), u32::try_from(presented.height)) {
      self.wanted_adapter.store(presented.adapter, Ordering::Relaxed);
      self
        .wanted_size
        .store(u64::from(width) << 32 | u64::from(height), Ordering::Release);
      self.ui_thread.unpark();
    }
  }

  fn wanted(&self) -> Option<(Size, i64)> {
    let size = self.wanted_size.load(Ordering::Acquire);
    (size != 0).then(|| {
      let size = Size {
        width: (size >> 32) as u32,
        height: size as u32,
      };
      (size, self.wanted_adapter.load(Ordering::Relaxed))
    })
  }
}

/// What both detours do around the original: the `Ui` goes over the frame of the outermost call only.
fn presenting(swap_chain: *mut c_void, flags: u32, original: impl FnOnce() -> i32) -> i32 {
  // No word of a thread that is ending: its frame goes without.
  let outermost = PRESENTING.try_with(|inside| !inside.replace(true)).unwrap_or(false);
  if outermost && flags & PRESENT_TEST == 0 {
    // A panic must not go on into the program that presents.
    let laid = panic::catch_unwind(|| {
      if let Some(shared) = SHARED.get() {
        shared.present(swap_chain);
      }
    });
    if laid.is_err() {
      error!("laying the Ui over a frame panicked");
    }
  }
  let result = original();
  if outermost {
    // As above: a thread that is ending has no word to take back.
    let _ = PRESENTING.try_with(|inside| inside.set(false));
  }
  result
}

unsafe extern "system" fn on_present(swap_chain: *mut c_void, sync_interval: u32, flags: u32) -> i32 {
  presenting(swap_chain, flags, || {
    // SAFETY: `PRESENT` was set to the way past the hook before the hook was enabled, and is DXGI's Present.
    let original = unsafe { mem::transmute::<usize, Present>(PRESENT.load(Ordering::SeqCst)) };
    // SAFETY: the caller's own arguments, handed on.
    unsafe { original(swap_chain, sync_interval, flags) }
  })
}

unsafe extern "system" fn on_present1(
  swap_chain: *mut c_void,
  sync_interval: u32,
  flags: u32,
  parameters: *const c_void,
) -> i32 {
  presenting(swap_chain, flags, || {
    // SAFETY: as in `on_present`, for Present1.
    let original = unsafe { mem::transmute::<usize, Present1>(PRESENT1.load(Ordering::SeqCst)) };
    // SAFETY: the caller's own arguments, handed on.
    unsafe { original(swap_chain, sync_interval, flags, parameters) }
  })
}

/// The `Ui`'s thread: makes the `Ui` for the frames presented, does the work sent, and draws.
fn run(inbox: &Receiver<Work>) {
  let shared = loop {
    match SHARED.get() {
      Some(shared) => break shared,
      None => thread::park_timeout(IDLE),
    }
  };
  let mut drawing = Drawing::default();
  loop {
    thread::park_timeout(IDLE);
    let Some((size, adapter)) = shared.wanted() else {
      continue;
    };
    let Some(ui) = drawing.ui_for(shared, size, adapter) else {
      continue;
    };
    let mut worked = false;
    loop {
      match inbox.try_recv() {
        Ok(work) => {
          work(ui);
          worked = true;
        }
        Err(TryRecvError::Empty) => break,
        Err(TryRecvError::Disconnected) => return,
      }
    }
    drawing.dirty |= worked;
    drawing.draw();
  }
}

/// What the `Ui`'s thread keeps from one frame to the next.
#[derive(Default)]
struct Drawing {
  /// The `Ui`, and the graphics card it draws for.
  ui: Option<(Ui, i64)>,
  refused_at: Option<Instant>,
  /// Something changed since the last frame drawn.
  dirty: bool,
  /// When the next frame is due with nothing changing; `None` at rest.
  due: Option<Instant>,
}

impl Drawing {
  /// The `Ui` for frames of this size on this graphics card, made or resized as need be. `None` while there is
  /// none to be had.
  fn ui_for(&mut self, shared: &Shared, size: Size, adapter: i64) -> Option<&mut Ui> {
    if self.ui.as_ref().is_none_or(|(_, drawn_for)| *drawn_for != adapter) {
      self.make(shared, size, adapter);
    }
    let (ui, _) = self.ui.as_mut()?;
    if ui.size() != size {
      match ui.resize(size) {
        Ok(()) => self.dirty = true,
        Err(error) => error!(%error, "the Ui could not take the frames' new size"),
      }
    }
    Some(ui)
  }

  fn make(&mut self, shared: &Shared, size: Size, adapter: i64) {
    if self.refused_at.is_some_and(|at| at.elapsed() < TRY_AGAIN) {
      return;
    }
    // A process has one `Ui`: the old one goes before the new one comes.
    if self.ui.take().is_some() {
      warn!("the frames are presented by another graphics card now: the Ui starts anew, without its documents");
    }
    match Ui::in_frames(shared.frames.0, adapter, size) {
      Ok(made) => {
        info!(
          width = size.width,
          height = size.height,
          "a Ui for the process's frames"
        );
        self.ui = Some((made, adapter));
        self.refused_at = None;
        self.dirty = true;
      }
      Err(error) => {
        error!(%error, "no Ui for the process's frames; trying again in a while");
        self.refused_at = Some(Instant::now());
      }
    }
  }

  /// Draws a frame if something changed or moves.
  fn draw(&mut self) {
    if !self.dirty && self.due.is_none_or(|due| due > Instant::now()) {
      return;
    }
    let Some((ui, _)) = self.ui.as_mut() else {
      return;
    };
    match ui.render() {
      Ok(next) => {
        self.dirty = false;
        self.due = next.map(|next| Instant::now() + next);
      }
      // Tried again at the next frame presented.
      Err(Error::NotYet) => {}
      Err(error) => {
        error!(%error, "the Ui could not draw a frame");
        self.dirty = false;
        self.due = None;
      }
    }
  }
}
