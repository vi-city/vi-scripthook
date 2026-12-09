//! What the scripts cost: how long each one's turn takes in a tick, and the commands it calls meanwhile. Nothing is
//! measured until the costs are asked for, and the measuring stops once they are asked for no longer.

use std::{
  cell::RefCell,
  collections::{HashMap, VecDeque},
  sync::atomic::{AtomicBool, Ordering},
  time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use parking_lot::Mutex;
use vi_natives::NativeInfo;

use crate::declare;

/// How many ticks back the turns are kept: who asks twice a second misses none.
const KEPT_TICKS: usize = 512;
/// The measuring stops when nobody has asked for this long.
const LINGER: Duration = Duration::from_secs(3);
/// How many commands of a script are told, the costliest first.
const TOLD_COMMANDS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Costs {
  /// Which measuring these are of: another number means it began again, and its ticks are counted from one again.
  pub series: u64,
  /// How long a script may run in one tick before it is stopped.
  pub budget: Duration,
  /// How many bytes one engine may hold: past them, what allocates in it throws.
  pub memory_limit: u64,
  /// The bytes the engine of the code run on request holds, which all of `runs` share.
  pub runs_memory: u64,
  /// The number of the first tick of `frames`.
  pub first_tick: u64,
  /// For each tick, the microseconds since the tick before it.
  pub frames: Vec<u32>,
  /// For each tick, the microseconds of every turn in it: those of the scripts and the runs told below, and of
  /// those that are gone.
  pub totals: Vec<u32>,
  pub scripts: Vec<ScriptCost>,
  /// The code run on request that is not over, each run apart.
  pub runs: Vec<ScriptCost>,
}

/// Code run on request, among the costs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
  /// The number it is stopped by.
  pub id: u32,
  /// What whoever started it called it: a snippet's file, as a rule.
  pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptCost {
  /// A script's name, or `<run 12>` for code run on request.
  pub name: String,
  pub run: Option<Run>,
  /// The number of the first tick of `turns`.
  pub first_tick: u64,
  /// For each tick, the microseconds the script's turn took.
  pub turns: Vec<u32>,
  /// The commands it has called since the measuring began, and the microseconds spent in them.
  pub commands: u64,
  pub command_micros: u64,
  /// The same for each command, the costliest first. Only for the script asked about.
  pub by_command: Vec<CommandCost>,
  pub timers: Timers,
  /// The bytes its engine holds. None for code run on request, which has no engine of its own:
  /// `Costs::runs_memory`.
  pub memory: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandCost {
  /// As a script calls it: `getEntityCoords`.
  pub name: String,
  pub calls: u64,
  pub micros: u64,
}

/// What a script is waiting for, by what it asked with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Timers {
  pub waits: u32,
  pub timeouts: u32,
  pub intervals: u32,
  pub ticks: u32,
}

#[derive(Default)]
pub struct Meter {
  /// Read on every turn, so that a turn costs nothing more while nothing is measured.
  on: AtomicBool,
  measuring: Mutex<Option<Measuring>>,
}

struct Measuring {
  series: u64,
  asked: Instant,
  /// The number of the latest tick. The first one seen is not counted: there is nothing to measure its frame from.
  tick: u64,
  ticked: Option<Instant>,
  frames: VecDeque<u32>,
  /// Beside `frames`: what every turn of each tick took, together.
  totals: VecDeque<u32>,
  bills: HashMap<String, Bill>,
}

#[derive(Default)]
struct Bill {
  /// The tick of the last of `turns`.
  last: u64,
  turns: VecDeque<u32>,
  commands: u64,
  command_nanos: u64,
  by_command: HashMap<u64, Called>,
}

struct Called {
  native: &'static NativeInfo,
  calls: u64,
  nanos: u64,
}

thread_local! {
  /// The commands called in the turn this thread is in, by hash, while turns are measured.
  static TURN: RefCell<Option<HashMap<u64, Called>>> = const { RefCell::new(None) };
}

/// The time, when this thread is in a turn that is measured: what `called` is then given.
pub fn calling() -> Option<Instant> {
  TURN.with_borrow(Option::is_some).then(Instant::now)
}

/// Bills the turn this thread is in for a call of `native` that began at `began`.
pub fn called(native: &'static NativeInfo, began: Option<Instant>) {
  let Some(began) = began else { return };
  let nanos = nanos(began.elapsed());
  TURN.with_borrow_mut(|turn| {
    let Some(turn) = turn else { return };
    let called = turn.entry(native.hash).or_insert(Called {
      native,
      calls: 0,
      nanos: 0,
    });
    called.calls += 1;
    called.nanos += nanos;
  });
}

impl Meter {
  /// Counts a tick at `now`, or stops the measuring nobody asks for any more.
  pub fn begin_tick(&self, now: Instant) {
    if !self.on.load(Ordering::Relaxed) {
      return;
    }
    let mut measuring = self.measuring.lock();
    let Some(state) = measuring.as_mut() else { return };
    if now.saturating_duration_since(state.asked) > LINGER {
      *measuring = None;
      self.on.store(false, Ordering::Relaxed);
      return;
    }
    if let Some(before) = state.ticked.replace(now) {
      state.tick += 1;
      push(&mut state.frames, micros(now.saturating_duration_since(before)));
      push(&mut state.totals, 0);
    }
  }

  /// Runs a turn of `script`, and bills it for the time and the commands.
  pub fn turn<R>(&self, script: &str, run: impl FnOnce() -> R) -> R {
    // A turn inside another, as when a script calls a function of another, is on the bill of the outer one.
    if !self.on.load(Ordering::Relaxed) || TURN.with_borrow(Option::is_some) {
      return run();
    }
    TURN.set(Some(HashMap::new()));
    let began = Instant::now();
    let result = run();
    let spent = began.elapsed();
    let called = TURN.take().unwrap_or_default();
    if let Some(state) = self.measuring.lock().as_mut() {
      state.bill(script, spent, called);
    }
    result
  }

  /// The costs of the scripts `names`, in their order, and with it the start of the measuring or its going on. Of
  /// the measuring `series`, only what came after the tick `after` is told. `detail` names the script whose commands
  /// are told one by one.
  pub fn tell(&self, series: u64, after: u64, names: &[&str], detail: Option<&str>, now: Instant) -> Told {
    let mut measuring = self.measuring.lock();
    let state = measuring.get_or_insert_with(|| Measuring::starting(now));
    self.on.store(true, Ordering::Relaxed);
    state.asked = now;
    state.bills.retain(|name, _| names.contains(&name.as_str()));
    let after = if series == state.series { after } else { 0 };
    let (first_tick, frames) = tail(&state.frames, state.tick, after);
    let (_, totals) = tail(&state.totals, state.tick, after);
    let scripts = names
      .iter()
      .map(|name| match state.bills.get(*name) {
        Some(bill) => bill.told(name, after, detail == Some(name)),
        None => ScriptCost {
          name: (*name).to_owned(),
          first_tick: state.tick + 1,
          ..ScriptCost::default()
        },
      })
      .collect();
    Told {
      series: state.series,
      first_tick,
      frames,
      totals,
      scripts,
    }
  }
}

pub struct Told {
  pub series: u64,
  pub first_tick: u64,
  pub frames: Vec<u32>,
  pub totals: Vec<u32>,
  pub scripts: Vec<ScriptCost>,
}

impl Measuring {
  fn starting(now: Instant) -> Self {
    // The time of day tells one measuring from another across reloads and starts of the game. Zero is no series.
    let series = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .map_or(1, |since| nanos(since).max(1));
    Self {
      series,
      asked: now,
      tick: 0,
      ticked: None,
      frames: VecDeque::new(),
      totals: VecDeque::new(),
      bills: HashMap::new(),
    }
  }

  fn bill(&mut self, script: &str, spent: Duration, called: HashMap<u64, Called>) {
    if self.tick == 0 {
      return;
    }
    if !self.bills.contains_key(script) {
      self.bills.insert(script.to_owned(), Bill::default());
    }
    let Some(bill) = self.bills.get_mut(script) else { return };
    let spent = micros(spent);
    bill.record(self.tick, spent);
    if let Some(total) = self.totals.back_mut() {
      *total = total.saturating_add(spent);
    }
    for (hash, call) in called {
      bill.commands += call.calls;
      bill.command_nanos += call.nanos;
      let total = bill.by_command.entry(hash).or_insert(Called {
        native: call.native,
        calls: 0,
        nanos: 0,
      });
      total.calls += call.calls;
      total.nanos += call.nanos;
    }
  }
}

impl Bill {
  fn record(&mut self, tick: u64, micros: u32) {
    // A second turn in a tick: code started on request has one when it starts, beside the tick's own.
    if self.last == tick
      && let Some(turn) = self.turns.back_mut()
    {
      *turn = turn.saturating_add(micros);
      return;
    }
    // A script that had no turn for some ticks was not loaded then.
    let missed = tick.saturating_sub(self.last + 1);
    if self.turns.is_empty() || missed >= KEPT_TICKS as u64 {
      self.turns.clear();
    } else {
      (0..missed).for_each(|_| push(&mut self.turns, 0));
    }
    push(&mut self.turns, micros);
    self.last = tick;
  }

  fn told(&self, name: &str, after: u64, commands_too: bool) -> ScriptCost {
    let (first_tick, turns) = tail(&self.turns, self.last, after);
    let mut by_command: Vec<CommandCost> = if commands_too {
      self.by_command.values().map(Called::told).collect()
    } else {
      Vec::new()
    };
    by_command.sort_by(|a, b| b.micros.cmp(&a.micros).then_with(|| a.name.cmp(&b.name)));
    by_command.truncate(TOLD_COMMANDS);
    ScriptCost {
      name: name.to_owned(),
      run: None,
      first_tick,
      turns,
      commands: self.commands,
      command_micros: self.command_nanos / 1000,
      by_command,
      timers: Timers::default(),
      memory: None,
    }
  }
}

impl Called {
  fn told(&self) -> CommandCost {
    CommandCost {
      name: declare::name(self.native),
      calls: self.calls,
      micros: self.nanos / 1000,
    }
  }
}

fn push(kept: &mut VecDeque<u32>, value: u32) {
  if kept.len() == KEPT_TICKS {
    kept.pop_front();
  }
  kept.push_back(value);
}

/// What `kept`, whose last is of the tick `last`, has after the tick `after`, and the tick of the first of it.
fn tail(kept: &VecDeque<u32>, last: u64, after: u64) -> (u64, Vec<u32>) {
  let first = last + 1 - kept.len() as u64;
  let from = first.max(after + 1);
  let skipped = usize::try_from(from - first).unwrap_or(usize::MAX);
  (from, kept.iter().skip(skipped).copied().collect())
}

fn micros(time: Duration) -> u32 {
  u32::try_from(time.as_micros()).unwrap_or(u32::MAX)
}

fn nanos(time: Duration) -> u64 {
  u64::try_from(time.as_nanos()).unwrap_or(u64::MAX)
}
