//! The mock provides managed storage only for the duration of the native output scope.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;

thread_local! {
  static TRACE: Cell<u64> = const { Cell::new(0) };
}

fn scope(kind: vi_natives::signature::ManagedOutput, call: &mut dyn FnMut()) {
  assert_eq!(kind, vi_natives::signature::ManagedOutput::FactionTrace);
  let mut entries = [0u64; 6];
  entries[1] = (2u64 << 32) | 2;
  entries[2] = 4;
  entries[5] = (19u64 << 32) | u64::from((-7i32) as u32);
  let mut trace = [0u64; 11];
  trace[1] = 37;
  trace[3] = 0x5678u64 << 32;
  trace[4] = entries.as_ptr() as u64;
  trace[5..7].copy_from_slice(&vi_natives::Vector3::new(1.5, -2.0, 3.25).to_cells());
  TRACE.set(trace.as_ptr() as u64);
  call();
  TRACE.set(0);
  // SAFETY: the callback has returned. Clearing the mock storage distinguishes a copy from a borrowed result.
  unsafe {
    trace.as_mut_ptr().add(1).write_volatile(0);
    entries.as_mut_ptr().add(5).write_volatile(0);
  }
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0xB508_B676_6FBB_CC27);
  assert_eq!(args.len(), 4);
  assert_ne!(TRACE.get(), 0, "the handler must only run inside the scope");
  if args[2] != 0 {
    // SAFETY: the bridge provides a live, writable output cell.
    unsafe { (args[3] as *mut u64).write(TRACE.get()) };
    ret[0] = 1;
  }
}

#[test]
fn faction_trace_is_copied_in_scope_and_reports_misses() {
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == 0xB508_B676_6FBB_CC27)
    .expect("the native is generated");
  let signature = vi_js::declare::signature(native).expect("the declaration is available");
  assert!(signature.ends_with("): [boolean, FactionTraceInfo | null]"));
  assert!(!signature.contains("traceInfo:"));
  vi_natives::set_invoker(invoke).expect("the mock is installed");
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let denied = engine
    .eval(
      "try { natives.getEntityFactionTraceInfo(null, 1n); } catch (error) { return /Managed native output/.test(error.message); }",
      None,
      Instant::now(),
    )
    .expect("the script compiles");
  assert_eq!(engine.eval_result(denied), Some(Ok("true".to_owned())));
  // SAFETY: the mock's stack objects remain live until the callback returns.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("the mock scope is installed");
  let id = engine
    .eval(
      "const [ok, trace] = natives.getEntityFactionTraceInfo(null, 1n);
       const [found, empty] = natives.getEntityFactionTraceInfo(null, 0n);
       return ok === true && found === false && empty === null &&
         trace.key === 37 && trace.traceType === 0x5678 && trace.relatedEntity === null &&
         trace.entryIds.join(',') === '-7,19' && trace.position.x === 1.5 &&
         trace.position.y === -2 && trace.position.z === 3.25;",
      None,
      Instant::now(),
    )
    .expect("the script compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
