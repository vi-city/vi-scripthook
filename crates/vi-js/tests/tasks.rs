// The stand-in for the game is called through the wrappers' invoker, as a handler is.
#![allow(unsafe_code)]

use std::{
  cell::{Cell, RefCell},
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use vi_js::Engine;
use vi_natives::{Boxed, HeldTask, PLAIN_TASK, Source, TaskHost, TaskType};

const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
/// What the stand-in returns as the first task it makes; the next is one more.
const FIRST_TASK: u64 = 0x7000;
/// The token of the first source the stand-in makes; the next is one more.
const FIRST_TOKEN: u64 = 0x5000;

/// The types the stand-in's script can name, by the hash of each name: the tasks of a ped, of a bool, of a
/// character's appearance, and of a vehicle's ratings, whose result is a reference.
const TASK_OF_PED: (u64, i32) = (0x50C4_00F3_3D4A_0D55, 1303);
const TASK_OF_BOOL: (u64, i32) = (0x4EA3_FF3F_5A0C_AF96, 1262);
const TASK_OF_APPEARANCE: (u64, i32) = (0xFB5F_29C7_C0D2_C90F, 3968);
const TASK_OF_RATINGS: (u64, i32) = (0x6007_D40C_464E_0F4D, 1527);

struct Stood {
  token: u64,
  cancelled: AtomicBool,
}

impl Source for Stood {
  fn token(&self) -> u64 {
    self.token
  }

  fn cancel(&self) {
    self.cancelled.store(true, Ordering::Relaxed);
  }
}

/// A task as a test has it be: what its status is, what its cells hold, and what its result refers to.
#[derive(Default)]
struct Task {
  status: Mutex<Option<u8>>,
  result: Mutex<Vec<u64>>,
  boxed: Mutex<Option<Boxed>>,
}

impl HeldTask for Task {
  fn status(&self) -> Option<u8> {
    *self.status.lock()
  }

  fn result(&self, cells: &mut [u64]) -> bool {
    cells.fill(0);
    for (cell, held) in cells.iter_mut().zip(self.result.lock().iter()) {
      *cell = *held;
    }
    self.status.lock().is_some()
  }

  fn boxed(&self) -> Option<Boxed> {
    self.boxed.lock().clone()
  }
}

thread_local! {
  /// The sources made, kept as the scripthook keeps one with its command's task.
  static SOURCES: RefCell<Vec<Arc<Stood>>> = const { RefCell::new(Vec::new()) };
  static NO_SOURCES: Cell<bool> = const { Cell::new(false) };
  static TASKS: RefCell<Vec<Arc<Task>>> = const { RefCell::new(Vec::new()) };
  /// The cells of every async command called.
  static CALLS: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) };
}

fn make() -> Option<Arc<dyn Source>> {
  if NO_SOURCES.get() {
    return None;
  }
  let made = SOURCES.with_borrow_mut(|made| {
    let source = Arc::new(Stood {
      token: FIRST_TOKEN + made.len() as u64,
      cancelled: AtomicBool::new(false),
    });
    made.push(source.clone());
    source
  });
  Some(made)
}

fn adopt(cell: u64) -> Option<Arc<dyn HeldTask>> {
  let place = usize::try_from(cell.checked_sub(FIRST_TASK)?).ok()?;
  TASKS.with_borrow(|tasks| tasks.get(place).cloned().map(|task| task as Arc<dyn HeldTask>))
}

fn type_index(hash: u64) -> Option<i32> {
  let named = [TASK_OF_PED, TASK_OF_BOOL, TASK_OF_APPEARANCE, TASK_OF_RATINGS];
  named.iter().find(|(of, _)| *of == hash).map(|(_, index)| *index)
}

fn type_of(index: i32) -> Option<TaskType> {
  let plain = [PLAIN_TASK, TASK_OF_PED.1, TASK_OF_BOOL.1, TASK_OF_APPEARANCE.1];
  let result_is_reference = index == TASK_OF_RATINGS.1;
  (result_is_reference || plain.contains(&index)).then_some(TaskType { result_is_reference })
}

/// A command that returns a task makes one that has not ended; the clock's hour is how many sources are cancelled,
/// for a script to see.
unsafe fn game(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash == GET_CLOCK_HOURS {
    ret[0] = SOURCES.with_borrow(|made| {
      made
        .iter()
        .filter(|source| source.cancelled.load(Ordering::Relaxed))
        .count() as u64
    });
    return;
  }
  CALLS.with_borrow_mut(|calls| calls.push(args.to_vec()));
  ret[0] = TASKS.with_borrow_mut(|tasks| {
    let task = Task::default();
    *task.status.lock() = Some(3);
    tasks.push(Arc::new(task));
    FIRST_TASK + tasks.len() as u64 - 1
  });
}

fn engine() -> Engine {
  // Set by whichever test runs first.
  let _ = vi_natives::set_invoker(game);
  let _ = vi_natives::set_sources(make);
  let _ = vi_natives::set_tasks(TaskHost {
    adopt,
    type_index,
    type_of,
  });
  SOURCES.set(Vec::new());
  NO_SOURCES.set(false);
  TASKS.set(Vec::new());
  CALLS.set(Vec::new());
  Engine::new(Duration::from_millis(200)).expect("the engine starts")
}

fn task(place: usize) -> Arc<Task> {
  TASKS.with_borrow(|tasks| tasks[place].clone())
}

/// Has the task end with this status and these cells of result.
fn end(place: usize, status: u8, result: &[u64]) {
  let task = task(place);
  *task.result.lock() = result.to_vec();
  *task.status.lock() = Some(status);
}

/// Runs the code, and gives what it has come to after each of the ticks at these milliseconds: `None` while it
/// waits.
struct Run {
  engine: Engine,
  id: u32,
  start: Instant,
}

impl Run {
  fn new(source: &str) -> Self {
    let engine = engine();
    let start = Instant::now();
    let id = engine.eval(source, None, start).expect("the code compiles");
    Self { engine, id, start }
  }

  fn after(&self, ms: u64) -> Option<Result<String, String>> {
    self.engine.tick(self.start + Duration::from_millis(ms));
    let came_to = self.engine.eval_result(self.id);
    came_to.map(|value| value.map(|text| text.replace(['\n', ' '], "")))
  }
}

/// What the code comes to at once, as one line of JSON.
fn run(source: &str) -> String {
  let run = Run::new(source);
  let value = run.engine.eval_result(run.id).expect("it finished at once");
  value.expect("it does not throw").replace(['\n', ' '], "")
}

#[test]
fn a_command_gives_a_promise_of_its_task_s_result_with_the_type_named_for_it() {
  let run =
    Run::new(r#"return await natives.clonePedAsync("000000000000AAAA000000000000BBBB", false, true, 0n, true);"#);
  // The token is none, and the index the one the script names a ped's task by.
  assert_eq!(CALLS.take(), [[0xAAAA, 0xBBBB, 0, 1, 0, 1, 0, TASK_OF_PED.1 as u64]]);
  assert_eq!(run.after(10), None);
  assert_eq!(run.after(20), None);

  end(0, 5, &[0x1111, 0x2222]);
  assert_eq!(
    run.after(30),
    Some(Ok(r#""00000000000011110000000000002222""#.to_owned()))
  );
}

#[test]
fn a_result_is_read_as_its_kind_and_no_wider_than_the_command_writes_it() {
  // A bool is one byte, and an appearance twelve: what is past them in the cells is not theirs.
  let run = Run::new(
    r#"
    const found = natives.textBlockRequestAsync(7);
    const appearance = natives.requestPedOutfitAsync("000000000000AAAA000000000000BBBB", 3);
    const nothing = natives.waitForClockDelayAsync(1, 20000);
    return [await found, await appearance, (await nothing) === undefined];
  "#,
  );
  assert_eq!(
    CALLS.take(),
    [
      vec![7, 0, TASK_OF_BOOL.1 as u64],
      vec![0xAAAA, 0xBBBB, 3, 0, TASK_OF_APPEARANCE.1 as u64],
      // The VM's own task, which has no result.
      vec![1, 20000, 0, PLAIN_TASK as i64 as u64],
    ]
  );
  end(0, 5, &[0xFFFF_FF00]);
  end(1, 5, &[0x1, 0xFFFF_FFFF_0000_0002]);
  end(2, 5, &[0x99]);
  assert_eq!(
    run.after(10),
    Some(Ok(r#"[false,"00000000000000010000000000000002",true]"#.to_owned()))
  );
}

#[test]
fn a_result_that_is_a_reference_gives_the_cells_of_what_it_refers_to_or_null() {
  let run = Run::new(
    r#"
    const vehicle = "000000000000AAAA000000000000BBBB";
    const ratings = await natives.getVehicleRatingsAsync(vehicle, 1, true, false);
    const none = await natives.getVehicleRatingsAsync(vehicle, 1, true, false);
    return [ratings.map(String), none];
  "#,
  );
  *task(0).boxed.lock() = Some(Boxed::Cells(vec![1, 2, 3]));
  end(0, 5, &[]);
  assert_eq!(run.after(10), None);
  *task(1).boxed.lock() = Some(Boxed::Null);
  end(1, 5, &[]);
  assert_eq!(run.after(20), Some(Ok(r#"[["1","2","3"],null]"#.to_owned())));
  assert_eq!(CALLS.take()[0], [0xAAAA, 0xBBBB, 1, 1, 0, 0, TASK_OF_RATINGS.1 as u64]);
}

#[test]
fn a_signal_cancels_the_task_and_the_promise_is_rejected_with_its_reason() {
  let run = Run::new(
    r#"
    const controller = new AbortController();
    const waited = natives.waitForClockDelayAsync(1, 20000, controller.signal);
    const before = natives.getClockHours();
    controller.abort("stop");
    try {
      await waited;
    } catch (reason) {
      return { before, cancelled: natives.getClockHours(), reason };
    }
  "#,
  );
  assert_eq!(CALLS.take(), [[1, 20000, FIRST_TOKEN, PLAIN_TASK as i64 as u64]]);
  assert_eq!(run.after(10), None);
  // The game ends the task of a cancelled source as cancelled.
  end(0, 6, &[]);
  assert_eq!(
    run.after(20),
    Some(Ok(r#"{"before":0,"cancelled":1,"reason":"stop"}"#.to_owned()))
  );
}

#[test]
fn a_task_that_ends_badly_rejects_the_promise() {
  let run = Run::new(
    r#"
    const told = [];
    for (const task of [1, 2, 3].map((clock) => natives.waitForClockDelayAsync(clock, 100))) {
      try {
        await task;
      } catch (error) {
        told.push(error.name + ": " + error.message);
      }
    }
    return told;
  "#,
  );
  end(0, 6, &[]);
  end(1, 7, &[]);
  *task(2).status.lock() = None;
  assert_eq!(
    run.after(10),
    Some(Ok(
      r#"["AbortError:thegamecancelledthetask","Error:thegameendedthetaskasfaulted","Error:thetaskcannolongerberead"]"#
        .to_owned()
    ))
  );
}

#[test]
fn a_call_that_cannot_be_made_rejects_the_promise_and_the_command_is_not_called() {
  let source = r#"
    const told = [];
    const calls = [
      // The script's program cannot name the type of a model's task.
      () => natives.requestModelAsync(5n),
      () => natives.waitForClockDelayAsync(1, 2, null, 46),
      () => natives.waitForClockDelayAsync(1),
      () => natives.waitForClockDelayAsync(1, 2, "0000000000005000"),
      () => natives.waitForClockDelayAsync(1, 2, AbortSignal.abort("stop")),
    ];
    for (const call of calls) {
      try {
        await call();
      } catch (error) {
        told.push(error instanceof Error ? error.message : error);
      }
    }
    return told;
  "#;
  assert_eq!(
    run(source),
    concat!(
      r#"["REQUEST_MODEL_ASYNC:thegamecannotbetoldthetypeofthiscommand'stask","#,
      r#""WAIT_FOR_CLOCK_DELAY_ASYNCtakes2argument(s)andasignal,not4","#,
      r#""WAIT_FOR_CLOCK_DELAY_ASYNC:delayMillisecondsismissing","#,
      r#""cancellationToken:expectedanAbortSignalornull","stop"]"#
    )
  );
  assert_eq!(CALLS.take(), [] as [Vec<u64>; 0]);
  assert_eq!(SOURCES.with_borrow(Vec::len), 0);
}

#[test]
fn the_raw_form_takes_all_the_command_does_and_gives_the_task() {
  let run = Run::new(
    r#"
    const controller = new AbortController();
    const task = natives.clonePedAsync_raw("000000000000AAAA000000000000BBBB", false, true, 0n, true, controller.signal, 1303);
    const pending = [task.status, task.cells(2).map(String)];
    await wait(5);
    controller.abort();
    return { pending, status: task.status, cells: task.cells(2).map(String), cancelled: natives.getClockHours() };
  "#,
  );
  assert_eq!(CALLS.take(), [[0xAAAA, 0xBBBB, 0, 1, 0, 1, FIRST_TOKEN, 1303]]);
  end(0, 5, &[0x1111, 0x2222]);
  assert_eq!(
    run.after(10),
    Some(Ok(
      r#"{"pending":[3,["0","0"]],"status":5,"cells":["4369","8738"],"cancelled":1}"#.to_owned()
    ))
  );
}

#[test]
fn the_raw_form_refuses_an_index_that_names_no_fitting_type_of_task() {
  let source = r#"
    const ped = "000000000000AAAA000000000000BBBB";
    const told = [];
    const calls = [
      // No type, a type that is no task's, and no index at all.
      () => natives.clonePedAsync_raw(ped, false, true, 0n, true, null, 99999),
      () => natives.clonePedAsync_raw(ped, false, true, 0n, true, null, 12),
      () => natives.clonePedAsync_raw(ped, false, true, 0n, true, null, "1303"),
      () => natives.clonePedAsync_raw(ped, false, true, 0n, true, null),
      // A task whose result is a reference, for a command that writes a handle, and the other way round.
      () => natives.clonePedAsync_raw(ped, false, true, 0n, true, null, 1527),
      () => natives.getVehicleRatingsAsync_raw(ped, 1, true, false, null, 1303),
      () => natives.waitForClockDelayAsync_raw(1, 2, null, -0x80000000 + 46, 5),
    ];
    for (const call of calls) {
      try {
        call();
      } catch (error) {
        told.push(error instanceof TypeError ? error.message : String(error));
      }
    }
    // Another task's type whose result is of the same kind is the script's to choose, and so is no result.
    natives.clonePedAsync_raw(ped, false, true, 0n, true, null, 1262);
    natives.clonePedAsync_raw(ped, false, true, 0n, true, null, -0x80000000 + 46);
    natives.getVehicleRatingsAsync_raw(ped, 1, true, false, null, 1527);
    return told;
  "#;
  assert_eq!(
    run(source),
    concat!(
      r#"["taskTypeIndex:99999isnottheindexofatask'stype","taskTypeIndex:12isnottheindexofatask'stype","#,
      r#""taskTypeIndex:expectedtheindexofatask'stype","taskTypeIndex:expectedtheindexofatask'stype","#,
      r#""taskTypeIndex:ataskofthetype1527cannotholdwhatCLONE_PED_ASYNCgives","#,
      r#""taskTypeIndex:ataskofthetype1303cannotholdwhatGET_VEHICLE_RATINGS_ASYNCgives","#,
      r#""WAIT_FOR_CLOCK_DELAY_ASYNCtakes4argument(s),not5"]"#
    )
  );
  assert_eq!(CALLS.with_borrow(Vec::len), 3);
}

#[test]
fn a_signal_is_passed_as_the_token_of_a_source_of_its_own_for_each_command() {
  let run = Run::new(
    r#"
    const signal = AbortSignal.timeout(0);
    natives.waitForClockDelayAsync_raw(1, 100, signal, -0x80000000 + 46);
    natives.waitForClockDelayAsync_raw(1, 200, signal, -0x80000000 + 46);
    natives.waitForClockDelayAsync_raw(1, 300, null, -0x80000000 + 46);
    await new Promise((resolve) => signal.addEventListener("abort", resolve));
    return natives.getClockHours();
  "#,
  );
  assert_eq!(run.after(5), Some(Ok("2".to_owned())));
  let plain = PLAIN_TASK as i64 as u64;
  assert_eq!(
    CALLS.take(),
    [
      [1, 100, FIRST_TOKEN, plain],
      [1, 200, FIRST_TOKEN + 1, plain],
      [1, 300, 0, plain]
    ]
  );
}

#[test]
fn a_game_that_gives_no_source_is_an_error_a_script_can_catch() {
  let engine = engine();
  NO_SOURCES.set(true);
  let source = r#"
    try {
      natives.waitForClockDelayAsync_raw(1, 20000, new AbortController().signal, -0x80000000 + 46);
    } catch (error) {
      return error.message;
    }
  "#;
  let id = engine.eval(source, None, Instant::now()).expect("the code compiles");
  let value = engine.eval_result(id).expect("it finished at once");
  assert_eq!(
    value.expect("it does not throw").replace(['\n', ' '], ""),
    r#""cancellationToken:thegamegavenosourceofcancellation""#
  );
  assert_eq!(CALLS.take(), [] as [Vec<u64>; 0]);
}
