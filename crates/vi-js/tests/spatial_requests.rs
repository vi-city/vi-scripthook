// The stand-in checks the pointer layouts and array spans passed to spatial request handlers.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{SpatialCollectionRequest, Vector3, VolumeLockRequest, commands};

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// A nonzero address points at the live packed DWORD array prepared for this call.
unsafe fn expect_keys(address: u64, expected: &[u32]) {
  if expected.is_empty() {
    assert_eq!(address, 0);
    return;
  }
  assert_ne!(address, 0);
  let words = address as *const u32;
  // SAFETY: the fixture only reads the array fields and elements produced by the bridge or wrapper.
  unsafe {
    assert_eq!(*words.add(2), expected.len() as u32);
    assert_eq!(*words.add(4), 4);
    assert_eq!(std::slice::from_raw_parts(words.add(10), expected.len()), expected);
  }
}

/// # Safety
/// The wrappers provide the signature for the selected hash and keep its arguments live through the call.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  assert_eq!(ret.len(), 1);
  assert_ne!(args[0], 0);
  assert_eq!(args[0] % 16, 0);
  let position = Vector3::new(1.0, -2.0, 3.5).to_cells();
  let record = args[0] as *const u64;
  if hash == 0x0E60_2F84_4822_A017 {
    assert_eq!(args.len(), 1);
    // SAFETY: the entity-or-position wrapper supplies seven cells through its final byte option.
    let cells = unsafe { *record.cast::<[u64; 7]>() };
    assert_eq!(&cells[..2], &[0, 0]);
    assert_eq!(&cells[2..4], &position);
    assert_eq!(cells[4], (2 << 32) | u64::from(1.5_f32.to_bits()));
    assert_eq!(cells[5], (u64::from((-1.0_f32).to_bits()) << 32) | 255);
    assert_eq!(cells[6], 17);
    ret[0] = 42;
    return;
  }

  // SAFETY: all three collection operations supply at least their nine shared cells.
  let cells = unsafe { *record.cast::<[u64; 9]>() };
  assert_eq!(&cells[..2], &position);
  assert_eq!(&cells[2..4], &[0, 0]);
  assert_eq!(cells[4], (0x8420 << 32) | u64::from(12.5_f32.to_bits()));
  let overrides: [u32; 16] = std::array::from_fn(|index| index as u32);
  match hash {
    0x5E4F_8A54_789B_D137 => {
      assert_eq!(args, &[args[0], 1]);
      // SAFETY: both arrays are kept live through this call.
      unsafe {
        expect_keys(cells[5], &[1, 2, 3, 4, u32::MAX]);
        expect_keys(cells[8], &overrides);
      }
      ret[0] = 1;
    }
    0xCC74_09CF_0061_A380 => {
      assert_eq!(args.len(), 1);
      assert_eq!([cells[5], cells[8]], [0, 0]);
      ret[0] = 1;
    }
    0xABC5_EDE9_6572_F653 => {
      assert_eq!(args.len(), 1);
      assert_eq!(cells[6], 0xCAFE_1234);
      // SAFETY: volume-lock requests extend the record with a DWORD at byte 72.
      assert_eq!(unsafe { *record.add(9) }, 99);
      // SAFETY: both arrays are kept live through this call.
      unsafe {
        expect_keys(cells[5], &[1, 2, 3, 4, u32::MAX]);
        expect_keys(cells[8], &overrides);
      }
      ret[0] = 11;
    }
    _ => panic!("unexpected native {hash:016X}"),
  }
}

#[test]
fn spatial_requests_pack_aligned_targets_and_bound_the_inline_arrays() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let groups = [1, 2, 3, 4, u32::MAX, 7];
  let overrides: [u32; 17] = std::array::from_fn(|index| index as u32);
  let request = VolumeLockRequest {
    collection: SpatialCollectionRequest {
      position: Vector3::new(1.0, -2.0, 3.5),
      entity: None,
      radius: 12.5,
      flags: 0x8420,
      group_keys: groups.as_slice(),
      override_keys: overrides.as_slice(),
    },
    dword48: 0xCAFE_1234,
    dword72: 99,
  };
  // SAFETY: the stand-in reads the initialized request and its own bounded key spans.
  assert_eq!(unsafe { commands::request_volume_lock(&request) }.0, [11]);

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const position = {x:1, y:-2, z:3.5};
       const spatial = {position, entity:null, durationSeconds:1.5, radiusPreset:2, radius:-1, byte40:255, byte48:17};
       const collection = {position, entity:null, radius:12.5, flags:0x8420,
         groupKeys:[1,2,3,4,-1,'past limit'], overrideKeys:Array.from({length:17}, (_, i) => i)};
       for (const bad of [
         () => natives.submitEntityOrPositionSpatialRequest({...spatial, byte48:256}),
         () => natives.submitEntityOrPositionSpatialRequest({...spatial, radius:Infinity}),
         () => natives.trySubmitSpatialCollectionRequest({...collection, flags:65536}, true),
         () => natives.trySubmitSpatialCollectionRequest({...collection, groupKeys:[1.25]}, true)
       ]) {
         let rejected = false;
         try { bad(); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       return natives.submitEntityOrPositionSpatialRequest(spatial) === 42 &&
         natives.trySubmitSpatialCollectionRequest(collection, true) &&
         natives.trySubmitSpatialVolumeLockRequest({...collection, groupKeys:[], overrideKeys:[]}) &&
         natives.requestVolumeLock({collection, dword48:0xCAFE1234, dword72:99}) === '000000000000000B';",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 5);
}
