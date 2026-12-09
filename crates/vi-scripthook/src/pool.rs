//! Which of the game's calls are made from inside a thread of its pool, the threads its scheduler runs: where the
//! scripthook starts its own thread (`own`).
//!
//! Most calls come from the game's other threads, which never become threads of the pool: those are remembered,
//! so that a call is told apart by its thread's address alone, and only a thread not seen before is read.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::context::Script;

/// More than the game has of threads that are not of its pool, by a wide margin; past these, one is read anew at
/// each of its calls.
const OTHERS: usize = 64;

pub struct Pool {
  /// The threads seen not to be of the pool, by address.
  others: [AtomicUsize; OTHERS],
}

impl Default for Pool {
  fn default() -> Self {
    Self {
      others: [const { AtomicUsize::new(0) }; OTHERS],
    }
  }
}

impl Pool {
  /// The script that runs in the VM's context at `context`, whose thread is at `thread`, where that thread is of
  /// the pool.
  pub fn caller(&self, context: usize, thread: usize) -> Option<Script> {
    if self.others.iter().any(|known| known.load(Ordering::Relaxed) == thread) {
      return None;
    }
    let script = Script::of(context).ok()?;
    if script.loads {
      return Some(script);
    }
    for known in &self.others {
      // Two threads that take the same place at once leave one of them out, to be read again.
      if known
        .compare_exchange(0, thread, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
      {
        break;
      }
    }
    None
  }
}
