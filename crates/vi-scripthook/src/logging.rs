//! Where the scripthook's `tracing` events go: a log file, one line per
//! event, stamped with the time since logging started.

use std::fs::File;
use std::io;
use std::path::Path;
use std::sync::Mutex;

use tracing_subscriber::fmt::time;

/// Starts a fresh log at `path` and makes it the destination of every event.
/// Until this succeeds, events are dropped.
pub fn init(path: &Path) -> io::Result<()> {
    let file = File::create(path)?;
    // The file is written unbuffered, an event at a time, so a line is on
    // disk before whatever it describes goes wrong.
    let subscriber = tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_timer(time::uptime())
        .finish();
    tracing::subscriber::set_global_default(subscriber).map_err(io::Error::other)
}
