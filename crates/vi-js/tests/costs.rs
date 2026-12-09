// The stand-in for the game is an `unsafe fn`, as the invoker it is given as must be.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::{Costs, Engine, Run, ScriptCost, Timers};

const FRAME: Duration = Duration::from_millis(16);

/// A game whose commands do nothing and answer zero.
unsafe fn game(_hash: u64, _args: &mut [u64], ret: &mut [u64]) {
  ret.fill(0);
}

fn engine(scripts: &[(&str, &str)], start: Instant) -> Engine {
  // Set by whichever test runs first.
  let _ = vi_natives::set_invoker(game);
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  for (name, source) in scripts {
    engine.run(name, source, start).expect("the script loads");
  }
  engine
}

/// Ticks `frames` times, a frame apart, from `start`, and returns the time of the last.
fn ticks(engine: &Engine, start: Instant, frames: u32) -> Instant {
  let mut now = start;
  for _ in 0..frames {
    now += FRAME;
    engine.tick(now);
  }
  now
}

fn of<'a>(costs: &'a Costs, name: &str) -> &'a ScriptCost {
  costs
    .scripts
    .iter()
    .find(|script| script.name == name)
    .expect("the script is among the costs")
}

#[test]
fn asking_starts_the_measuring_and_the_first_tick_seen_only_starts_the_clock() {
  let start = Instant::now();
  let engine = engine(&[("idle.js", "setInterval(() => {}, 1000);")], start);
  let now = ticks(&engine, start, 3);
  let asked = engine.costs(0, 0, None, now);
  assert!(asked.frames.is_empty(), "nothing was measured before it was asked for");
  assert_eq!(of(&asked, "idle.js").turns, Vec::<u32>::new());

  let now = ticks(&engine, now, 3);
  let costs = engine.costs(asked.series, 0, None, now);
  assert_eq!(costs.series, asked.series);
  assert_eq!((costs.first_tick, costs.frames.as_slice()), (1, &[16_000, 16_000][..]));
  let idle = of(&costs, "idle.js");
  assert_eq!((idle.first_tick, idle.turns.len()), (1, 2));
  assert_eq!(costs.budget, Duration::from_millis(200));
  assert_eq!(
    costs.totals, idle.turns,
    "the one script's turns are all the turns there were"
  );
}

#[test]
fn a_script_is_billed_for_the_commands_it_calls_and_the_one_asked_about_for_each() {
  let start = Instant::now();
  let caller = "setTick(() => { natives.setClockTime(1, 0, 0, false); natives.getClockHours(); });";
  let engine = engine(&[("caller.js", caller), ("quiet.js", "await wait(60000);")], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 5);
  let costs = engine.costs(asked.series, 0, Some("caller.js"), now);

  let caller = of(&costs, "caller.js");
  let turns = caller.turns.len() as u64;
  assert_eq!(turns, 4);
  assert_eq!(caller.commands, 2 * turns);
  let mut called: Vec<(&str, u64)> = caller
    .by_command
    .iter()
    .map(|command| (command.name.as_str(), command.calls))
    .collect();
  called.sort_unstable();
  assert_eq!(called, [("getClockHours", turns), ("setClockTime", turns)]);
  let each: u64 = caller.by_command.iter().map(|command| command.micros).sum();
  assert!(each <= caller.command_micros + 1, "the commands add up to the script's");
  assert!(caller.memory.is_some_and(|bytes| bytes > 0));

  let quiet = of(&costs, "quiet.js");
  assert_eq!((quiet.commands, quiet.by_command.len()), (0, 0));
}

#[test]
fn each_script_is_told_with_the_bytes_its_engine_holds() {
  let start = Instant::now();
  let big = "const kept = new Uint8Array(4 << 20); setInterval(() => kept.length, 1000);";
  let engine = engine(&[("big.js", big), ("small.js", "setInterval(() => {}, 1000);")], start);
  let costs = engine.costs(0, 0, None, start);
  let held = |name: &str| of(&costs, name).memory.expect("a script has an engine of its own");
  assert!(held("small.js") > 0);
  assert!(
    held("big.js") >= held("small.js") + (4 << 20),
    "four megabytes more: {} and {}",
    held("big.js"),
    held("small.js")
  );
  assert_eq!(costs.memory_limit, 64 << 20);
}

#[test]
fn what_an_engine_lets_go_of_is_counted_no_longer() {
  let start = Instant::now();
  let engine = engine(&[], start);
  let held = || engine.costs(0, 0, None, start).runs_memory;
  let before = held();
  assert!(before > 0);
  let run = |source: &str| {
    let id = engine.eval(source, None, start).expect("the code compiles");
    assert_eq!(engine.eval_result(id), Some(Ok("undefined".to_owned())));
  };
  run("globalThis.kept = new Uint8Array(4 << 20);");
  assert!(
    held() >= before + (4 << 20),
    "four megabytes more than {before}: {}",
    held()
  );
  run("globalThis.kept = null;");
  assert!(
    held() < before + (1 << 20),
    "the four megabytes are given back: {} after {before}",
    held()
  );
}

#[test]
fn only_what_came_after_the_tick_given_is_told_again() {
  let start = Instant::now();
  let engine = engine(&[("idle.js", "setInterval(() => {}, 1000);")], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 4);
  let first = engine.costs(asked.series, 0, None, now);
  assert_eq!(first.frames.len(), 3);

  let now = ticks(&engine, now, 2);
  let next = engine.costs(asked.series, 3, None, now);
  assert_eq!((next.first_tick, next.frames.len()), (4, 2));
  let idle = of(&next, "idle.js");
  assert_eq!((idle.first_tick, idle.turns.len()), (4, 2));

  let other = engine.costs(asked.series + 1, 3, None, now);
  assert_eq!(
    (other.first_tick, other.frames.len()),
    (1, 5),
    "another series is told all there is"
  );
}

#[test]
fn the_measuring_stops_when_it_is_asked_for_no_longer() {
  let start = Instant::now();
  let engine = engine(&[("idle.js", "setInterval(() => {}, 1000);")], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 3);
  engine.tick(now + Duration::from_secs(10));
  let again = engine.costs(asked.series, 0, None, now + Duration::from_secs(10));
  assert_ne!(again.series, asked.series);
  assert!(again.frames.is_empty());
}

#[test]
fn a_turn_takes_as_long_as_the_script_works_in_it() {
  let start = Instant::now();
  let busy = "setInterval(() => { const end = Date.now() + 5; while (Date.now() < end); }, 0);";
  let engine = engine(&[("busy.js", busy), ("idle.js", "setInterval(() => {}, 1000);")], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 4);
  let costs = engine.costs(asked.series, 0, None, now);
  let slowest = |name: &str| of(&costs, name).turns.iter().copied().max().unwrap_or_default();
  assert!(slowest("busy.js") >= 4000, "a turn of 5 ms: {}", slowest("busy.js"));
  assert!(
    slowest("idle.js") < 4000,
    "a turn with nothing to do: {}",
    slowest("idle.js")
  );
}

#[test]
fn what_a_script_waits_for_is_counted_by_what_it_asked_with() {
  let start = Instant::now();
  let script = "setTimeout(() => {}, 60000); setInterval(() => {}, 60000); setInterval(() => {}, 60000); \
                setTick(() => {}); await wait(60000);";
  let engine = engine(&[("waits.js", script)], start);
  let costs = engine.costs(0, 0, None, start);
  let expected = Timers {
    waits: 1,
    timeouts: 1,
    intervals: 2,
    ticks: 1,
  };
  assert_eq!(of(&costs, "waits.js").timers, expected);
}

#[test]
fn each_run_of_code_on_request_has_a_bill_of_its_own_under_its_number_and_name() {
  let start = Instant::now();
  let engine = engine(&[], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 2);
  let once = "setTick(() => natives.getClockHours());";
  let twice = "setInterval(() => { natives.getClockHours(); natives.getClockHours(); }, 0);";
  let first = engine.eval(once, Some("hours.js"), now).expect("the code compiles");
  let second = engine.eval(twice, None, now).expect("the code compiles");
  let now = ticks(&engine, now, 3);
  let costs = engine.costs(asked.series, 0, Some("<run 2>"), now);
  assert!(costs.scripts.is_empty());

  let [hours, unnamed] = costs.runs.as_slice() else {
    panic!("two runs last: {:?}", costs.runs);
  };
  let named = Run {
    id: first,
    name: Some("hours.js".to_owned()),
  };
  assert_eq!((hours.name.as_str(), hours.run.as_ref()), ("<run 1>", Some(&named)));
  assert_eq!((hours.commands, hours.timers.ticks, hours.memory), (3, 1, None));
  assert_eq!(unnamed.run, Some(Run { id: second, name: None }));
  assert_eq!((unnamed.commands, unnamed.timers.intervals), (6, 1));
  assert_eq!(unnamed.by_command[0].calls, 6);
  assert_eq!(unnamed.memory, None, "the runs share an engine");
  assert!(costs.runs_memory > 0);
}

#[test]
fn a_run_that_is_over_is_told_no_longer_but_its_turn_stays_in_the_totals() {
  let start = Instant::now();
  let engine = engine(&[], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 3);
  let id = engine
    .eval("natives.getClockHours()", Some("once.js"), now)
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("0".to_owned())));
  let now = ticks(&engine, now, 2);
  let costs = engine.costs(asked.series, 0, None, now);
  assert!(costs.runs.is_empty(), "it finished, and left no timer");
  assert_eq!(costs.totals.len(), costs.frames.len());
  assert!(costs.totals[1] > 0, "the turn it started in: {:?}", costs.totals);
  assert_eq!(costs.totals[0], 0);
}

#[test]
fn a_run_is_stopped_by_its_number_and_the_others_go_on() {
  let start = Instant::now();
  let engine = engine(&[], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 2);
  let ticking = "setTick(() => natives.getClockHours());";
  let stopped = engine
    .eval(ticking, Some("stopped.js"), now)
    .expect("the code compiles");
  let kept = engine.eval(ticking, Some("kept.js"), now).expect("the code compiles");
  let waiting = engine
    .eval("await wait(40); return 1;", None, now)
    .expect("the code compiles");
  let now = ticks(&engine, now, 2);
  let lasting: Vec<(u32, Option<String>)> = engine.runs().into_iter().map(|run| (run.id, run.name)).collect();
  let expected = [
    (stopped, Some("stopped.js".to_owned())),
    (kept, Some("kept.js".to_owned())),
    (waiting, None),
  ];
  assert_eq!(lasting, expected);

  assert!(engine.stop_run(stopped));
  assert!(engine.stop_run(waiting));
  assert!(!engine.stop_run(stopped), "it is stopped already");
  let now = ticks(&engine, now, 3);
  let costs = engine.costs(asked.series, 0, None, now);
  let [only] = costs.runs.as_slice() else {
    panic!("one run lasts: {:?}", costs.runs);
  };
  assert_eq!(only.run.as_ref().map(|run| run.id), Some(kept));
  assert_eq!(only.commands, 5);
  assert_eq!(
    engine.eval_result(waiting),
    None,
    "what a stopped run would have come to is dropped"
  );
  assert_eq!(engine.runs().len(), 1);
}

#[test]
fn a_function_of_another_script_is_on_the_bill_of_the_script_that_calls_it() {
  let start = Instant::now();
  let library = "export function hours() { return natives.getClockHours(); }";
  let user = "import { hours } from 'script:library'; setTick(() => hours());";
  let engine = engine(&[("library.js", library), ("user.js", user)], start);
  let asked = engine.costs(0, 0, None, start);
  let now = ticks(&engine, start, 4);
  let costs = engine.costs(asked.series, 0, None, now);
  assert_eq!(of(&costs, "library.js").commands, 0);
  assert_eq!(of(&costs, "user.js").commands, 3);
}
