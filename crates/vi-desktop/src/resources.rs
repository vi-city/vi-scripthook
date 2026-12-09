//! What the scripts cost, as the window shows it: the costs the game tells, kept for a minute, and worked out for
//! the stretch of time asked for.

use std::{
  collections::{HashMap, VecDeque},
  time::Duration,
};

use serde::Serialize;
use vi_link::{Costs, Run, ScriptCost, Timers};

/// A little more than the longest stretch the window asks for.
const KEPT_MICROS: u64 = 65_000_000;
const CHART_BARS: usize = 60;
const HISTORY_BARS: usize = 30;
const SHOWN_COMMANDS: usize = 12;
/// A turn this near the budget is one the engine stopped: it looks at the clock between a script's steps, not after
/// each.
const STOPPED_AT: f64 = 0.95;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Monitor {
  /// How many frames the stretch holds: none until the game has told of some.
  pub frames: usize,
  pub frame_ms: f64,
  /// What all the scripts take of a frame: on average, and in the frame in which they took the most.
  pub per_frame_ms: f64,
  pub slowest_ms: f64,
  /// The commands all the scripts call in a frame, on average.
  pub commands: f64,
  /// How long a script may run in one frame before the engine stops it.
  pub budget_ms: f64,
  /// The bytes every engine holds together: those of the scripts, and the one all code run on request shares.
  pub memory: u64,
  /// How many bytes one engine may hold: past them, what allocates in it throws.
  pub memory_limit: u64,
  /// The stretch in equal parts, oldest first: what the scripts took in the slowest frame of each.
  pub chart: Vec<f64>,
  /// The costliest first.
  pub scripts: Vec<Row>,
  pub detail: Option<Detail>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
  /// What the game knows it by, and what it is asked about by.
  pub name: String,
  /// What to show it as: a script's name, or what code run on request was called by who ran it.
  pub title: String,
  /// For code run on request, the number it is stopped by.
  pub run: Option<u32>,
  pub per_frame_ms: f64,
  pub slowest_ms: f64,
  pub slowest_ago_s: f64,
  pub commands: f64,
  pub timers: Timers,
  /// The bytes its engine holds; for code run on request, the engine all such code shares.
  pub memory: u64,
  /// How many more bytes than when the stretch began: fewer, when below zero.
  pub memory_grew: f64,
  /// As `Monitor::chart`, for this script.
  pub history: Vec<f64>,
  /// How long ago the engine stopped a turn of it at the budget, if it did within what is kept.
  pub stopped_ago_s: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detail {
  pub name: String,
  /// How much of its time in a frame goes in the game's commands.
  pub in_commands_ms: f64,
  /// The costliest first.
  pub commands: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Command {
  pub name: String,
  /// In a frame, on average.
  pub calls: f64,
  pub ms: f64,
}

/// The commands and the microseconds in them, counted since the measuring began.
type Counted = (u64, u64);

#[derive(Default)]
pub struct History {
  series: u64,
  budget_micros: u64,
  memory_limit: u64,
  runs_memory: u64,
  /// The tick of the first of `frames`.
  first_tick: u64,
  frames: VecDeque<u32>,
  /// Beside `frames`: what every turn of each tick took, together.
  totals: VecDeque<u32>,
  kept_micros: u64,
  /// In the order the game tells them, the code run on request last.
  scripts: Vec<Kept>,
  polls: VecDeque<Poll>,
}

struct Kept {
  name: String,
  run: Option<Run>,
  /// The tick of the first of `turns`.
  first_tick: u64,
  turns: VecDeque<u32>,
  timers: Timers,
  memory: u64,
}

/// What the game had counted when it was asked, which the counts of a stretch are the differences of.
struct Poll {
  tick: u64,
  scripts: HashMap<String, Noted>,
  /// The script asked about, and its commands by name.
  commands: Option<(String, HashMap<String, Counted>)>,
}

#[derive(Clone, Copy)]
struct Noted {
  counted: Counted,
  memory: u64,
}

impl History {
  /// What to ask the game for next: the measuring this is of, and the last tick of it that is here.
  pub fn asked(&self) -> (u64, u64) {
    (self.series, self.next_tick().saturating_sub(1))
  }

  fn next_tick(&self) -> u64 {
    self.first_tick + self.frames.len() as u64
  }

  /// Takes what the game told when asked about `detail` in particular.
  pub fn take(&mut self, costs: Costs, detail: Option<&str>) {
    if costs.series != self.series {
      *self = Self {
        series: costs.series,
        ..Self::default()
      };
    }
    self.budget_micros = costs.budget_ms.saturating_mul(1000);
    self.memory_limit = costs.memory_limit;
    self.runs_memory = costs.runs_memory;
    self.take_frames(costs.first_tick, &costs.frames, &costs.totals);
    let last = self.next_tick().saturating_sub(1);
    let mut poll = Poll {
      tick: last,
      scripts: HashMap::new(),
      commands: None,
    };
    let mut before = std::mem::take(&mut self.scripts);
    for cost in costs.scripts.into_iter().chain(costs.runs) {
      let known = before.iter().position(|kept| kept.name == cost.name);
      let mut kept = known.map_or_else(|| Kept::new(&cost), |at| before.swap_remove(at));
      kept.take(&cost, self.first_tick);
      kept.memory = cost.memory.unwrap_or(self.runs_memory);
      poll.note(&cost, kept.memory, detail == Some(cost.name.as_str()));
      self.scripts.push(kept);
    }
    self.polls.push_back(poll);
    // One poll older than what is kept stays, to count the oldest frames from.
    while self.polls.len() > 2 && self.polls[1].tick < self.first_tick {
      self.polls.pop_front();
    }
  }

  fn take_frames(&mut self, first: u64, frames: &[u32], totals: &[u32]) {
    let next = self.next_tick();
    if self.frames.is_empty() || first > next {
      // Ticks were missed: what is kept does not join up with what comes, and goes.
      self.frames.clear();
      self.totals.clear();
      self.kept_micros = 0;
      self.polls.clear();
      self.scripts.iter_mut().for_each(|kept| kept.turns.clear());
      self.first_tick = first;
    }
    let known = usize::try_from(self.next_tick().saturating_sub(first)).unwrap_or(usize::MAX);
    for (frame, total) in frames.iter().zip(totals).skip(known) {
      self.frames.push_back(*frame);
      self.totals.push_back(*total);
      self.kept_micros += u64::from(*frame);
    }
    while self.kept_micros > KEPT_MICROS {
      let Some(gone) = self.frames.pop_front() else { break };
      self.totals.pop_front();
      self.kept_micros -= u64::from(gone);
      self.first_tick += 1;
    }
  }

  /// What the scripts cost over the last `stretch`, and `detail` in particular.
  pub fn view(&self, stretch: Duration, detail: Option<&str>) -> Monitor {
    let ages = self.ages();
    let stretch = u64::try_from(stretch.as_micros()).unwrap_or(u64::MAX);
    let from = ages.partition_point(|age| *age >= stretch);
    let window = Window {
      first_tick: self.first_tick + from as u64,
      ages: &ages[from..],
      stretch,
    };
    let frames = window.ages.len();
    let per_frame = |sum: u64| if frames == 0 { 0.0 } else { ms(sum) / frames as f64 };
    // Not the sum of the rows: a script that is gone, and code that ran and was over, took their time too.
    let all: Vec<u64> = self.totals.iter().skip(from).map(|total| u64::from(*total)).collect();
    let mut scripts: Vec<Row> = self.scripts.iter().map(|kept| self.row(kept, &window, &ages)).collect();
    scripts.sort_by(|a, b| {
      b.per_frame_ms
        .total_cmp(&a.per_frame_ms)
        .then_with(|| a.name.cmp(&b.name))
    });
    Monitor {
      frames,
      frame_ms: per_frame(self.frames.iter().skip(from).map(|frame| u64::from(*frame)).sum()),
      per_frame_ms: per_frame(all.iter().sum()),
      slowest_ms: ms(all.iter().copied().max().unwrap_or_default()),
      commands: scripts.iter().map(|row| row.commands).sum(),
      budget_ms: ms(self.budget_micros),
      memory: self.runs_memory
        + self
          .scripts
          .iter()
          .filter(|kept| kept.run.is_none())
          .map(|kept| kept.memory)
          .sum::<u64>(),
      memory_limit: self.memory_limit,
      chart: window.bars(&all, CHART_BARS),
      detail: detail.and_then(|name| self.detail(name, &window)),
      scripts,
    }
  }

  /// For each tick kept, how long before the last one it came, in microseconds.
  fn ages(&self) -> Vec<u64> {
    let mut ages = vec![0; self.frames.len()];
    let mut age = 0;
    for (at, frame) in self.frames.iter().enumerate().rev() {
      ages[at] = age;
      age += u64::from(*frame);
    }
    ages
  }

  fn row(&self, kept: &Kept, window: &Window<'_>, ages: &[u64]) -> Row {
    let turns = window.each(|tick| u64::from(kept.at(tick)));
    let frames = turns.len();
    let slowest = turns.iter().copied().max().unwrap_or_default();
    let slowest_at = turns.iter().rposition(|turn| *turn == slowest);
    let stopped_at = (self.budget_micros as f64 * STOPPED_AT) as u32;
    let stopped = (self.budget_micros > 0)
      .then(|| kept.turns.iter().rposition(|turn| *turn >= stopped_at))
      .flatten()
      .and_then(|at| (kept.first_tick + at as u64).checked_sub(self.first_tick))
      .and_then(|at| ages.get(usize::try_from(at).ok()?));
    let noted = |poll: &Poll| poll.scripts.get(&kept.name).copied();
    let (commands, _) = self.counted(window, |poll| noted(poll).map(|noted| noted.counted));
    let memory_grew = self
      .ends(window, |poll| noted(poll).map(|noted| noted.memory))
      .map_or(0.0, |(from, to)| to.1 as f64 - from.1 as f64);
    let title = match &kept.run {
      Some(run) => run.name.clone().unwrap_or_else(|| format!("Run {}", run.id)),
      None => kept.name.clone(),
    };
    Row {
      name: kept.name.clone(),
      title,
      run: kept.run.as_ref().map(|run| run.id),
      per_frame_ms: if frames == 0 {
        0.0
      } else {
        ms(turns.iter().sum()) / frames as f64
      },
      slowest_ms: ms(slowest),
      slowest_ago_s: slowest_at.map_or(0.0, |at| seconds(window.ages[at])),
      commands,
      timers: kept.timers,
      memory: kept.memory,
      memory_grew,
      history: window.bars(&turns, HISTORY_BARS),
      stopped_ago_s: stopped.map(|age| seconds(*age)),
    }
  }

  fn detail(&self, name: &str, window: &Window<'_>) -> Option<Detail> {
    self.scripts.iter().find(|kept| kept.name == name)?;
    let (_, in_commands_ms) = self.counted(window, |poll| poll.scripts.get(name).map(|noted| noted.counted));
    let last = self.polls.back().and_then(|poll| poll.commands_of(name));
    // Asked about for the first time, it has no commands to show yet.
    let names: Vec<&String> = last.map(|commands| commands.keys().collect()).unwrap_or_default();
    let mut commands: Vec<Command> = names
      .into_iter()
      .map(|command| {
        let (calls, ms) = self.counted(window, |poll| {
          // A command the script had not called yet when it was asked about had cost it nothing.
          let commands = poll.commands_of(name)?;
          Some(commands.get(command).copied().unwrap_or_default())
        });
        Command {
          name: command.clone(),
          calls,
          ms,
        }
      })
      .filter(|command| command.calls > 0.0)
      .collect();
    commands.sort_by(|a, b| b.ms.total_cmp(&a.ms).then_with(|| a.name.cmp(&b.name)));
    commands.truncate(SHOWN_COMMANDS);
    Some(Detail {
      name: name.to_owned(),
      in_commands_ms,
      commands,
    })
  }

  /// What `count` came to over the stretch, for a frame: the commands, and the milliseconds in them. It is the
  /// difference between the last time the game was asked and the last time before the stretch, or the first there
  /// is.
  fn counted(&self, window: &Window<'_>, count: impl Fn(&Poll) -> Option<Counted>) -> (f64, f64) {
    let Some((from, to)) = self.ends(window, count) else {
      return (0.0, 0.0);
    };
    let frames = to.0.saturating_sub(from.0);
    if frames == 0 {
      return (0.0, 0.0);
    }
    let calls = to.1.0.saturating_sub(from.1.0) as f64 / frames as f64;
    (calls, ms(to.1.1.saturating_sub(from.1.1)) / frames as f64)
  }

  /// What `of` was at the two ends of the stretch, each with its tick: the last time the game was asked before the
  /// stretch, or the first there is, and the last time of all.
  fn ends<T: Copy>(&self, window: &Window<'_>, of: impl Fn(&Poll) -> Option<T>) -> Option<((u64, T), (u64, T))> {
    let mut polls = self.polls.iter().filter_map(|poll| Some((poll.tick, of(poll)?)));
    let mut from = polls.next()?;
    let mut to = from;
    for poll in polls {
      if poll.0 < window.first_tick {
        from = poll;
      }
      to = poll;
    }
    Some((from, to))
  }
}

/// The ticks of the stretch asked for.
struct Window<'a> {
  first_tick: u64,
  /// For each of them, how long before the last one it came.
  ages: &'a [u64],
  stretch: u64,
}

impl Window<'_> {
  fn each(&self, of: impl Fn(u64) -> u64) -> Vec<u64> {
    (0..self.ages.len() as u64).map(|at| of(self.first_tick + at)).collect()
  }

  /// The stretch in `count` equal parts, oldest first: the largest of `values` in each, in milliseconds.
  fn bars(&self, values: &[u64], count: usize) -> Vec<f64> {
    let mut bars = vec![0.0_f64; count];
    for (value, age) in values.iter().zip(self.ages) {
      let since_start = self.stretch.saturating_sub(*age + 1);
      let part = usize::try_from(u128::from(since_start) * count as u128 / u128::from(self.stretch.max(1)));
      let bar = &mut bars[part.unwrap_or(count).min(count - 1)];
      *bar = bar.max(ms(*value));
    }
    bars
  }
}

impl Kept {
  fn new(cost: &ScriptCost) -> Self {
    Self {
      name: cost.name.clone(),
      run: cost.run.clone(),
      first_tick: 0,
      turns: VecDeque::new(),
      timers: Timers::default(),
      memory: 0,
    }
  }

  /// Adds what the game told, and lets go of what is older than the tick `oldest`.
  fn take(&mut self, cost: &ScriptCost, oldest: u64) {
    let next = self.first_tick + self.turns.len() as u64;
    if self.turns.is_empty() {
      self.first_tick = cost.first_tick;
    } else {
      // The script was not loaded for the ticks in between.
      (next..cost.first_tick).for_each(|_| self.turns.push_back(0));
    }
    let known = usize::try_from(next.saturating_sub(cost.first_tick)).unwrap_or(usize::MAX);
    let known = if self.turns.is_empty() { 0 } else { known };
    self.turns.extend(cost.turns.iter().skip(known));
    while self.first_tick < oldest && self.turns.pop_front().is_some() {
      self.first_tick += 1;
    }
    if self.turns.is_empty() {
      self.first_tick = self.first_tick.max(oldest);
    }
    self.timers = cost.timers;
  }

  /// The microseconds of its turn in the tick `tick`: none in a tick it had no turn in.
  fn at(&self, tick: u64) -> u32 {
    tick
      .checked_sub(self.first_tick)
      .and_then(|at| usize::try_from(at).ok())
      .and_then(|at| self.turns.get(at).copied())
      .unwrap_or_default()
  }
}

impl Poll {
  fn commands_of(&self, script: &str) -> Option<&HashMap<String, Counted>> {
    let (asked, commands) = self.commands.as_ref()?;
    (asked == script).then_some(commands)
  }

  /// Notes a script that holds `memory` bytes. `detailed` is the one whose commands the game told one by one.
  fn note(&mut self, cost: &ScriptCost, memory: u64, detailed: bool) {
    let noted = Noted {
      counted: (cost.commands, cost.command_micros),
      memory,
    };
    self.scripts.insert(cost.name.clone(), noted);
    if detailed {
      let commands = cost
        .by_command
        .iter()
        .map(|command| (command.name.clone(), (command.calls, command.micros)))
        .collect();
      self.commands = Some((cost.name.clone(), commands));
    }
  }
}

fn ms(micros: u64) -> f64 {
  micros as f64 / 1000.0
}

fn seconds(micros: u64) -> f64 {
  micros as f64 / 1_000_000.0
}
