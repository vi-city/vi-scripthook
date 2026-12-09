//! The stand-in publishes rooted mixed arrays and releases them when the native output scope ends.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  NetworkEntryGroupDetails as Layout, capture_network_group_text, signature::ManagedOutput, with_network_group_items,
};

const HASH: u64 = 0x5A83_4980_4CB7_3DEB;

thread_local! {
  static ITEMS: Cell<u64> = const { Cell::new(0) };
}

fn scope(kind: ManagedOutput, call: &mut dyn FnMut()) {
  assert_eq!(kind, ManagedOutput::NetworkEntryGroupDetails);
  let mut array = [
    0,
    (2 << 32) | 2,
    24,
    0x201B,
    0,
    (1 << 32) | 9,
    1,
    99,
    (3 << 32) | 4,
    1,
    u64::MAX,
  ];
  ITEMS.set(array.as_mut_ptr() as u64);
  call();
  ITEMS.set(0);
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, HASH);
  let [key, index, address, omit] = *args else {
    panic!("expected four argument cells")
  };
  assert_eq!(key, 7);
  assert!(index <= u64::from(u16::MAX));
  if index == 4 {
    return;
  }
  let first = address + Layout::FIRST_TEXT_OFFSET;
  // SAFETY: the caller supplies the full output record aligned to a VM cell.
  let output = unsafe { &mut *(address as *mut [u64; Layout::CELL_COUNT]) };
  assert_eq!(*output, [0; Layout::CELL_COUNT]);
  output[0] = 12;
  output[1] = 34;
  if omit == 0 {
    for (i, value) in ["One", "", "Two", "Three"].into_iter().enumerate() {
      output[i + 2] = 1;
      capture_network_group_text(first + 8 * i as u64, 0, || value.to_owned());
    }
  }
  output[6] = u64::MAX;
  output[7] = 1;
  output[8] = (5 << 32) | 7;
  output[9] = ITEMS.get();
  output[10] = (3 << 32) | 8;
  output[16] = (255 << 32) | 20;
  let items = address + Layout::ITEMS_OFFSET;
  with_network_group_items(items + 8, || {
    capture_network_group_text(0, 0x0D9D_E9B8, || panic!("the other array was captured"));
  });
  with_network_group_items(items, || {
    capture_network_group_text(0, 0x1783_522E, || "Third".to_owned());
    if index != 2 {
      capture_network_group_text(0, 0x0D9D_E9B8, || "First".to_owned());
    }
  });
  ret[0] = 1;
}

#[test]
fn network_entry_group_copies_primary_and_nested_text_with_validated_index() {
  vi_natives::set_invoker(invoke).expect("stand-in invoker");
  // SAFETY: the stand-in keeps the VM array live for the callback.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("stand-in managed scope");
  let native = vi_natives::NATIVES.iter().find(|native| native.hash == HASH).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(
      "(groupKey: number | bigint, entryIndex: number, omitPrimaryText: boolean): [boolean, NetworkEntryGroupDetails | null]"
    )
  );
  let types = declare::types([native]);
  assert!(types.contains("type NetworkEntryGroupDetails ="));
  assert!(types.contains("type Guid128 ="));
  let engine = Engine::new(Duration::from_millis(200)).expect("engine");
  let id = engine
    .eval(
      "const call = natives.tryGetNetworkEntryGroupDetails;
     const [found, record] = call(7, 0, false);
     const [omitted, shorter] = call(7, 1, true);
     const [miss, missing] = call(7, 4, false);
     let badCount = false;
     try { call(7, 2, false); } catch (error) { badCount = error.message.includes('invalid array'); }
     let invalidIndices = 0;
     for (const index of [-1, 65536, 1.5]) {
       try { call(7, index, false); } catch (error) { if (error instanceof TypeError) invalidIndices++; }
     }
     return found && omitted && !miss && missing === null && badCount && invalidIndices === 3 &&
       record.entryId === '000000000000000C0000000000000022' &&
       record.primaryText.join('|') === 'One||Two|Three' && shorter.primaryText === null &&
       record.items[0].text === 'First' && record.items[0].key === 9 && record.items[0].kind === 1 &&
       record.items[1].text === 'Third' && record.items[1].value16 === 18446744073709551615n &&
       shorter.items.length === 2 && record.hash48 === 18446744073709551615n && record.hash68 === 5 &&
       record.words[80] === 8 && record.words[128] === 20 && record.byte132 === 255;",
      None,
      Instant::now(),
    )
    .expect("script result");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
