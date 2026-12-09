//! The stand-in reads the query position and exclusion payload and copies a keyed record.

#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::{KeyedRecordData, NATIVES, PackedHash32Array, Vector3, commands};

const QUERY: u64 = 0xAC4B_7EBC_A298_778F;
const EXCLUSIONS: [u32; 3] = [713, u32::MAX, 0xEDFE_0123];

/// # Safety
/// The caller supplies an aligned vector, a DWORD result slot, a keyed-record result slot, and an inline array.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, QUERY);
  assert_eq!(args.len(), 4);
  assert_eq!(ret.len(), 1);
  assert_eq!(args[0] % 16, 0);
  // SAFETY: both entry points supply a live aligned vector and the packed array's five initialized header cells.
  let (position, array) = unsafe { (*(args[0] as *const [u64; 2]), &*(args[3] as *const [u64; 5])) };
  assert_eq!(position, Vector3::new(1.0, -2.0, 3.0).to_cells());
  assert_eq!(array[2], 4);
  if array[1] == 0 {
    ret[0] = 0;
    return;
  }
  assert_eq!(array[1], EXCLUSIONS.len() as u64);
  // SAFETY: the packed array includes the declared number of initialized DWORDs at +0x28.
  let excluded = unsafe { *((args[3] + 0x28) as *const [u32; 3]) };
  assert_eq!(excluded, EXCLUSIONS);
  let [xy, zw] = Vector3::new(4.0, 5.0, -6.0).to_cells();
  let record = [0xAABB_CCDD, 0, xy, zw, 0xDEAD_0000_0000_0000, 0, 0];
  // SAFETY: both output slots are writable. The record's last DWORD is at +0x30.
  unsafe {
    (args[1] as *mut u32).write(29);
    (args[2] as *mut u8).copy_from_nonoverlapping(record.as_ptr().cast::<u8>(), 52);
  }
  ret[0] = 1;
}

#[test]
fn scoped_entry_query_reads_inline_hashes_and_returns_the_selected_record() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let exclusions = PackedHash32Array::new(&EXCLUSIONS).expect("the input can be packed");
  let mut entry = KeyedRecordData::default();
  let mut id = 0;
  // SAFETY: this process invokes only its mock, with live input and output storage.
  assert!(unsafe {
    commands::try_find_scoped_entry_excluding_keys(&Vector3::new(1.0, -2.0, 3.0), &mut id, &mut entry, &exclusions)
  });
  assert_eq!(id, 29);
  assert_eq!(entry.key(), 0xAABB_CCDD);

  let native = NATIVES.iter().find(|native| native.hash == QUERY).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(position: Vector3 | null, excludedIds: readonly (number | bigint)[]): [boolean, number, KeyedRecordData]")
  );
  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let job = engine
    .eval(
      "const position = {x:1,y:-2,z:3};
     let rejected = false;
     try { natives.tryFindScopedEntryExcludingKeys(position, [713,'bad']); }
     catch (error) { rejected = error instanceof TypeError; }
     const [ok,id,entry] = natives.tryFindScopedEntryExcludingKeys(position, [713,-1n,0xEDFE0123]);
     const [found,emptyId,emptyEntry] = natives.tryFindScopedEntryExcludingKeys(position, []);
     return rejected && ok && id === 29 && entry.key === 0xAABBCCDD && entry.position.z === -6 &&
       entry.typeHash === 0xDEAD0000 && !found && emptyId === 0 && emptyEntry.key === 0;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(job), Some(Ok("true".to_owned())));
}
