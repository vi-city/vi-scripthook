//! Where the scripthook's `tracing` events go: a log file, one line per event, stamped with the time since logging
//! started.

use std::{fs::File, io, path::Path, sync::Arc};

use tracing_subscriber::fmt::time;

/// Starts a fresh log at `path` and makes it the destination of every event. Until this succeeds, events are dropped.
pub fn init(path: &Path) -> io::Result<()> {
  // An event is one unbuffered write to the file, so its line is on disk before whatever it describes goes wrong,
  // and lines of different threads do not mix.
  let file = Arc::new(File::create(path)?);
  let subscriber = tracing_subscriber::fmt()
    .with_writer(file)
    .with_ansi(false)
    .with_timer(time::uptime())
    .finish();
  tracing::subscriber::set_global_default(subscriber).map_err(io::Error::other)
}
