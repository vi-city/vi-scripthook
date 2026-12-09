//! The sources of cancellation tokens, made in the game (`managed`) for whoever calls a wrapper: a script's
//! `AbortSignal`, or the scripthook itself for a command given no token.
//!
//! A source is kept by who asked for it, and by the task of the command that was given its token until that task
//! ends (`tasks`): the command is found its source by the cell it was given. Sources are made and let go of in the
//! tick only.

use std::sync::{Arc, Weak};

use parking_lot::Mutex;
use vi_natives::Source;

use crate::managed;

pub struct Made(managed::Source);

impl Source for Made {
  fn token(&self) -> u64 {
    self.0.token().unwrap_or(0)
  }

  fn cancel(&self) {
    self.0.cancel();
  }
}

/// Every source made here that something still keeps.
static MADE: Mutex<Vec<Weak<Made>>> = Mutex::new(Vec::new());

/// `None` where the game gave no source.
pub fn make() -> Option<Arc<Made>> {
  let made = Arc::new(Made(managed::Source::new()?));
  let mut all = MADE.lock();
  all.retain(|known| known.strong_count() > 0);
  all.push(Arc::downgrade(&made));
  Some(made)
}

/// The source whose token is `cell` now.
pub fn of(cell: u64) -> Option<Arc<Made>> {
  let all = MADE.lock();
  all.iter().filter_map(Weak::upgrade).find(|made| made.token() == cell)
}

fn for_wrappers() -> Option<Arc<dyn Source>> {
  make().map(|made| made as Arc<dyn Source>)
}

/// Has the wrappers' sources made here. Once: `false` where they were told already.
pub fn install() -> bool {
  vi_natives::set_sources(for_wrappers).is_ok()
}
