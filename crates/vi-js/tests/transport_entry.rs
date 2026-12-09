// The stand-in reads all three VM strings and the aligned vectors before returning.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  ffi::{CStr, c_char},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  NATIVES, TransportEntryParameters, Vector3, commands,
  types::{Ped, Vehicle},
};

const HASH: u64 = 0x77D6_3490_511C_522F;
const PED: [u64; 2] = [0x1234, 0x1111];
const VEHICLE: [u64; 2] = [0xABCD, 0x2222];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The caller supplies the aligned record and keeps its VM strings alive through this call.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, HASH);
  assert_eq!(args.len(), 1);
  assert!(ret.is_empty());
  assert_eq!(args[0] % 16, 0);
  // SAFETY: the bridge and Rust wrapper provide 20 initialized cells aligned to 16 bytes.
  let cells = unsafe { &*(args[0] as *const [u64; 20]) };
  let expected = [Some(c"first"), (CALLS.get() != 0).then_some(c"second"), Some(c"third")];
  for (&slot, expected) in cells.iter().take(3).zip(expected) {
    if let Some(expected) = expected {
      assert_ne!(slot, 0);
      let base = slot as *const u8;
      // SAFETY: a nonzero slot is an initialized VM string with an external, live C string.
      unsafe {
        assert_eq!(*base.add(0x14) & 4, 4);
        let chars = base.add(0x28).cast::<*const c_char>().read();
        assert_eq!(CStr::from_ptr(chars), expected);
      }
    } else {
      assert_eq!(slot, 0);
    }
  }
  assert_eq!(&cells[3..5], &PED);
  assert_eq!(&cells[5..7], &VEHICLE);
  assert_eq!(&cells[7..11], &[0, 0, 0, 0x1122_3344_5566_7788]);
  assert_eq!(&cells[12..14], &Vector3::new(0.5, 1.0, -4.0).to_cells());
  assert_eq!(&cells[14..16], &Vector3::new(1.0, 2.0, 3.0).to_cells());
  assert_eq!(cells[16], 0x1200_3F80_0000);
  assert_eq!(cells[18], 0x0000_07D0_FFFF_FFFF);
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn transport_records_keep_nested_strings_alive_and_place_vectors_at_aligned_offsets() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let params = TransportEntryParameters {
    text: [Some(c"first"), None, Some(c"third")],
    ped: Ped(PED),
    vehicle: Vehicle(VEHICLE),
    target: None,
    target_bone: 0x5566_7788,
    target_option: 0x1122_3344,
    target_offset: Vector3::new(0.5, 1.0, -4.0),
    fallback_position: Vector3::new(1.0, 2.0, 3.0),
    speed: 1.0,
    entry_flags: 0x1200,
    seat_index: -1,
    timeout_ms: 2000,
  };
  // SAFETY: the generated wrapper invokes only the in-process mock.
  unsafe { commands::task_enter_transport(&params) };
  let native = NATIVES.iter().find(|native| native.hash == HASH).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(parameters: TransportEntryParameters): void")
  );
  assert!(declare::types([native]).contains("ped: Ped; vehicle: Vehicle; target: Entity | null"));

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const params = {
       text:['first','second','third'], ped:'00000000000012340000000000001111',
       vehicle:'000000000000ABCD0000000000002222', target:null,
       targetBone:0x55667788, targetOption:0x11223344, targetOffset:{x:.5,y:1,z:-4},
       fallbackPosition:{x:1,y:2,z:3}, speed:1, entryFlags:0x1200, seatIndex:-1, timeoutMs:2000
     };
     for (const patch of [{text:['first',null]}, {text:['a\\0b',null,null]}, {timeoutMs:0xFFFFFFFF}, {seatIndex:1.5}]) {
       let rejected = false;
       try { natives.taskEnterTransport({...params,...patch}); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     natives.taskEnterTransport(params);
     return true;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 2);
}
