use std::{collections::VecDeque, fmt, fs::File, io, path::Path, sync::Arc};

use parking_lot::Mutex;
use tracing::{
  Event, Level, Subscriber,
  field::{Field, Visit},
};
use tracing_subscriber::{
  Layer,
  filter::LevelFilter,
  fmt::time,
  layer::{Context, SubscriberExt},
};
use vi_link::{LogLine, Output};

/// The link serves the log from memory: this many of its latest lines.
const KEPT_LINES: usize = 4096;

struct Recent {
  lines: VecDeque<LogLine>,
  last: u64,
}

static RECENT: Mutex<Recent> = Mutex::new(Recent {
  lines: VecDeque::new(),
  last: 0,
});

pub fn init(path: &Path) -> io::Result<()> {
  // An event is one unbuffered write to the file, so its line is on disk before whatever it describes goes wrong,
  // and lines of different threads do not mix.
  let file = Arc::new(File::create(path)?);
  let to_file = tracing_subscriber::fmt::layer()
    .with_writer(file)
    .with_ansi(false)
    .with_timer(time::uptime());
  let subscriber = tracing_subscriber::registry()
    .with(LevelFilter::INFO)
    .with(to_file)
    .with(KeepRecent);
  tracing::subscriber::set_global_default(subscriber).map_err(io::Error::other)
}

/// The kept lines numbered above `after`.
pub fn after(after: u64) -> Output {
  let recent = RECENT.lock();
  let oldest = recent.lines.front().map_or(recent.last + 1, |line| line.number);
  let from = recent.lines.partition_point(|line| line.number <= after);
  Output {
    lines: recent.lines.range(from..).cloned().collect(),
    lost: after.saturating_add(1) < oldest,
    last: recent.last,
  }
}

struct KeepRecent;

impl<S: Subscriber> Layer<S> for KeepRecent {
  fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
    let mut text = Text::default();
    event.record(&mut text);
    let metadata = event.metadata();
    let mut recent = RECENT.lock();
    recent.last += 1;
    if recent.lines.len() == KEPT_LINES {
      recent.lines.pop_front();
    }
    let line = LogLine {
      number: recent.last,
      level: level(*metadata.level()),
      source: metadata.target().to_owned(),
      text: format!("{}{}", text.message, text.fields),
    };
    recent.lines.push_back(line);
  }
}

fn level(level: Level) -> vi_link::Level {
  match level {
    Level::ERROR => vi_link::Level::Error,
    Level::WARN => vi_link::Level::Warn,
    Level::INFO => vi_link::Level::Info,
    Level::DEBUG => vi_link::Level::Debug,
    Level::TRACE => vi_link::Level::Trace,
  }
}

/// An event as the log file shows it: the message, then each field as `name=value`.
#[derive(Default)]
struct Text {
  message: String,
  fields: String,
}

impl Visit for Text {
  fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
    if field.name() == "message" {
      self.message = format!("{value:?}");
    } else {
      self.fields.push_str(&format!(" {}={value:?}", field.name()));
    }
  }
}
