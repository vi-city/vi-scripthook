// The mock writes the same 40-byte output record as either interaction task handler.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;

unsafe fn task_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert!(matches!(hash, 0x2479_A6CC_C3FD_E36C | 0xE50C_C3D9_642F_C865));
  assert_eq!(args.len(), 3);
  if args[..2] == [0, 0] {
    ret[0] = 0;
    return;
  }
  assert_eq!(args[..2], [0xAA, 0xBB]);

  let record = [
    0xDEAD_BEEF,
    0x89AB_CDEF,
    0x0123_4567,
    0x2468_ACE0,
    0x1357_9BDF,
    0xFEDC_BA98,
    0x7654_3210,
    0xB4A5_9687,
    0xF0E1_D2C3,
    (-17_i32) as u32,
  ];
  // SAFETY: the command bridge reserves 40 writable bytes for this out parameter.
  unsafe { *(args[2] as *mut [u32; 10]) = record };
  ret[0] = 1;
}

#[test]
fn ped_interaction_decodes_both_unaligned_nested_values() {
  vi_natives::set_invoker(task_handler).expect("the mock is installed");
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "for (const lookup of [natives.tryGetPedInteractionTaskC9843c43, natives.tryGetPedInteractionTaskE4b1cf68]) {
         const [found, { entity, guid, stateValue }] = lookup('00000000000000AA00000000000000BB');
         if (!found || entity !== '0123456789ABCDEF13579BDF2468ACE0' ||
             guid !== '76543210FEDCBA98F0E1D2C3B4A59687' || stateValue !== -17) return false;
         const [missing, empty] = lookup(null);
         if (missing || empty.entity !== null || empty.guid !== null || empty.stateValue !== 0) return false;
       }
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
