//! The managed tasks the async commands return, held from the call that returns one for as long as anything asks
//! after it: the script that waits for it, and this module until it has ended.
//!
//! A task is an object of the game's script VM, and what a command returns is its address. At +0x00 is its type's
//! descriptor and at +0x12 its status, .NET's `TaskStatus`: 5 ran to completion, 6 canceled, 7 faulted. Checked in
//! the VM's own `Task.get_Status` and `Task.get_IsCompleted` (RVA 0x3DF4E30 and 0x3DF4D90), build 1.0.2.1. Its
//! result is at +0x28, after the two cells every task has, and is as many bytes as its type has room for: the
//! descriptor's size at +0x70, less the unused bytes at +0x73 and those two cells (0xBCCB60, which writes one).
//! Where the type is of a `StructWrapper` the result is a reference to an object with the struct at +0x08 of it,
//! as many bytes as that object's own descriptor says (0x7CD3D0), or null.
//!
//! The engine's own handle of a task does not hold it (`managed`), and a task nothing held had its bytes changed
//! within seconds of ending (in the game, 2026-12-09). Held, one that ended kept its bytes, and one whose source
//! was cancelled ended with status 6 (same day). The source of the token a command was given is kept with its
//! task.
//!
//! A command with nothing to wait for may return a task of the game's own instead, one of a few in its image that
//! have ended and that it hands to many (0xBCCBE0): what such a task held when it was returned is kept, not the
//! task.
//!
//! Known issue: a task that never ends is held for as long as the game runs, and its source with it: nothing
//! cancels the tasks of a script that is unloaded.

use std::{
  ops::Range,
  sync::{Arc, OnceLock},
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use tracing::{debug, warn};
use vi_natives::{Boxed, HeldTask};
use vi_process::memory;

use crate::{managed::Held, sources::Made as Source};

const STATUS: usize = 0x12;
const RESULT: usize = 0x28;
/// The statuses a task ends in.
const FINISHED: std::ops::RangeInclusive<u8> = 5..=7;
const TYPE_SIZE: usize = 0x70;
const TYPE_UNUSED: usize = 0x73;
/// The bytes of every task before its result.
const BEFORE_RESULT: usize = 16;
const BOXED_VALUE: usize = 0x08;
/// More than any struct a task refers to has: a size past it is no struct's.
const MOST_BOXED: usize = 256;
/// As much of a result as is kept of a task of the game's own.
const KEPT: usize = 2;

/// How long a task may go without ending before the log is told.
const PENDING_FOR: Duration = Duration::from_secs(60);

enum State {
  /// Held in the game, with the source of the token its command was given: the command may still look at it.
  Held { task: Held, _source: Option<Arc<Source>> },
  /// One of the game's own, which had ended: what it held when the command returned it.
  Ended { status: u8, result: [u64; KEPT] },
  /// The VM had no handle left for it: where it is now is not known.
  Lost,
}

pub struct Task {
  command: &'static str,
  state: State,
}

/// Where the game's image is: a task in it is one of the game's own.
static IMAGE: OnceLock<Range<usize>> = OnceLock::new();
/// The tasks commands have returned since the last look.
static MADE: Mutex<Vec<Arc<Task>>> = Mutex::new(Vec::new());
/// The task the last command returned, by the cell it returned, for the caller to ask for.
static LAST: Mutex<Option<(u64, Arc<Task>)>> = Mutex::new(None);

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(at, &mut bytes).then_some(bytes)
}

fn address(at: usize) -> Option<usize> {
  read(at).map(usize::from_le_bytes).filter(|address| *address != 0)
}

fn status(task: usize) -> Option<u8> {
  read::<1>(task + STATUS).map(|[status]| status)
}

/// The first cells of the result of the task at `task`: zero past what its type has room for.
fn result(task: usize, cells: &mut [u64]) -> Option<()> {
  let described = address(task)?;
  let size = usize::from(u16::from_le_bytes(read(described + TYPE_SIZE)?));
  let [unused] = read::<1>(described + TYPE_UNUSED)?;
  let room = size.saturating_sub(usize::from(unused) + BEFORE_RESULT);
  let mut bytes = vec![0u8; cells.len() * 8];
  let held = room.min(bytes.len());
  memory::read(task + RESULT, &mut bytes[..held]).then_some(())?;
  for (cell, bytes) in cells.iter_mut().zip(bytes.chunks_exact(8)) {
    *cell = u64::from_le_bytes(bytes.try_into().expect("chunks of eight bytes"));
  }
  Some(())
}

fn boxed(task: usize) -> Option<Boxed> {
  let Some(object) = address(task + RESULT) else {
    return read::<8>(task + RESULT).map(|_| Boxed::Null);
  };
  let size = usize::from(u16::from_le_bytes(read(address(object)? + TYPE_SIZE)?));
  if size == 0 || size > MOST_BOXED {
    return None;
  }
  let mut bytes = vec![0u8; size.next_multiple_of(8)];
  memory::read(object + BOXED_VALUE, &mut bytes[..size]).then_some(())?;
  let cells = bytes
    .chunks_exact(8)
    .map(|bytes| u64::from_le_bytes(bytes.try_into().expect("chunks of eight bytes")));
  Some(Boxed::Cells(cells.collect()))
}

impl Task {
  fn held(&self) -> Option<usize> {
    match &self.state {
      State::Held { task, .. } => task.at(),
      State::Ended { .. } | State::Lost => None,
    }
  }
}

impl HeldTask for Task {
  fn status(&self) -> Option<u8> {
    match self.state {
      State::Ended { status, .. } => Some(status),
      _ => status(self.held()?),
    }
  }

  fn result(&self, cells: &mut [u64]) -> bool {
    if let State::Ended { result: kept, .. } = self.state {
      cells.fill(0);
      for (cell, kept) in cells.iter_mut().zip(kept) {
        *cell = kept;
      }
      return true;
    }
    self.held().and_then(|task| result(task, cells)).is_some()
  }

  fn boxed(&self) -> Option<Boxed> {
    boxed(self.held()?)
  }
}

/// Names the game's image. Once: `false` where it was named already.
pub fn set_image(image: Range<usize>) -> bool {
  IMAGE.set(image).is_ok()
}

/// Notes the task a command returned at `task`, and holds it. `source` is that of the token the command was
/// given, where it is one made here. Called in the tick, as the command is.
pub fn made(command: &'static str, task: usize, source: Option<Arc<Source>>) {
  let own = IMAGE.get().is_some_and(|image| image.contains(&task));
  let ended = status(task).filter(|status| own && FINISHED.contains(status));
  let state = match ended {
    Some(status) => {
      let mut kept = [0; KEPT];
      match result(task, &mut kept) {
        Some(()) => State::Ended { status, result: kept },
        None => State::Lost,
      }
    }
    None => match Held::new(task) {
      Some(task) => State::Held { task, _source: source },
      None => State::Lost,
    },
  };
  let made = Arc::new(Task { command, state });
  *LAST.lock() = Some((task as u64, made.clone()));
  MADE.lock().push(made);
}

/// The task the last command returned, where `cell` is what it returned: asked for right after the call.
pub fn adopt(cell: u64) -> Option<Arc<dyn HeldTask>> {
  let (returned, task) = LAST.lock().take()?;
  (returned == cell).then_some(task as Arc<dyn HeldTask>)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
  /// It ended, with this status.
  Ended(u8),
  /// It has not ended for a long while. Told once: it is held on.
  StillPending,
  /// It cannot be read: nothing holds it any more.
  Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
  pub command: &'static str,
  pub event: Event,
}

struct Pending {
  task: Arc<Task>,
  since: Instant,
  told: bool,
}

/// The tasks that have not ended, each held until it has: its source is no longer needed then, and who waits for
/// the task holds it for its result.
#[derive(Default)]
pub struct Watch {
  pending: Vec<Pending>,
}

impl Watch {
  /// Looks at every task once, in the tick: those made since the last look, and those that had not ended.
  pub fn look(&mut self, now: Instant) -> Vec<Seen> {
    let made = std::mem::take(&mut *MADE.lock());
    self.pending.extend(made.into_iter().map(|task| Pending {
      task,
      since: now,
      told: false,
    }));
    // Asked for by now, or not at all.
    LAST.lock().take();
    let mut seen = Vec::new();
    self.pending.retain_mut(|pending| {
      let event = match pending.task.status() {
        None => Some(Event::Gone),
        Some(status) if FINISHED.contains(&status) => Some(Event::Ended(status)),
        Some(_) => {
          let late = !pending.told && now.saturating_duration_since(pending.since) >= PENDING_FOR;
          pending.told |= late;
          late.then_some(Event::StillPending)
        }
      };
      seen.extend(event.map(|event| Seen {
        command: pending.task.command,
        event,
      }));
      matches!(event, None | Some(Event::StillPending))
    });
    seen
  }

  pub fn report(seen: &[Seen]) {
    for Seen { command, event } in seen {
      match event {
        Event::Ended(status) => debug!(command, status, "a command's task ended"),
        Event::StillPending => warn!(command, "a command's task has not ended for a minute: it is held on"),
        Event::Gone => warn!(command, "a command's task cannot be read: nothing holds it"),
      }
    }
  }
}
