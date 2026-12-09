//! The script thread of the game that is the scripthook's own: it runs the scripthook's program (`host`), which
//! calls the scripthook once a frame, and that call is the tick. So the scripts' calls of commands are made in a
//! thread of their own, as a script of the game makes its: in the name of a thread whose program can name the
//! tasks' types and which has what loads assets for it (`context`), with the heap of the game's scripts the
//! calling thread's current one, since the game's scheduler makes it so before it runs its threads (0x29ECFF0).
//!
//! All checked in IDA, build 1.0.2.1. `START_NEW_SCRIPT_WITH_NAME_HASH` (0x3DDF4F0, then 0x29DE990 and 0x29DEA20)
//! takes a free thread of the game's pool, gives it the program of that name and what loads assets for it, and
//! leaves it to the scheduler (0x3DEC110), which runs it with the others from then on. The command's third
//! argument is the key of the program's entry, and the start is refused unless that entry takes as many values as
//! are passed (0x3DEBBD0). A program the game has not loaded is
//! refused too, with a zero for the thread's number.
//!
//! The thread is started from a call made inside a thread of the pool: where the game itself starts scripts.
//!
//! `unsafe`: the game's function that finds a thread is called through a pointer.

#![allow(unsafe_code)]

use std::mem;

use tracing::{info, warn};
use vi_natives::{commands, types::ManagedObject};

use crate::{
  context::{Program, Script, Thread},
  host::{Host, NotLoaded},
  task_types,
};

/// The key of the one entry of the scripthook's program.
const ENTRY: u32 = 0;
/// The states of a thread that is ending or has ended.
const ENDING: std::ops::RangeInclusive<u8> = 4..=7;

type ByNumber = unsafe extern "win64" fn(u32) -> usize;

/// Why there is no thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
  /// The scripthook's program could not be put into the game.
  NotLoaded(NotLoaded),
  /// The game started none: no thread of its pool is free.
  NotStarted,
  /// No thread has the number the start returned.
  NotFound { number: u32 },
}

#[derive(Clone, Copy)]
struct Held {
  thread: Thread,
  number: u32,
}

impl Held {
  /// A thread of the pool is used again once it has ended, under another number.
  fn lives(self) -> bool {
    self.thread.number() == Some(self.number) && self.thread.state().is_some_and(|state| !ENDING.contains(&state))
  }
}

pub struct Own {
  by_number: ByNumber,
  host: Host,
  held: Option<Held>,
  /// The reasons told since there last was a thread, each once.
  told: Vec<mem::Discriminant<Why>>,
}

impl Own {
  /// # Safety
  ///
  /// `thread_by_number` must be where the game's function that finds a thread by its number is.
  pub unsafe fn new(thread_by_number: usize, host: Host) -> Self {
    Self {
      // SAFETY: the caller vouches that this is the function, which has this signature.
      by_number: unsafe { mem::transmute::<usize, ByNumber>(thread_by_number) },
      host,
      held: None,
      told: Vec::new(),
    }
  }

  /// Sees that the scripthook has its thread, and starts one where it has none or the game ended it, as it does
  /// every thread when a save is loaded. `around` is the script whose call this is made in, one of the game's pool.
  /// Called on a script thread of the game.
  pub fn keep(&mut self, around: Script) {
    if let Some(held) = self.held {
      if held.lives() {
        return;
      }
      warn!(
        thread = held.number,
        "the scripthook's own script thread is gone: the scripts wait for another"
      );
      self.held = None;
      task_types::called_in(None);
    }
    match self.start(around) {
      Ok(held) => {
        self.held = Some(held);
        self.told.clear();
        task_types::called_in(held.thread.program());
        tell_started(held);
      }
      Err(why) => {
        let kind = mem::discriminant(&why);
        if !self.told.contains(&kind) {
          self.told.push(kind);
          warn!(?why, "no script thread of the scripthook's own: the scripts do not run");
        }
      }
    }
  }

  fn start(&mut self, around: Script) -> Result<Held, Why> {
    let program = self.host.load(around).map_err(Why::NotLoaded)?;
    // SAFETY: a script thread of the game; the command takes no arguments for the script as a null one.
    let number = unsafe { commands::start_new_script_with_name_hash(program, ManagedObject([0]), ENTRY, 0) };
    if number == 0 {
      return Err(Why::NotStarted);
    }
    // SAFETY: the game's own function, which takes any number.
    let thread = Thread::at(unsafe { (self.by_number)(number) });
    if thread.number() != Some(number) {
      return Err(Why::NotFound { number });
    }
    Ok(Held { thread, number })
  }
}

fn tell_started(held: Held) {
  let program = held.thread.program();
  // How many of the types of the commands' tasks the thread's program can name: an async command needs its own.
  let named = vi_natives::TASK_TYPES
    .iter()
    .filter(|(_, hash)| program.is_some_and(|program| program.type_index(*hash).is_some()))
    .count();
  info!(
    thread = held.number,
    program = format_args!("{:08X}", program.and_then(Program::number).unwrap_or_default()),
    loads = held.thread.loads(),
    task_types = named,
    of = vi_natives::TASK_TYPES.len(),
    "the scripthook's own script thread started: it calls the scripts once a frame"
  );
}
