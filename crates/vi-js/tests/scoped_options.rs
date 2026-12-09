//! The stand-in checks the option tags and the two allowed native slot indices.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{NATIVES, ScopedRecordOptions, ScopedRecordSlot, ScopedRecordTarget, commands, types::HandlePair};

const HASH: u64 = 0x1201_450B_0E4B_25BA;
const HANDLE: [u64; 2] = [0x5678, 0x1234];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The caller supplies the live option record for the duration of the invocation.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, HASH);
  assert_eq!(&args[..2], &HANDLE);
  assert!(ret.is_empty());
  // SAFETY: the wrapper and bridge allocate five initialized cells for this pointer.
  let options = unsafe { *(args[2] as *const [u64; 5]) };
  let encode = |low: u32, high: u32| u64::from(low) | (u64::from(high) << 32);
  match options[4] {
    0 => assert_eq!(options, [0; 5]),
    1 => assert_eq!(options, [encode(2.0f32.to_bits(), 1), 0, 2, 0, 1]),
    2 => assert_eq!(
      options,
      [
        1 << 32,
        encode(0xBA10, 1),
        encode(3, 17),
        encode(0, 0.25f32.to_bits()),
        2
      ],
    ),
    3 => assert_eq!(options, [1 << 32, 0, 0, encode(0, (-2.0f32).to_bits()), 3]),
    4 => assert_eq!(options, [1 << 32, 0, 0, encode(0.75f32.to_bits(), 3.0f32.to_bits()), 4]),
    tag => panic!("unexpected options tag {tag}"),
  }
  assert_eq!(args[3], u64::from(options[4] != 1));
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn scoped_record_options_check_both_slots_and_pack_each_variant() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  // SAFETY: the generated wrapper invokes only the in-process mock.
  unsafe {
    commands::set_scoped_record_indexed_options(
      HandlePair(HANDLE),
      &ScopedRecordOptions::Set(ScopedRecordTarget::Distance { value: 2.0, origin: 0 }),
      ScopedRecordSlot::First,
    );
  }
  let native = NATIVES.iter().find(|native| native.hash == HASH).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(reference: HandlePair | null, options: ScopedRecordOptions, slotIndex: 0 | 1): void")
  );
  assert!(declare::types([native]).contains("type ScopedRecordTarget ="));
  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let job = engine
    .eval(
      "const ref = '00000000000056780000000000001234';
     const marker = {kind:'marker',key:0xBA10,origin:17,variant:1};
     for (const [opt, slot] of [
       [{kind:'clear'},2], [{kind:'clear'},-1], [{kind:'clear'},'1'],
       [{kind:'set',target:{...marker,variant:3}},1],
       [{kind:'set',target:{...marker,origin:65536}},1],
       [{kind:'offsetRate',rate:Infinity},1]
     ]) {
       let rejected = false;
       try { natives.setScopedRecordIndexedOptions(ref,opt,slot); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     for (const opt of [{kind:'clear'}, {kind:'moveTowards',target:marker,rate:.25},
                        {kind:'offsetRate',rate:-2}, {kind:'mode4',float24:.75,float28:3}]) {
       natives.setScopedRecordIndexedOptions(ref,opt,1);
     }
     return true;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(job), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 5);
}
