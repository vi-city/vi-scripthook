use std::time::Duration;

use vi_desktop::resources::{History, Monitor, Row};
use vi_link::{CommandCost, Costs, Run, ScriptCost, Timers};

/// Ten milliseconds, in microseconds: the length of every frame here.
const FRAME: u32 = 10_000;
/// What a script's engine holds here, unless a test says otherwise, and what the engine of code run on request does.
const HELD: u64 = 2 << 20;
const RUNS_HELD: u64 = 3 << 20;
const LIMIT: u64 = 64 << 20;

fn script(name: &str, first_tick: u64, turns: &[u32]) -> ScriptCost {
  ScriptCost {
    name: name.to_owned(),
    run: None,
    first_tick,
    turns: turns.to_vec(),
    commands: 0,
    command_micros: 0,
    by_command: Vec::new(),
    timers: Timers::default(),
    memory: Some(HELD),
  }
}

/// What the game tells of the ticks from `first_tick`, a frame for each turn of the first script, with no code run
/// on request: the turns of each tick are those of the scripts.
fn costs(series: u64, first_tick: u64, scripts: Vec<ScriptCost>) -> Costs {
  let frames = scripts.first().map_or(0, |script| script.turns.len());
  let at = |tick: u64| {
    let turn = |script: &ScriptCost| {
      let turn = tick
        .checked_sub(script.first_tick)
        .and_then(|at| script.turns.get(at as usize));
      turn.copied().unwrap_or_default()
    };
    scripts.iter().map(turn).sum()
  };
  Costs {
    series,
    budget_ms: 200,
    memory_limit: LIMIT,
    runs_memory: RUNS_HELD,
    first_tick,
    frames: vec![FRAME; frames],
    totals: (first_tick..first_tick + frames as u64).map(at).collect(),
    scripts,
    runs: Vec::new(),
  }
}

/// The stretch that holds the last `frames` frames, and no more.
fn last(frames: u32) -> Duration {
  // The newest frame is no time ago, so the oldest of them is one frame less than `frames` ago.
  Duration::from_micros(u64::from(FRAME) * u64::from(frames) - 5000)
}

fn view(history: &History, frames: u32) -> Monitor {
  history.view(last(frames), None)
}

fn row<'a>(monitor: &'a Monitor, name: &str) -> &'a Row {
  monitor
    .scripts
    .iter()
    .find(|row| row.name == name)
    .expect("the script has a row")
}

#[test]
fn a_stretch_is_averaged_and_its_slowest_frame_found() {
  let mut history = History::default();
  let busy = [1000, 1000, 1000, 5000, 1000, 1000, 1000, 1000, 1000, 1000];
  history.take(
    costs(
      7,
      1,
      vec![script("busy.js", 1, &busy), script("idle.js", 1, &[500; 10])],
    ),
    None,
  );
  assert_eq!(history.asked(), (7, 10));

  let all = view(&history, 10);
  assert_eq!((all.frames, all.frame_ms, all.budget_ms), (10, 10.0, 200.0));
  assert_eq!((all.per_frame_ms, all.slowest_ms), (1.9, 5.5));
  let names: Vec<&str> = all.scripts.iter().map(|row| row.name.as_str()).collect();
  assert_eq!(names, ["busy.js", "idle.js"], "the costliest first");
  let busy = row(&all, "busy.js");
  assert_eq!(
    (busy.per_frame_ms, busy.slowest_ms, busy.slowest_ago_s),
    (1.4, 5.0, 0.06)
  );

  let latest = view(&history, 4);
  assert_eq!((latest.frames, latest.slowest_ms), (4, 1.5));
}

#[test]
fn the_bars_are_the_stretch_in_equal_parts_with_the_slowest_frame_of_each() {
  let mut history = History::default();
  let mut turns = vec![1000; 60];
  turns[0] = 3000;
  turns[59] = 7000;
  history.take(costs(1, 1, vec![script("a.js", 1, &turns)]), None);
  let monitor = history.view(Duration::from_micros(u64::from(FRAME) * 60), None);
  assert_eq!(monitor.chart.len(), 60);
  assert_eq!((monitor.chart[0], monitor.chart[1], monitor.chart[59]), (3.0, 1.0, 7.0));
  let history_of = &row(&monitor, "a.js").history;
  assert_eq!((history_of.len(), history_of[0], history_of[29]), (30, 3.0, 7.0));

  // A stretch longer than what is known is empty where nothing is known.
  let longer = history.view(Duration::from_micros(u64::from(FRAME) * 120), None);
  assert_eq!(
    (longer.chart[0], longer.chart[29], longer.chart[30], longer.chart[59]),
    (0.0, 0.0, 3.0, 7.0)
  );
}

#[test]
fn commands_are_counted_between_two_times_the_game_was_asked() {
  let mut history = History::default();
  let counted = |first_tick: u64, commands: u64, micros: u64, calls: u64| ScriptCost {
    commands,
    command_micros: micros,
    by_command: vec![CommandCost {
      name: "getEntityCoords".to_owned(),
      calls,
      micros: micros / 2,
    }],
    ..script("racing", first_tick, &[1000; 10])
  };
  history.take(costs(1, 1, vec![counted(1, 100, 1000, 40)]), Some("racing"));
  history.take(costs(1, 11, vec![counted(11, 300, 3000, 140)]), Some("racing"));

  let monitor = history.view(last(10), Some("racing"));
  assert_eq!(monitor.frames, 10);
  assert_eq!((row(&monitor, "racing").commands, monitor.commands), (20.0, 20.0));
  let detail = monitor.detail.expect("the script asked about");
  assert_eq!(detail.in_commands_ms, 0.2);
  let command = &detail.commands[0];
  assert_eq!(
    (command.name.as_str(), command.calls, command.ms),
    ("getEntityCoords", 10.0, 0.1)
  );
  assert_eq!(history.view(Duration::from_secs(1), Some("nothing")).detail, None);
}

#[test]
fn what_is_known_already_is_not_taken_twice_and_another_measuring_starts_afresh() {
  let mut history = History::default();
  history.take(costs(1, 1, vec![script("a.js", 1, &[1000; 6])]), None);
  history.take(costs(1, 4, vec![script("a.js", 4, &[2000; 6])]), None);
  let joined = view(&history, 20);
  assert_eq!((joined.frames, history.asked()), (9, (1, 9)));
  assert_eq!(row(&joined, "a.js").per_frame_ms, (6.0 * 1.0 + 3.0 * 2.0) / 9.0);

  // Ticks 10 to 19 were never told: what is kept does not join up with what comes.
  history.take(costs(1, 20, vec![script("a.js", 20, &[3000; 2])]), None);
  assert_eq!((view(&history, 20).frames, history.asked()), (2, (1, 21)));

  history.take(costs(2, 1, vec![script("a.js", 1, &[4000; 3])]), None);
  let afresh = view(&history, 20);
  assert_eq!((afresh.frames, afresh.per_frame_ms, history.asked()), (3, 4.0, (2, 3)));
}

#[test]
fn a_turn_the_engine_stopped_at_the_budget_is_told_with_how_long_ago() {
  let mut history = History::default();
  let stuck = [1000, 199_500, 1000, 1000];
  history.take(
    costs(
      1,
      1,
      vec![script("stuck.js", 1, &stuck), script("slow.js", 1, &[150_000; 4])],
    ),
    None,
  );
  let monitor = view(&history, 4);
  assert_eq!(row(&monitor, "stuck.js").stopped_ago_s, Some(0.02));
  assert_eq!(row(&monitor, "slow.js").stopped_ago_s, None);
}

#[test]
fn each_run_of_code_on_request_has_a_row_and_what_is_over_stays_in_the_total() {
  let mut history = History::default();
  let run = |id: u32, name: Option<&str>, first_tick: u64, micros: u32| ScriptCost {
    run: Some(Run {
      id,
      name: name.map(str::to_owned),
    }),
    memory: None,
    ..script(&format!("<run {id}>"), first_tick, &[micros; 4])
  };
  let mut told = costs(1, 1, vec![script("a.js", 1, &[1000; 4])]);
  told.runs = vec![run(1, Some("where-am-i.js"), 1, 250), run(2, None, 1, 500)];
  told.totals = vec![1750; 4];
  history.take(told, None);
  let monitor = view(&history, 4);
  let shown: Vec<(&str, &str, Option<u32>)> = monitor
    .scripts
    .iter()
    .map(|row| (row.name.as_str(), row.title.as_str(), row.run))
    .collect();
  let expected = [
    ("a.js", "a.js", None),
    ("<run 2>", "Run 2", Some(2)),
    ("<run 1>", "where-am-i.js", Some(1)),
  ];
  assert_eq!(shown, expected);
  assert_eq!(monitor.per_frame_ms, 1.75);
  let held: Vec<u64> = monitor.scripts.iter().map(|row| row.memory).collect();
  assert_eq!(held, [HELD, RUNS_HELD, RUNS_HELD], "the runs share an engine");
  assert_eq!(monitor.memory, HELD + RUNS_HELD, "which is counted once");

  // The runs are over: their rows go, and the frames they ran in still cost what they did.
  let mut later = costs(1, 5, vec![script("a.js", 5, &[1000; 4])]);
  later.totals = vec![1000, 9000, 1000, 1000];
  history.take(later, None);
  let monitor = view(&history, 8);
  assert_eq!(monitor.scripts.len(), 1);
  assert_eq!(
    (monitor.slowest_ms, monitor.per_frame_ms),
    (9.0, (4.0 * 1.75 + 12.0) / 8.0)
  );
}

#[test]
fn a_script_that_is_gone_has_no_row_and_one_that_comes_later_counts_from_then() {
  let mut history = History::default();
  history.take(
    costs(1, 1, vec![script("a.js", 1, &[1000; 4]), script("b.js", 1, &[1000; 4])]),
    None,
  );
  history.take(
    costs(1, 5, vec![script("a.js", 5, &[1000; 4]), script("c.js", 7, &[4000; 2])]),
    None,
  );
  let monitor = view(&history, 8);
  let names: Vec<&str> = monitor.scripts.iter().map(|row| row.name.as_str()).collect();
  assert_eq!(names, ["a.js", "c.js"]);
  assert_eq!(
    (row(&monitor, "c.js").per_frame_ms, row(&monitor, "c.js").slowest_ms),
    (1.0, 4.0)
  );
}

#[test]
fn a_row_tells_the_bytes_its_engine_holds_and_how_they_grew_over_the_stretch() {
  let mut history = History::default();
  let holding = |first_tick: u64, bytes: u64| ScriptCost {
    memory: Some(bytes),
    ..script("a.js", first_tick, &[1000; 10])
  };
  history.take(costs(1, 1, vec![holding(1, 5 << 20)]), None);
  history.take(costs(1, 11, vec![holding(11, 6 << 20)]), None);
  history.take(
    costs(1, 21, vec![holding(21, 8 << 20), script("b.js", 21, &[1000; 10])]),
    None,
  );

  let latest = view(&history, 10);
  let megabytes = |bytes: f64| bytes / f64::from(1 << 20);
  let a = row(&latest, "a.js");
  assert_eq!((a.memory, megabytes(a.memory_grew)), (8 << 20, 2.0));
  assert_eq!(
    megabytes(row(&latest, "b.js").memory_grew),
    0.0,
    "it was asked about once"
  );
  assert_eq!(
    (latest.memory, latest.memory_limit),
    ((8 << 20) + HELD + RUNS_HELD, LIMIT)
  );

  // A stretch that began before the game was first asked counts from the first time.
  assert_eq!(megabytes(row(&view(&history, 30), "a.js").memory_grew), 3.0);
}
