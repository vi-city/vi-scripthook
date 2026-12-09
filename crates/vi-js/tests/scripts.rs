// The stand-in for the game reads and writes through the pointers the engine passes, as a handler does.
#![allow(unsafe_code)]

use std::{
  cell::{Cell, RefCell},
  collections::HashMap,
  ffi::{CStr, c_char},
  time::{Duration, Instant},
};

use vi_core::call::{Vector3, Vector4};
use vi_js::Engine;

const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const SET_CLOCK_TIME: u64 = 0x04D2_1127_C5AD_3A60;
const GET_LOCAL_PLAYER_PED: u64 = 0x6471_F11F_F69D_8A77;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const GET_HASH_KEY: u64 = 0x36D4_0BF6_D8EA_1B16;
const GET_MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
const GET_POSIX_TIME: u64 = 0x587B_1BAA_6FCC_752B;
const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
const GET_CURR_WEATHER_STATE: u64 = 0xCBD0_EB0D_F539_864D;
const DOES_ENTITY_EXIST: u64 = 0xD1F0_E988_2BD4_2914;
const SET_HOUR_IN_EPOCH_SECONDS: u64 = 0xCE75_0273_2F02_8AF2;
const FILL_KEYED_LOOKUP_RECORD_HEADER: u64 = 0xCF7B_019C_E3A9_2DC9;
const GET_KEYED_RECORD_STATE_DWORDS: u64 = 0xF775_795F_F626_DC2A;
const TRY_GET_SCOPED_PROP_PLACEMENT: u64 = 0xD8EC_7AB1_44E0_E2FC;
const TRY_GET_SCOPED_SCENARIO_PLACEMENT: u64 = 0x03E9_775F_2B42_18A4;
const REMOVE_WEAPON_FROM_PED_BY_GUID: u64 = 0x6E7E_EB7A_AE3C_48EA;
const CONJUGATE_QUATERNION: u64 = 0xD428_C97C_C219_B340;

thread_local! {
  static ANSWERS: RefCell<HashMap<u64, Vec<u64>>> = RefCell::new(HashMap::new());
  static CALLS: RefCell<Vec<(u64, Vec<u64>)>> = const { RefCell::new(Vec::new()) };
  static FRAME: Cell<u64> = const { Cell::new(0) };
}

/// Records the call, answers with the cells the test set, and for some commands writes as their handlers do.
unsafe fn game(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.with_borrow_mut(|calls| calls.push((hash, args.to_vec())));
  ANSWERS.with_borrow(|answers| {
    if let Some(cells) = answers.get(&hash) {
      ret.copy_from_slice(&cells[..ret.len()]);
    }
  });
  if hash == GET_FRAME_COUNT {
    ret[0] = FRAME.get();
  }
  // SAFETY: the engine under test passes pointers to live values of these layouts, which is what is being tested.
  unsafe {
    match hash {
      GET_HASH_KEY if args[0] != 0 => {
        let string = args[0] as *const u8;
        assert!(*string.add(0x14) & 0x04 != 0, "the characters are behind a pointer");
        let characters = *string.add(0x28).cast::<*const c_char>();
        ret[0] = CStr::from_ptr(characters).to_bytes().len() as u64;
      }
      GET_MODEL_DIMENSIONS => {
        *(args[1] as *mut [f32; 4]) = [1.0, 2.0, 3.0, 99.0];
        *(args[2] as *mut [f32; 4]) = [4.0, 5.0, 6.0, 99.0];
      }
      GET_POSIX_TIME => {
        for (cell, value) in args.iter().zip([2026, 12, 9, 13, 37, 5]) {
          *(*cell as *mut i32) = value;
        }
      }
      SET_HOUR_IN_EPOCH_SECONDS => *(args[0] as *mut i32) += args[1] as i32,
      // The handler writes the 12 bytes of the record, and no more.
      FILL_KEYED_LOOKUP_RECORD_HEADER => *(args[1] as *mut [u32; 3]) = [0x11, 0x22, 0x33],
      GET_KEYED_RECORD_STATE_DWORDS => {
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], 42);
        *(args[1] as *mut [u32; 3]) = [0x12, 0x8000_0001, u32::MAX];
        ret[0] = 1;
      }
      TRY_GET_SCOPED_PROP_PLACEMENT | TRY_GET_SCOPED_SCENARIO_PLACEMENT if args[0] == 42 => {
        assert_eq!(args.len(), 3);
        assert_eq!(args[1], 7);
        let [xy, zw] = Vector3::new(1.25, -2.5, 3.75).to_cells();
        let heading = u64::from((-1.5_f32).to_bits());
        *(args[2] as *mut [u64; 6]) = [xy, zw, u64::MAX, heading, u64::MAX, u64::MAX];
        ret[0] = 1;
      }
      REMOVE_WEAPON_FROM_PED_BY_GUID if args[2] != 0 => ret[0] = (*(args[2] as *const [u64; 2]))[1],
      _ => {}
    }
  }
}

fn engine(answers: &[(u64, &[u64])]) -> Engine {
  // Set by whichever test runs first.
  let _ = vi_natives::set_invoker(game);
  ANSWERS.set(answers.iter().map(|(hash, cells)| (*hash, cells.to_vec())).collect());
  CALLS.set(Vec::new());
  Engine::new(Duration::from_millis(200)).expect("the engine starts")
}

/// The arguments of every call of `SET_CLOCK_TIME`, which the scripts here use to show what they computed.
fn shown() -> Vec<Vec<u64>> {
  let calls = CALLS.take();
  calls
    .into_iter()
    .filter(|(hash, _)| *hash == SET_CLOCK_TIME)
    .map(|(_, args)| args)
    .collect()
}

#[test]
fn a_script_calls_commands_with_its_own_values_and_gets_theirs() {
  let position = Vector3::new(1.5, -2.0, 30.0).to_cells();
  let engine = engine(&[
    (GET_CLOCK_HOURS, &[14]),
    (GET_LOCAL_PLAYER_PED, &[0xAAAA, 0xBBBB]),
    (GET_ENTITY_COORDS, &position),
  ]);
  let script = r#"
    const ped = natives.getLocalPlayerPed();
    const at = natives.getEntityCoords(ped, true);
    const same = ped === "000000000000AAAA000000000000BBBB" && at.y === -2 && at instanceof Vector3;
    natives.setClockTime(natives.getClockHours(), at.x * 2, at.z, same);
  "#;
  engine
    .run("values.js", script, Instant::now())
    .expect("the script loads");
  let calls = CALLS.with_borrow(Clone::clone);
  assert!(calls.contains(&(GET_ENTITY_COORDS, vec![0xAAAA, 0xBBBB, 1])));
  assert_eq!(shown(), [[14, 3, 30, 1]]);
}

#[test]
fn a_wait_resumes_the_script_in_a_later_tick_and_not_before() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = "natives.setClockTime(1, 0, 0, false); await wait(100); natives.setClockTime(2, 0, 0, false);";
  engine.run("wait.js", script, start).expect("the script loads");
  assert_eq!(shown(), [[1, 0, 0, 0]]);
  engine.tick(start + Duration::from_millis(50));
  assert_eq!(shown(), Vec::<Vec<u64>>::new());
  engine.tick(start + Duration::from_millis(150));
  assert_eq!(shown(), [[2, 0, 0, 0]]);
}

#[test]
fn a_wait_of_nothing_still_yields_to_the_next_tick() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = "for (let i = 0; ; i++) { natives.setClockTime(i, 0, 0, false); await wait(0); }";
  engine.run("loop.js", script, start).expect("the script loads");
  engine.tick(start);
  engine.tick(start + Duration::from_millis(1));
  assert_eq!(shown(), [[0, 0, 0, 0], [1, 0, 0, 0], [2, 0, 0, 0]]);
}

#[test]
fn strings_go_in_and_what_a_command_writes_through_references_comes_back() {
  let engine = engine(&[]);
  let script = r#"
    const length = natives.getHashKey("adder");
    const [minimum, maximum] = natives.getModelDimensions(0x1234n);
    natives.setClockTime(length, minimum.y, maximum.z, false);
    const [year, month, day, hour, minute, second] = natives.getPosixTime();
    natives.setClockTime(year - month, day + hour, minute + second, false);
    const seconds = natives.setHourInEpochSeconds(100, 7);
    natives.setClockTime(seconds, 0, 0, false);
  "#;
  engine
    .run("pointers.js", script, Instant::now())
    .expect("the script loads");
  assert_eq!(shown(), [[5, 2, 6, 0], [2014, 22, 42, 0], [107, 0, 0, 0]]);
}

#[test]
fn what_a_script_only_carries_is_hex_digits_and_null_is_zero() {
  let turned = Vector4 {
    x: -1.0,
    y: -2.0,
    z: -3.0,
    w: 4.0,
  };
  let engine = engine(&[
    (GET_LOCAL_PLAYER_PED, &[0xAAAA, 0xBBBB]),
    (FILL_KEYED_LOOKUP_RECORD_HEADER, &[1]),
    (CONJUGATE_QUATERNION, &turned.to_cells()),
  ]);
  let script = r#"
    const ped = natives.getLocalPlayerPed();
    const [filled, record] = natives.fillKeyedLookupRecordHeader(5);
    const removed = natives.removeWeaponFromPedByGuid(ped, "00000000000000030000000000000004", 9);
    const none = natives.removeWeaponFromPedByGuid(ped, null, 9);
    const turned = natives.conjugateQuaternion({ x: 1, y: 2, z: 3, w: 4 });
    natives.setClockTime(removed, none, turned.w, record === "00000022000000110000000000000033");
    natives.setClockTime(natives.getHashKey(null), natives.getHashKey(), 0, filled);
    natives._0x12B59CE98E74147F(null);
    natives._0x12B59CE98E74147F();
  "#;
  engine
    .run("carried.js", script, Instant::now())
    .expect("the script loads");
  let calls = CALLS.with_borrow(Clone::clone);
  // A reference that may be zero is zero for `null`, and the address of the value otherwise.
  assert!(calls.contains(&(REMOVE_WEAPON_FROM_PED_BY_GUID, vec![0xAAAA, 0xBBBB, 0, 9])));
  let rotation = Vector4 {
    x: 1.0,
    y: 2.0,
    z: 3.0,
    w: 4.0,
  };
  assert!(calls.contains(&(CONJUGATE_QUATERNION, rotation.to_cells().to_vec())));
  let noop_calls = calls.iter().filter(|(hash, _)| *hash == 0x12B5_9CE9_8E74_147F);
  assert_eq!(
    noop_calls.map(|(_, args)| args.as_slice()).collect::<Vec<_>>(),
    [[0], [0]]
  );
  assert_eq!(shown(), [[4, 0, 4, 1], [0, 0, 0, 1]]);
}

#[test]
fn a_call_a_script_gets_wrong_is_an_error_it_can_catch() {
  let engine = engine(&[]);
  let script = r#"
    const wrong = [
      () => natives.setClockTime("noon", 0, 0, false),
      () => natives.setClockTime(12),
      () => natives.getClockHours(12),
      () => natives.getEntityCoords("not an entity", true),
      () => natives.applyScriptContextSlotParameters(0n),
      () => natives._0x12B59CE98E74147F(0n),
    ];
    let caught = 0;
    for (const call of wrong) {
      try { call(); } catch (error) { if (error instanceof TypeError) caught++; }
    }
    natives.setClockTime(caught, 0, 0, false);
  "#;
  engine
    .run("wrong.js", script, Instant::now())
    .expect("the script loads");
  assert_eq!(shown(), [[6, 0, 0, 0]]);
}

#[test]
fn a_script_that_does_not_load_says_why_and_the_engine_goes_on() {
  let engine = engine(&[]);
  let now = Instant::now();
  assert!(engine.run("syntax.js", "let = ;", now).is_err());
  let thrown = engine
    .run("throws.js", "throw new Error('boom')", now)
    .expect_err("the script throws");
  assert!(thrown.0.contains("boom"), "{thrown}");
  engine
    .run(
      "fine.js",
      "console.log('still', 'here', 1); natives.setClockTime(9, 0, 0, false);",
      now,
    )
    .expect("loads");
  assert_eq!(shown(), [[9, 0, 0, 0]]);
}

#[test]
fn a_script_that_never_yields_is_stopped_and_the_others_have_their_turn_all_the_same() {
  let engine = engine(&[]);
  let start = Instant::now();
  assert!(engine.run("spin.js", "while (true) {}", start).is_err());
  engine
    .run("late.js", "await wait(0); while (true) {}", start)
    .expect("it yields once");
  engine
    .run("fine.js", "await wait(0); natives.setClockTime(3, 0, 0, false);", start)
    .expect("the script loads");
  // Each script has its own time: the one that spins spends its own, and the other has its turn in the same tick.
  engine.tick(start + Duration::from_millis(1));
  assert_eq!(shown(), [[3, 0, 0, 0]]);
  assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn scripts_share_nothing_but_the_game() {
  let engine = engine(&[]);
  let now = Instant::now();
  engine
    .run(
      "first.js",
      "const mine = 1; globalThis.shared = 5; Array.prototype.spoilt = true;",
      now,
    )
    .expect("the script loads");
  let script = "natives.setClockTime(typeof mine, typeof shared, typeof [].spoilt, false);";
  let script = script.replace("typeof mine", "typeof mine === 'undefined' ? 1 : 0");
  let script = script.replace("typeof shared", "typeof shared === 'undefined' ? 1 : 0");
  let script = script.replace("typeof [].spoilt", "typeof [].spoilt === 'undefined' ? 1 : 0");
  engine.run("second.js", &script, now).expect("the script loads");
  assert_eq!(shown(), [[1, 1, 1, 0]]);
  assert!(
    engine.run("import.js", "import other from './first.js';", now).is_err(),
    "a script of one file has no folder to import from"
  );
}

/// The ticks at these milliseconds after `start`, and what the scripts showed in each.
fn ticks(engine: &Engine, start: Instant, at: &[u64]) -> Vec<Vec<Vec<u64>>> {
  at.iter()
    .map(|&ms| {
      engine.tick(start + Duration::from_millis(ms));
      shown()
    })
    .collect()
}

#[test]
fn a_timeout_calls_once_with_its_arguments_unless_it_is_cleared() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = r#"
    const show = (first, second) => natives.setClockTime(first, second, 0, false);
    setTimeout(show, 100, 7, 8);
    const never = setTimeout(show, 100, 9, 9);
    clearTimeout(never);
    natives.setClockTime(typeof never === "number" ? 1 : 0, 0, 0, false);
  "#;
  engine.run("timeout.js", script, start).expect("the script loads");
  assert_eq!(shown(), [[1, 0, 0, 0]]);
  let none: Vec<Vec<u64>> = Vec::new();
  assert_eq!(
    ticks(&engine, start, &[50, 150, 300]),
    [none.clone(), vec![vec![7, 8, 0, 0]], none]
  );
}

#[test]
fn an_interval_calls_each_period_without_making_up_for_late_ticks_until_it_is_cleared() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = r#"
    let calls = 0;
    const every = setInterval(() => {
      natives.setClockTime(++calls, 0, 0, false);
      if (calls === 3) clearInterval(every);
    }, 100);
  "#;
  engine.run("interval.js", script, start).expect("the script loads");
  let once = |call: u64| vec![vec![call, 0, 0, 0]];
  // The tick at 1000 comes nine periods late and is one call; the next is due a period after it.
  assert_eq!(
    ticks(&engine, start, &[50, 100, 150, 1000, 1050, 1100, 1300]),
    [vec![], once(1), vec![], once(2), vec![], once(3), vec![]]
  );
}

#[test]
fn a_timer_may_be_stopped_by_another_that_is_due_in_the_same_tick() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = r#"
    let second;
    setTimeout(() => { clearTimeout(second); natives.setClockTime(1, 0, 0, false); }, 10);
    second = setTimeout(() => natives.setClockTime(2, 0, 0, false), 10);
  "#;
  engine.run("stop.js", script, start).expect("the script loads");
  assert_eq!(ticks(&engine, start, &[20, 40]), [vec![vec![1, 0, 0, 0]], vec![]]);
}

#[test]
fn a_callback_that_throws_or_is_no_function_harms_no_other_timer() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = r#"
    setTimeout(() => { throw new Error("boom"); }, 10);
    setTimeout(() => natives.setClockTime(1, 0, 0, false), 10);
    let refused = 0;
    for (const set of [setTimeout, setInterval, setTick]) {
      try { set("natives.setClockTime(9, 9, 9, false)", 10); } catch (error) { if (error instanceof TypeError) refused++; }
    }
    natives.setClockTime(refused, 0, 0, false);
    await wait(10);
    natives.setClockTime(2, 0, 0, false);
  "#;
  engine.run("throws.js", script, start).expect("the script loads");
  assert_eq!(shown(), [[3, 0, 0, 0]]);
  assert_eq!(
    ticks(&engine, start, &[20, 40]),
    [vec![vec![1, 0, 0, 0], vec![2, 0, 0, 0]], vec![]]
  );
}

#[test]
fn a_tick_function_is_called_once_a_tick_and_waits_for_what_it_returns() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = r#"
    let calls = 0;
    const each = setTick(() => {
      natives.setClockTime(++calls, 0, 0, false);
      if (calls === 2) clearTick(each);
    });
    let slow = 0;
    setTick(async () => {
      natives.setClockTime(0, ++slow, 0, false);
      await wait(25);
    });
  "#;
  engine.run("tick.js", script, start).expect("the script loads");
  assert_eq!(shown(), Vec::<Vec<u64>>::new(), "the first call is in the next tick");
  let (fast, slow) = (|call: u64| vec![call, 0, 0, 0], |call: u64| vec![0, call, 0, 0]);
  assert_eq!(
    ticks(&engine, start, &[10, 20, 30, 40, 50]),
    [vec![fast(1), slow(1)], vec![fast(2)], vec![], vec![], vec![slow(2)]]
  );
}

#[test]
fn a_tick_function_that_throws_is_not_called_again() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script =
    "let calls = 0; setTick(() => { natives.setClockTime(++calls, 0, 0, false); throw new Error('boom'); });";
  engine.run("tick.js", script, start).expect("the script loads");
  assert_eq!(
    ticks(&engine, start, &[10, 20, 30]),
    [vec![vec![1, 0, 0, 0]], vec![], vec![]]
  );
}

/// The scripts of `examples/` are what a person copies first: each must load and, given frames, run to its end.
#[test]
fn the_selftest_example_runs_to_its_summary() {
  let source = include_str!("../../../examples/selftest.js");
  let engine = engine(&[(GET_LOCAL_PLAYER_PED, &[0xAAAA, 0xBBBB]), (DOES_ENTITY_EXIST, &[1])]);
  let start = Instant::now();
  engine.run("selftest.js", source, start).expect("the script loads");
  for frame in 1..=400 {
    FRAME.set(frame);
    engine.tick(start + Duration::from_millis(20 * frame));
  }
  // The weather is the last thing it asks the game.
  assert!(CALLS.take().iter().any(|(hash, _)| *hash == GET_CURR_WEATHER_STATE));
}

#[test]
fn the_position_example_reports_every_second() {
  let source = include_str!("../../../examples/position.js");
  let engine = engine(&[(GET_LOCAL_PLAYER_PED, &[0xAAAA, 0xBBBB])]);
  let start = Instant::now();
  engine.run("position.js", source, start).expect("the script loads");
  for second in 1..=3 {
    engine.tick(start + Duration::from_secs(second));
  }
  let coords = CALLS
    .take()
    .into_iter()
    .filter(|(hash, _)| *hash == GET_ENTITY_COORDS)
    .count();
  assert_eq!(coords, 4);
}

#[test]
fn replacing_the_engine_stops_its_scripts_and_starts_clean() {
  let first = engine(&[]);
  let start = Instant::now();
  let script = "globalThis.kept = 7; for (let i = 0; ; i++) { natives.setClockTime(i, 0, 0, false); await wait(0); }";
  first.run("loop.js", script, start).expect("the script loads");
  first.tick(start + Duration::from_millis(1));
  assert_eq!(shown(), [[0, 0, 0, 0], [1, 0, 0, 0]]);

  drop(first);
  let second = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let script = "natives.setClockTime(typeof kept === 'undefined' ? 100 : 0, 0, 0, false);";
  second.run("fresh.js", script, start).expect("the script loads");
  second.tick(start + Duration::from_millis(2));
  assert_eq!(shown(), [[100, 0, 0, 0]]);
}

#[test]
fn an_engine_goes_on_from_another_thread() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = "for (let i = 0; ; i++) { natives.setClockTime(i, 0, 0, false); await wait(0); }";
  engine.run("loop.js", script, start).expect("the script loads");
  assert_eq!(shown(), [[0, 0, 0, 0]]);

  let elsewhere = std::thread::spawn(move || {
    engine.tick(start + Duration::from_millis(1));
    engine.tick(start + Duration::from_millis(2));
    (shown(), engine)
  });
  let (calls, engine) = elsewhere.join().expect("the other thread ran the engine");
  assert_eq!(calls, [[1, 0, 0, 0], [2, 0, 0, 0]]);
  engine.tick(start + Duration::from_millis(3));
  assert_eq!(shown(), [[3, 0, 0, 0]]);
}

#[test]
fn code_run_on_request_gives_its_value_or_what_it_threw() {
  let engine = engine(&[(GET_CLOCK_HOURS, &[14])]);
  let start = Instant::now();
  let run = |source: &str| {
    let id = engine.eval(source, None, start).expect("the code compiles");
    engine.eval_result(id).expect("it finished at once")
  };
  // An expression, statements with a return, and values JSON has no word for.
  assert_eq!(run("natives.getClockHours() + 1"), Ok("15".to_owned()));
  assert_eq!(
    run("const hours = natives.getClockHours(); return { hours };"),
    Ok(
      "{
  \"hours\": 14
}"
      .to_owned()
    )
  );
  assert_eq!(run("0x10n"), Ok("\"16n\"".to_owned()));
  assert_eq!(run("let nothing;"), Ok("undefined".to_owned()));
  let thrown = run("null.missing").expect_err("it throws");
  assert!(thrown.contains("TypeError"), "{thrown}");
  assert!(engine.eval("let = ;", None, start).is_err());
}

#[test]
fn code_run_on_request_can_wait_and_call_a_script_it_imports() {
  let engine = engine(&[]);
  let start = Instant::now();
  let script = "globalThis.counter = 41; export function next() { return ++counter; }";
  engine.run("counter.js", script, start).expect("the script loads");
  let id = engine
    .eval(
      "const { next } = await import('script:counter'); await wait(100); return next();",
      None,
      start,
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), None);
  engine.tick(start + Duration::from_millis(150));
  assert_eq!(engine.eval_result(id), Some(Ok("42".to_owned())));
  assert_eq!(engine.eval_result(id), None, "a result is taken once");
}

#[test]
fn keyed_record_state_returns_three_unsigned_fields() {
  let engine = engine(&[]);
  let id = engine
    .eval(
      "const [ok, state] = natives.getKeyedRecordStateDwords(42);
       return ok && state.first === 18 && state.second === 2147483649 && state.flags === 4294967295;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn scoped_placement_returns_position_and_heading_for_both_commands() {
  let engine = engine(&[]);
  let id = engine
    .eval(
      "for (const lookup of [natives.tryGetScopedPropPlacement, natives.tryGetScopedScenarioPlacement]) {
         const [ok, { position, heading }] = lookup(42, 7);
         if (!ok || position.x !== 1.25 || position.y !== -2.5 || position.z !== 3.75 || heading !== -1.5)
           return false;
         const [found, empty] = lookup(0, 7);
         if (found || empty.position.x !== 0 || empty.heading !== 0) return false;
       }
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn every_command_is_on_natives_under_its_name_and_its_aliases() {
  let engine = engine(&[(GET_LOCAL_PLAYER_PED, &[0xAAAA, 0xBBBB])]);
  let id = engine
    .eval("Object.keys(natives).length", None, Instant::now())
    .expect("the code compiles");
  // An async command is there twice under each name: as what gives a promise, and as what gives the task.
  let forms = |native: &vi_natives::NativeInfo| if native.task.is_some() { 2 } else { 1 };
  let names = vi_natives::NATIVES
    .iter()
    .map(|native| forms(native) * (1 + native.aliases.len()));
  let names: usize = names.sum();
  assert_eq!(engine.eval_result(id), Some(Ok(names.to_string())));

  // An alias is the command's own function under another name.
  let same =
    "natives.playerPedId === natives.getLocalPlayerPed && natives.playerPedId() === natives.getLocalPlayerPed()";
  let id = engine.eval(same, None, Instant::now()).expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));

  let by_hash = vi_natives::NATIVES
    .iter()
    .find(|native| native.name.starts_with("_0x"))
    .expect("the prototypes have commands known only by their hash");
  let id = engine
    .eval(&format!("typeof natives.{}", by_hash.name), None, Instant::now())
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("\"function\"".to_owned())));
}
