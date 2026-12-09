//! The managed tasks the async commands return, watched from here and written to the log. Scripts cannot wait for
//! one yet: this is how what the game does with a task is seen until they can.
//!
//! A task is an object of the game's script VM, and what a command returns is its address. At +0x00 is its type's
//! descriptor and at +0x12 its status, .NET's `TaskStatus`: 5 ran to completion, 6 canceled, 7 faulted. Checked in
//! the VM's own `Task.get_Status` and `Task.get_IsCompleted` (RVA 0x3DF4E30 and 0x3DF4D90), build 1.0.2.1. A
//! `Task<T>` of a two-cell handle has its result at +0x28, where the game's own `PedMethods.CreateAsync` reads it.

use std::{
  fmt::Write,
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use tracing::info;
use vi_process::memory;

/// What is read of a task: its header, the base task's own bytes, and a two-cell result.
pub const SPAN: usize = 0x38;
const STATUS: usize = 0x12;
/// The statuses a task ends in.
const FINISHED: std::ops::RangeInclusive<u8> = 5..=7;
/// A type's descriptor, as much as the VM keeps of each.
const DESCRIPTOR: usize = 136;

/// How long a task that does not finish is watched.
const PENDING_FOR: Duration = Duration::from_secs(60);
/// How long a finished task is watched on: the game stops holding it then, and whether its bytes stay tells whether
/// it may still be read.
const AFTER_FINISHED: Duration = Duration::from_secs(5);

/// The tasks commands have returned since the last look, noted by the invoker.
static MADE: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

/// Notes the task a command returned, for the next look.
pub fn made(command: &'static str, task: usize) {
  MADE.lock().push((command, task));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
  /// The first look at it.
  Made,
  /// Its bytes are not what they were, and it has not finished.
  Changed,
  Finished,
  /// Its bytes are not what they were when it finished: the memory may be another object's by now.
  ChangedAfterFinishing,
  /// It finished, and its bytes stayed as they were for as long as it was watched.
  LeftAsItFinished,
  /// It did not finish for as long as it was watched.
  StillPending,
  /// Its memory cannot be read.
  Gone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
  pub command: &'static str,
  pub task: usize,
  pub event: Event,
  /// The task's first bytes at this look, or none where they cannot be read.
  pub bytes: Option<[u8; SPAN]>,
}

impl Seen {
  pub fn status(&self) -> Option<u8> {
    self.bytes.map(|bytes| bytes[STATUS])
  }

  /// Where the task's type is described: the first thing in every object.
  pub fn descriptor(&self) -> Option<usize> {
    let bytes = self.bytes?;
    Some(usize::from_le_bytes(
      bytes[..8].try_into().expect("eight of the bytes read"),
    ))
  }
}

struct Watched {
  command: &'static str,
  task: usize,
  since: Instant,
  bytes: [u8; SPAN],
  finished: bool,
}

pub struct Watch {
  /// Where the game's image is: a type of the VM's own table is known by where it is from there.
  image: usize,
  tasks: Vec<Watched>,
}

impl Watch {
  pub fn new(image: usize) -> Self {
    Self {
      image,
      tasks: Vec::new(),
    }
  }

  /// Looks at every task once: those made since the last look, and those still watched. Gives what is new of each.
  pub fn look(&mut self, now: Instant) -> Vec<Seen> {
    let mut seen = Vec::new();
    for (command, task) in std::mem::take(&mut *MADE.lock()) {
      let bytes = read(task);
      seen.push(Seen {
        command,
        task,
        event: if bytes.is_some() { Event::Made } else { Event::Gone },
        bytes,
      });
      if let Some(bytes) = bytes {
        self.tasks.push(Watched {
          command,
          task,
          since: now,
          bytes,
          finished: FINISHED.contains(&bytes[STATUS]),
        });
      }
    }
    self.tasks.retain_mut(|watched| {
      let (event, bytes) = watched.look(now);
      if let Some(event) = event {
        seen.push(Seen {
          command: watched.command,
          task: watched.task,
          event,
          bytes,
        });
      }
      !matches!(
        event,
        Some(Event::Gone | Event::LeftAsItFinished | Event::StillPending | Event::ChangedAfterFinishing)
      )
    });
    seen
  }
}

impl Watched {
  /// What is new of the task, and its bytes now.
  fn look(&mut self, now: Instant) -> (Option<Event>, Option<[u8; SPAN]>) {
    let Some(bytes) = read(self.task) else {
      return (Some(Event::Gone), None);
    };
    let changed = bytes != self.bytes;
    let waited = now.saturating_duration_since(self.since);
    let event = if self.finished {
      if changed {
        Some(Event::ChangedAfterFinishing)
      } else {
        (waited >= AFTER_FINISHED).then_some(Event::LeftAsItFinished)
      }
    } else if FINISHED.contains(&bytes[STATUS]) {
      self.finished = true;
      self.since = now;
      Some(Event::Finished)
    } else if changed {
      Some(Event::Changed)
    } else {
      (waited >= PENDING_FOR).then_some(Event::StillPending)
    };
    self.bytes = bytes;
    (event, Some(bytes))
  }
}

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(at, &mut bytes).then_some(bytes)
}

fn hex(bytes: &[u8]) -> String {
  bytes
    .iter()
    .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
      // Writing to a `String` cannot fail.
      let _ = write!(text, "{byte:02X}");
      text
    })
}

impl Watch {
  /// Writes what was seen to the log. A task's type is told with its first sight: the descriptor's own bytes, and
  /// where it is from the game's image.
  pub fn report(&self, seen: &[Seen]) {
    for seen in seen {
      self.report_one(seen);
    }
  }

  fn report_one(&self, seen: &Seen) {
    let task = format_args!("{:#X}", seen.task);
    let Some(bytes) = seen.bytes else {
      info!(command = seen.command, task = %task, event = ?seen.event, "managed task");
      return;
    };
    info!(
      command = seen.command,
      task = %task,
      event = ?seen.event,
      status = bytes[STATUS],
      bytes = %hex(&bytes),
      "managed task"
    );
    if seen.event == Event::Made
      && let Some(descriptor) = seen.descriptor()
    {
      let described = read::<DESCRIPTOR>(descriptor).map(|bytes| hex(&bytes));
      info!(
        task = %task,
        descriptor = format_args!("{descriptor:#X}"),
        from_image = format_args!("{:#X}", descriptor.wrapping_sub(self.image)),
        bytes = described.as_deref().unwrap_or("cannot be read"),
        "managed task's type"
      );
    }
  }
}
