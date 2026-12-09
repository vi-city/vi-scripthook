// The mock reads the packed record supplied by the generated wrapper or QuickJS.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{
  commands,
  types::{CameraActionEventData, LocationActionEventData},
};

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

const WORDS: [u32; 9] = [0xCAFE_1234, u32::MAX, 3, 4, 5, 6, 7, 8, 9];

unsafe fn mock_submit(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(args.len(), 1);
  assert!(ret.is_empty());
  let count = match hash {
    0xB156_FF78_7B80_57AC => 6,
    0xB69F_133E_ADFB_8D13 | 0xBA43_A917_EB3B_7F52 => 7,
    0xB915_44EC_9476_D61C => 8,
    0xBCCF_DDF4_3BD5_42E9 => 9,
    _ => panic!("unexpected command {hash:016X}"),
  };
  assert_eq!(args[0] % 4, 0);
  // SAFETY: the entry points provide readable storage for exactly this command's field count.
  let words = unsafe { std::slice::from_raw_parts(args[0] as *const u32, count) };
  assert_eq!(words, &WORDS[..count]);
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn native_dword_records_pack_the_verified_fields_and_reject_invalid_values() {
  vi_natives::set_invoker(mock_submit).expect("the mock is installed");
  assert_eq!(size_of::<CameraActionEventData>(), 28);
  assert_eq!(size_of::<LocationActionEventData>(), 36);
  let record = LocationActionEventData(WORDS);
  assert_eq!(LocationActionEventData::from_cells(record.to_cells()), record);
  // SAFETY: this process uses the mock handler above.
  unsafe { commands::submit_location_action_event(&record) };

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const words = [0xCAFE1234, -1, 3, 4, 5, 6, 7, 8, 9];
       for (const invalid of [
         null, words, words.slice(0, 5), [1, 2, 3, 4, 5, 1.5],
         [1, 2, 3, 4, 5, 4294967296], [1, 2, 3, 4, 5, '6'],
       ]) {
         let rejected = false;
         try { natives.submitPackedFourEntryRequest(invalid); }
         catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       natives.submitPackedFourEntryRequest(words.slice(0, 6));
       natives.submitCameraActionEvent(words.slice(0, 7));
       natives.submitMicrogameOverEvent(words.slice(0, 7));
       natives.submitPlayerProgressEvent(words.slice(0, 8));
       natives.submitLocationActionEvent(words);
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 6);
}
