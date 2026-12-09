//! The stand-in gives the bridge an outfit item array that lives only within the managed scope.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{OutfitCollectionCounts, commands, signature::ManagedOutput, types::OutfitCollectionId};

thread_local! {
  static ITEMS: Cell<u64> = const { Cell::new(0) };
}

fn scope(output: ManagedOutput, run: &mut dyn FnMut()) {
  assert_eq!(output, ManagedOutput::OutfitCounts);
  let mut array = [0, (2 << 32) | 2, 8, 0, 0, 0x9A11_0001_0000_001Bu64, 0x23_FFFF_FFF9];
  ITEMS.set(array.as_ptr() as u64);
  run();
  ITEMS.set(0);
  // SAFETY: the callback completed and the mock owns its local array.
  unsafe { array.as_mut_ptr().add(5).write_volatile(0) };
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x279E_BA5C_6B88_DD2F);
  assert_eq!(args.len(), 3);
  assert_eq!(args[2], 1);
  assert_ne!(ITEMS.get(), 0);
  // SAFETY: both the generated Rust wrapper and the JS bridge pass a writable 24-byte record.
  let record = unsafe { &mut *(args[1] as *mut [u64; 3]) };
  assert_eq!(record[0], 0);
  if args[0] == 0 {
    return;
  }
  assert_eq!(args[0], 7);
  record[0] = ITEMS.get();
  let [a, b, c, d] = [
    record[1] as u32,
    (record[1] >> 32) as u32,
    record[2] as u32,
    (record[2] >> 32) as u32,
  ];
  record[1] = u64::from(a.wrapping_add(1)) | (u64::from(b.wrapping_add(2)) << 32);
  record[2] = u64::from(c) | (u64::from(d.wrapping_add(3)) << 32);
  ret[0] = 1;
}

#[test]
fn outfit_counts_preserve_inputs_and_copy_the_items() {
  vi_natives::set_invoker(invoke).expect("the stand-in is installed");
  // SAFETY: the stand-in keeps the complete item array live through each callback.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("the scope is installed");
  let mut counts = OutfitCollectionCounts::new([u32::MAX, 8, 9, 10]);
  let found = vi_natives::with_managed_output(ManagedOutput::OutfitCounts, || {
    // SAFETY: the native call is served by the stand-in with a live output scope.
    unsafe { commands::count_outfit_collection_item_types(OutfitCollectionId([7]), &mut counts, 1) }
  });
  assert_eq!(found, Some(true));
  assert_eq!(counts.counters(), [0, 10, 9, 13]);

  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == 0x279E_BA5C_6B88_DD2F)
    .unwrap();
  let signature = declare::signature(native).expect("the native is available in JS");
  assert!(signature.contains("counts: OutfitItemCounters | null | undefined"));
  assert!(signature.ends_with("): [boolean, OutfitCollectionCounts]"));
  let engine = Engine::new(Duration::from_millis(200)).expect("the JS engine starts");
  let id = engine
    .eval(
      "const seed = {category8: 4294967295, category12: 8, category16: 9, category20: 10};
     const [found, counts] = natives.countOutfitCollectionItemTypes('0000000000000007', seed, 1);
     const [miss, same] = natives.countOutfitCollectionItemTypes('0000000000000000', seed, 1);
     const [, zeroSeed] = natives.countOutfitCollectionItemTypes('0000000000000007', null, 1);
     let invalid = false;
     try {
       natives.countOutfitCollectionItemTypes('0000000000000007', {...seed, category8: -1}, 1);
     } catch (error) { invalid = error instanceof TypeError; }
     return found && !miss && invalid && counts.category8 === 0 && counts.category12 === 10 &&
       counts.category16 === 9 && counts.category20 === 13 && seed.category8 === 4294967295 &&
       counts.items.length === 2 && counts.items[0].entryId === 27 &&
       counts.items[0].word4 === 0x9A110001 && counts.items[1].entryId === -7 &&
       same.category8 === seed.category8 && same.items.length === 0 && zeroSeed.category20 === 3;",
      None,
      Instant::now(),
    )
    .expect("the test script compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
