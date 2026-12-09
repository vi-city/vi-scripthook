//! The stand-in writes 16-aligned outputs and leases its VM arrays for the duration of the scope.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::signature::ManagedOutput;

thread_local! {
  static TYPES_READY: Cell<bool> = const { Cell::new(false) };
  static ARRAYS: Cell<[u64; 2]> = const { Cell::new([0, 0]) };
  static ACTIVE_OUTPUT: Cell<Option<ManagedOutput>> = const { Cell::new(None) };
}

fn scope(kind: ManagedOutput, call: &mut dyn FnMut()) {
  if !TYPES_READY.get() {
    return;
  }
  let mut first = [0u64, (2 << 32) | 2, 4, 0, 0, (5 << 32) | 0xFFFF_FFFF];
  let mut last = [0u64, (1 << 32) | 1, 4, 0, 0, 42];
  ARRAYS.set([first.as_ptr() as u64, last.as_ptr() as u64]);
  ACTIVE_OUTPUT.set(Some(kind));
  call();
  ACTIVE_OUTPUT.set(None);
  ARRAYS.set([0, 0]);
  // SAFETY: the two arrays are local and the callback has returned.
  unsafe {
    first.as_mut_ptr().add(5).write_volatile(0);
    last.as_mut_ptr().add(5).write_volatile(0);
  }
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash == 0xA438_C806_B972_B667 {
    assert_eq!(ACTIVE_OUTPUT.get(), Some(ManagedOutput::VariantRegistry));
    assert_eq!(args.len(), 2);
    assert_eq!(args[1] % 8, 0);
    if args[0] != 0 {
      let [first, last] = ARRAYS.get();
      // SAFETY: the bridge supplies at least 24 writable bytes.
      unsafe { (args[1] as *mut [u64; 3]).write([first, 0, last]) };
      ret[0] = 1;
    }
    return;
  }
  assert_eq!(ACTIVE_OUTPUT.get(), Some(ManagedOutput::CombatContext));
  let pointer = match hash {
    0x0466_47A0_E676_706E => {
      assert_eq!(args.len(), 3);
      assert_eq!(args[1], 89);
      args[2]
    }
    0x3E48_8E76_D2A7_A0E1 => {
      assert_eq!(args.len(), 2);
      args[1]
    }
    _ => panic!("unexpected native {hash:016X}"),
  };
  assert_ne!(ARRAYS.get(), [0, 0]);
  assert_eq!(pointer % 16, 0);
  // SAFETY: both generated signatures place a writable 128-byte output at the last cell.
  let output = unsafe { &mut *(pointer as *mut [u64; 16]) };
  assert_eq!(*output, [0; 16]);
  if args[0] == 0 {
    return;
  }
  output[..2].copy_from_slice(&vi_natives::Vector3::new(1.0, -2.0, 3.0).to_cells());
  output[2] = (u64::from(2.5f32.to_bits()) << 32) | 7;
  output[3] = (63 << 32) | 4;
  output[10] = ARRAYS.get()[0];
  output[13] = ARRAYS.get()[1];
  output[15] = 0x0809u64 << 32;
  ret[0] = 1;
}

#[test]
fn managed_records_copy_all_dword_arrays_before_leaving_scope() {
  vi_natives::set_invoker(invoke).expect("the mock is installed");
  // SAFETY: the mock keeps the aligned DWORD arrays alive through the callback.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("the mock scope is installed");
  let engine = Engine::new(Duration::from_millis(200)).expect("the JS engine starts");
  let now = Instant::now();
  let unavailable = engine.eval(
    "try { natives.tryCopyKeyedCombatContextData(7); } catch (error) { return /Managed native output/.test(error.message); }",
    None, now,
  ).unwrap();
  assert_eq!(engine.eval_result(unavailable), Some(Ok("true".to_owned())));
  TYPES_READY.set(true);
  let done = engine
    .eval(
      "const [keyed, a] = natives.tryCopyKeyedCombatContextData(7);
     const [scoped, b] = natives.tryCopyScopedCombatContextData(7, 89);
     const [found, empty] = natives.tryCopyScopedCombatContextData(0, 89);
     const passed = keyed && scoped && !found && empty === null &&
       a.position.x === 1 && a.position.y === -2 && a.position.z === 3 &&
       a.mode === 4 && a.scalar20 === 2.5 && a.words[28] === 63 &&
       a.words[124] === 9 && a.words[125] === 8 &&
       a.entries80.join(',') === '4294967295,5' && a.entries88.length === 0 &&
       a.entries104[0] === 42 && JSON.stringify(a) === JSON.stringify(b);
     return passed || JSON.stringify({keyed, scoped, found, empty, a, b});",
      None,
      now,
    )
    .unwrap();
  assert_eq!(engine.eval_result(done), Some(Ok("true".to_owned())));
  let variants = engine
    .eval(
      "const [hit, arrays] = natives.tryGetVariantRegistryRecord24(67);
     const [miss, empty] = natives.tryGetVariantRegistryRecord24(0);
     return hit && !miss && empty === null && arrays.entries0[0] === 4294967295 &&
       arrays.entries0[1] === 5 && arrays.entries8.length === 0 && arrays.entries16[0] === 42;",
      None,
      now,
    )
    .unwrap();
  assert_eq!(engine.eval_result(variants), Some(Ok("true".to_owned())));
}
