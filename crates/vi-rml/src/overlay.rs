//! A [`Ui`] shown over another window: a window of its own that covers the other's inside while that one is in
//! front, lets every click through to it, and shows it wherever no element is drawn.
//!
//! The overlay has a thread, which owns the window and the `Ui`: Windows ties a window to the thread that made it.
//! Other threads reach the `Ui` with [`Overlay::with`]. A frame is drawn when something changed or moves, and none
//! while the documents are at rest.

use std::{
  fmt, io,
  sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError},
  thread::{self, JoinHandle},
  time::{Duration, Instant},
};

use tracing::{error, info};

use crate::{
  ui::{Error, Size, Ui},
  window::{self, OverlayWindow, Placement, Seen, WindowHandle},
};

/// How often the covered window is looked at while nothing else happens: it may move, or go behind another.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// The size the `Ui` starts at while the covered window is not in front, and has no size to take.
const UNSEEN: Size = Size { width: 16, height: 16 };

type Work = Box<dyn FnOnce(&mut Ui) + Send>;

#[derive(Debug)]
pub enum OverlayError {
  /// The thread could not be started.
  Thread(io::Error),
  /// Windows refused the overlay's window.
  Window(io::Error),
  Ui(Error),
  /// The overlay is over: the window it covered is gone, or a frame could not be drawn (the log says which).
  Stopped,
}

impl fmt::Display for OverlayError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Thread(error) => write!(f, "the overlay's thread did not start: {error}"),
      Self::Window(error) => write!(f, "Windows refused the overlay's window: {error}"),
      Self::Ui(error) => write!(f, "the overlay's Ui: {error}"),
      Self::Stopped => f.write_str("the overlay is over"),
    }
  }
}

impl std::error::Error for OverlayError {}

pub struct Overlay {
  /// `None` only while the overlay is dropped.
  work: Option<Sender<Work>>,
  thread: Option<JoinHandle<()>>,
  thread_id: u32,
}

impl Overlay {
  /// Starts an overlay over `target`, which lasts until it is dropped or `target` is gone.
  pub fn over(target: WindowHandle) -> Result<Self, OverlayError> {
    let (work, inbox) = mpsc::channel();
    let (started, starting) = mpsc::sync_channel(1);
    let thread = thread::Builder::new()
      .name("vi-rml overlay".to_owned())
      .spawn(move || run(target, &inbox, &started))
      .map_err(OverlayError::Thread)?;
    // The thread drops its end without a word only if it panicked.
    let thread_id = starting.recv().map_err(|_| OverlayError::Stopped)??;
    Ok(Self {
      work: Some(work),
      thread: Some(thread),
      thread_id,
    })
  }

  /// Does `work` with the `Ui` on the overlay's thread, waits for it, and gives back what it returned. The next
  /// frame is drawn right after.
  pub fn with<R: Send + 'static>(&self, work: impl FnOnce(&mut Ui) -> R + Send + 'static) -> Result<R, OverlayError> {
    let (done, result) = mpsc::sync_channel(1);
    let work: Work = Box::new(move |ui| {
      // The caller waits below, so its end is there; were it not, nobody wants the result.
      let _ = done.send(work(ui));
    });
    let sender = self.work.as_ref().ok_or(OverlayError::Stopped)?;
    sender.send(work).map_err(|_| OverlayError::Stopped)?;
    window::wake(self.thread_id);
    result.recv().map_err(|_| OverlayError::Stopped)
  }
}

impl Drop for Overlay {
  fn drop(&mut self) {
    // With the sender gone, the thread finds nobody to work for, and ends.
    self.work = None;
    window::wake(self.thread_id);
    if let Some(thread) = self.thread.take() {
      // Its panic, if it had one, is in the log already; there is nothing to do about it here.
      let _ = thread.join();
    }
  }
}

fn run(target: WindowHandle, inbox: &Receiver<Work>, started: &SyncSender<Result<u32, OverlayError>>) {
  window::see_in_pixels();
  let (window, ui) = match open(target) {
    Ok(opened) => opened,
    Err(error) => {
      // `Overlay::over` waits for this; were it gone, nobody is left to tell.
      let _ = started.send(Err(error));
      return;
    }
  };
  // As above.
  let _ = started.send(Ok(window::current_thread()));
  info!(target = target.as_raw(), "the overlay is up");

  let mut showing = Showing {
    window,
    ui,
    placed: None,
    due: Some(Instant::now()),
  };
  while window::pump() {
    match take(inbox, &mut showing.ui) {
      Taken::Nothing => {}
      Taken::Work => showing.due = Some(Instant::now()),
      Taken::NobodyLeft => break,
    }
    if !showing.follow(target) || !showing.draw() {
      break;
    }
    window::wait(showing.rest());
  }
}

/// What the overlay's thread keeps from one frame to the next.
struct Showing {
  window: OverlayWindow,
  ui: Ui,
  /// Where the overlay's window is, while the covered one is in front.
  placed: Option<Placement>,
  /// When the next frame is due; `None` while the documents are at rest.
  due: Option<Instant>,
}

impl Showing {
  /// Puts the overlay where the covered window is, or hides it. False once the overlay is over.
  fn follow(&mut self, target: WindowHandle) -> bool {
    match window::see(target) {
      Seen::Gone => {
        info!("the covered window is gone: the overlay ends");
        return false;
      }
      Seen::Away => {
        if self.placed.take().is_some() {
          self.window.hide();
        }
      }
      Seen::InFront(at) if self.placed != Some(at) => {
        if let Err(error) = cover(&self.window, &mut self.ui, &at) {
          error!(%error, "the overlay could not follow the window it covers, and ends");
          return false;
        }
        self.placed = Some(at);
        self.due = Some(Instant::now());
      }
      Seen::InFront(_) => {}
    }
    true
  }

  /// Draws a frame if one is due and the overlay shows. False once the overlay is over.
  fn draw(&mut self) -> bool {
    if self.placed.is_none() || self.due.is_none_or(|due| due > Instant::now()) {
      return true;
    }
    match self.ui.render() {
      Ok(next) => {
        self.due = next.map(|next| Instant::now() + next);
        true
      }
      Err(error) => {
        error!(%error, "the overlay could not draw a frame, and ends");
        false
      }
    }
  }

  /// How long to sleep before looking again.
  fn rest(&self) -> Duration {
    match (self.placed, self.due) {
      (Some(_), Some(due)) => due.saturating_duration_since(Instant::now()).min(LOOK_EVERY),
      _ => LOOK_EVERY,
    }
  }
}
fn open(target: WindowHandle) -> Result<(OverlayWindow, Ui), OverlayError> {
  let window = OverlayWindow::create().map_err(OverlayError::Window)?;
  let size = match window::see(target) {
    Seen::InFront(at) => at.size,
    Seen::Away => UNSEEN,
    Seen::Gone => return Err(OverlayError::Stopped),
  };
  let ui = Ui::in_window(window.handle(), size).map_err(OverlayError::Ui)?;
  Ok((window, ui))
}

fn cover(window: &OverlayWindow, ui: &mut Ui, at: &Placement) -> Result<(), OverlayError> {
  if ui.size() != at.size {
    ui.resize(at.size).map_err(OverlayError::Ui)?;
  }
  window.place(at).map_err(OverlayError::Window)
}

enum Taken {
  Nothing,
  Work,
  NobodyLeft,
}

/// Does all the work that waits.
fn take(inbox: &Receiver<Work>, ui: &mut Ui) -> Taken {
  let mut taken = Taken::Nothing;
  loop {
    match inbox.try_recv() {
      Ok(work) => {
        work(ui);
        taken = Taken::Work;
      }
      Err(TryRecvError::Empty) => return taken,
      Err(TryRecvError::Disconnected) => return Taken::NobodyLeft,
    }
  }
}
