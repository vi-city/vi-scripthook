//! `unsafe`: the test invoker writes the fixed output record provided by the wrapper.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{EmergentEntryData, EmergentEntryUnavailable, INDEXED_EMERGENT_ENTRY, Vector3};

thread_local! {
  static IN_SCOPE: Cell<bool> = const { Cell::new(false) };
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn scope(key: u32, index: u32, call: &mut dyn FnMut()) -> Result<(), EmergentEntryUnavailable> {
  if key == 9 {
    return Err(EmergentEntryUnavailable);
  }
  if key == 7 && index < 2 {
    IN_SCOPE.set(true);
    call();
    IN_SCOPE.set(false);
  }
  Ok(())
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, INDEXED_EMERGENT_ENTRY);
  assert!(IN_SCOPE.get());
  let [7, 1, address] = *args else {
    panic!("expected a valid key, index and output pointer")
  };
  assert_eq!(address % 16, 0);
  // SAFETY: the wrapper reserved a writable, aligned 64-byte output until the call returns.
  let entry = unsafe { &mut *(address as *mut EmergentEntryData) };
  let [xy, zw] = Vector3::new(5.0, -6.0, 7.0).to_cells();
  *entry = EmergentEntryData::from_cells([
    xy,
    zw,
    u64::from(90.0f32.to_bits()) | (12 << 32),
    u64::MAX,
    42,
    u64::from_le_bytes([5, 1, 0, 1, 0, 0, 0, 0]),
    3 | (u64::from(2.5f32.to_bits()) << 32),
    0,
  ]);
  ret[0] = 1;
  CALLS.set(CALLS.get() + 1);
}

fn eval(engine: &Engine, script: &str) {
  let id = engine.eval(script, None, Instant::now()).expect("script to run");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert!(!IN_SCOPE.get());
}

#[test]
fn emergent_entry_checks_the_index_before_writing_the_aligned_record() {
  vi_natives::set_invoker(invoke).expect("the test invoker");
  // SAFETY: the stand-in calls only for its live table and while IN_SCOPE is set.
  unsafe { vi_natives::set_emergent_entry_scope(scope) }.expect("the test scope");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == INDEXED_EMERGENT_ENTRY)
    .unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(tableKey: number, entryIndex: number): [boolean, EmergentEntryData]")
  );
  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  eval(
    &engine,
    "const [found, entry] = natives.tryGetIndexedEmergentEntryData(7, 1);
     return found && entry.position.x === 5 && entry.position.y === -6 && entry.position.z === 7 &&
       entry.headingDegrees === 90 && entry.word20 === 12 && entry.word24 === 18446744073709551615n &&
       entry.word32 === 42n && entry.byte40 === 5 && entry.flags.join(',') === 'true,false,true,false' &&
       entry.state === 3 && entry.durationSeconds === 2.5;",
  );
  eval(
    &engine,
    "const call = natives.tryGetIndexedEmergentEntryData;
     for (const [table, index] of [[7, 2], [7, -1], [-1, 1], [8, 1]]) {
       const [found, entry] = call(table, index);
       if (found || entry.position.x !== 0 || entry.word24 !== 0n) return false;
     }
     for (const args of [[7], [7, 1.5], [7, 4294967297], [4294967303, 1], [7, '1']]) {
       try { call(...args); return false; } catch (error) {
         if (!(error instanceof TypeError)) return false;
       }
     }
     try { call(9, 1); } catch (error) { return error.message.includes('lookup is unavailable'); }
     return false;",
  );
  assert_eq!(CALLS.get(), 1);
  let mut entry = EmergentEntryData::default();
  let found = vi_natives::with_emergent_entry(7, 1, || {
    // SAFETY: the registered scope holds table 7 and entry 1 until this call returns.
    unsafe { vi_natives::commands::try_get_indexed_emergent_entry_data(7, 1, &mut entry) }
  });
  assert_eq!(found, Ok(Some(true)));
  assert_eq!(entry.heading_degrees(), 90.0);
  assert_eq!(CALLS.get(), 2);
}
