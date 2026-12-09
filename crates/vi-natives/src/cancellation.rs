//! What an async command takes as its cancellation token: the token of a source, which ends the command's task as
//! cancelled once it is cancelled.
//!
//! A source is an object of the game, which only the host of the wrappers can make and hold: the game may move it,
//! so its token is asked of the host at the moment of each call, and is nothing to keep. The host keeps a source
//! for as long as a task given its token has not ended, whoever else lets go of it.

use std::{
  fmt,
  sync::{Arc, OnceLock, Weak},
};

/// A source as the host holds it.
pub trait Source: Send + Sync {
  /// The cell a command takes as this source's token, as it is now: zero where the source is no more.
  fn token(&self) -> u64;
  fn cancel(&self);
}

/// Makes a source in the game. `None` where the game has none to give.
pub type MakeSource = fn() -> Option<Arc<dyn Source>>;

static MAKE: OnceLock<MakeSource> = OnceLock::new();

#[derive(Debug, PartialEq, Eq)]
pub struct SourcesAlreadySet;

impl fmt::Display for SourcesAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("what makes cancellation sources is set already")
  }
}

impl std::error::Error for SourcesAlreadySet {}

/// Tells the wrappers how a source is made. The host does this once; without it no source is made.
pub fn set_sources(make: MakeSource) -> Result<(), SourcesAlreadySet> {
  MAKE.set(make).map_err(|_| SourcesAlreadySet)
}

/// A source of cancellation. Made and let go of where a wrapper may be called: on a thread of the game that is
/// running a script.
#[derive(Clone)]
pub struct CancellationSource(Arc<dyn Source>);

impl CancellationSource {
  /// `None` where the host makes no sources, or the game gave none.
  pub fn new() -> Option<Self> {
    MAKE.get().and_then(|make| make()).map(Self)
  }

  pub fn token(&self) -> CancellationToken<'_> {
    CancellationToken(Some(self))
  }

  /// Ends as cancelled every task whose command was given this source's token and has not ended.
  pub fn cancel(&self) {
    self.0.cancel();
  }

  /// The source for one who may cancel it and does not keep it.
  pub fn downgrade(&self) -> WeakCancellationSource {
    WeakCancellationSource(Arc::downgrade(&self.0))
  }
}

/// A source that is there for as long as something else keeps it: the host does while a task given its token has
/// not ended.
#[derive(Clone)]
pub struct WeakCancellationSource(Weak<dyn Source>);

impl WeakCancellationSource {
  /// Cancels the source, where it is still there.
  pub fn cancel(&self) {
    if let Some(source) = self.0.upgrade() {
      source.cancel();
    }
  }
}

/// What an async command takes as its cancellation token: a source's, or none.
#[derive(Clone, Copy)]
pub struct CancellationToken<'a>(Option<&'a CancellationSource>);

impl CancellationToken<'_> {
  /// No token: nothing the caller holds cancels the command's task.
  pub const NONE: Self = Self(None);

  /// The cell a command takes for the token, good for the call it is made for.
  pub fn cell(self) -> u64 {
    self.0.map_or(0, |source| source.0.token())
  }
}
