// The stand-in writes the 64-byte serializer output through the command bridge's pointer.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{InteractionTargetState, Vector3};

unsafe fn interaction_target_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  let (out, vector_at, entity, position) = match hash {
    0x5680_856F_01EE_7C7F => {
      assert_eq!(args.len(), 3);
      if args[..2] == [0, 0] {
        ret[0] = 0;
        return;
      }
      assert_eq!(args[..2], [0xAA, 0xBB]);
      (args[2], 4, [0x1234, 0x5678], Vector3::new(1.5, -2.25, 3.75))
    }
    0xB845_C964_C798_4C2E => {
      assert_eq!(args.len(), 2);
      assert_eq!(args[0], 7);
      (args[1], 6, [0, 0], Vector3::new(-10.0, 12.5, 21.25))
    }
    _ => panic!("unexpected command {hash:016X}"),
  };
  assert_eq!(out % 16, 0);
  let mut record = [0; 8];
  record[..2].copy_from_slice(&entity);
  record[vector_at..vector_at + 2].copy_from_slice(&position.to_cells());
  // SAFETY: the bridge reserves 64 writable bytes at the checked alignment.
  unsafe { *(out as *mut [u64; 8]) = record };
  ret[0] = 1;
}

#[test]
fn interaction_target_state_uses_aligned_storage_for_both_natives() {
  vi_natives::set_invoker(interaction_target_handler).expect("the mock is installed");
  assert_eq!(align_of::<InteractionTargetState>(), 16);
  assert_eq!(size_of::<InteractionTargetState>(), 64);

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const [pedFound, ped] = natives.tryGetPedItemInteractionTaskStateData('00000000000000AA00000000000000BB');
       const [playerFound, player] = natives.tryGetPlayerComponentStateData(7);
       const [missing, empty] = natives.tryGetPedItemInteractionTaskStateData(null);
       return pedFound && ped.entity === '00000000000012340000000000005678' &&
         ped.relativePosition.y === -2.25 && ped.relativePosition.z === 3.75 && ped.position.x === 0 &&
         playerFound && player.entity === null && player.relativePosition.z === 0 &&
         player.position.x === -10 && player.position.z === 21.25 &&
         !missing && empty.entity === null && empty.position.x === 0;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
