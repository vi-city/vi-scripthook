// The stand-in reads the task records while the Rust wrapper or QuickJS bridge keeps them live.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{
  MeleeTaskParameters, Vector3, commands,
  types::{Entity, Ped},
};

const ACTOR: [u64; 2] = [0x0123_4567_89AB_CDEF, 0x1000_0000_0000_0001];
const TARGET: [u64; 2] = [0x0123_4567_89AB_CD01, 0x1000_0000_0000_0002];

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

/// # Safety
/// The handler arguments follow one of the five tested native signatures.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  if hash == 0x13AF_BB72_F460_85FE {
    assert_eq!(args.len(), 3);
    assert_eq!(&args[..2], &ACTOR);
    assert_eq!(args[2] % 16, 0);
    assert!(ret.is_empty());
    // SAFETY: the typed wrapper supplies ten initialized cells for the aligned IK record.
    let cells = unsafe { *(args[2] as *const [u64; 10]) };
    assert_eq!(&cells[..2], &[7, 0]);
    assert_eq!(&cells[2..4], &Vector3::new(1.25, -2.5, 3.75).to_cells());
    assert_eq!(&cells[4..6], &[0, 0]);
    assert_eq!(
      &cells[6..],
      &[0x0000_0008_FFFF_FFFF, 0x0000_0002_0000_0009, 0x0000_000A_0000_00FF, 11]
    );
    return;
  }

  assert_eq!(args.len(), 1);
  // SAFETY: each melee and grapple wrapper supplies at least nine initialized cells.
  let cells = unsafe { *(args[0] as *const [u64; 9]) };
  assert_eq!(&cells[..2], &ACTOR);
  assert_eq!(&cells[2..4], &TARGET);
  assert_eq!(
    &cells[4..],
    &[
      0xC001_C0DE_0003_0201,
      0x0000_000B_0000_0028,
      0x0000_000D_0000_000C,
      0x0000_000F_0000_000E,
      0xAABB_CCDD
    ],
  );
  match hash {
    0x4C72_E4F5_B7D3_662F | 0x3105_1584_8865_D005 => {
      assert_eq!(ret.len(), 1);
      ret[0] = 1;
    }
    0x7890_01C6_E393_2EB5 | 0x7762_85A4_5FA0_C0DF => assert!(ret.is_empty()),
    _ => panic!("unexpected native {hash:016X}"),
  }
}

#[test]
fn task_requests_pack_handles_options_and_aligned_ik_vectors() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let task = MeleeTaskParameters {
    actor: Ped(ACTOR),
    target: Some(Entity(TARGET)),
    mode: 1,
    byte33: 2,
    byte34: 3,
    profile_key: 0xC001_C0DE,
    dword40: 40,
    fields: [11, 12, 13, 14, 15],
    flags: 0xAABB_CCDD,
  };
  // SAFETY: this test process invokes the stand-in above.
  assert!(unsafe { commands::task_grapple(&task) });

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const actor = '0123456789ABCDEF1000000000000001';
       const task = {actor, target:'0123456789ABCD011000000000000002', mode:1, byte33:2, byte34:3,
           profileKey:0xC001C0DE, dword40:40, fields:[11,12,13,14,15], flags:0xAABBCCDD};
       const aim = {mode:7, targetPosition:{x:1.25,y:-2.5,z:3.75}, target:null,
           dword48:-1, dword52:8, dword56:9, byte60:2, byte64:255, dword68:10, dword72:11};
       for (const invalid of [
         () => natives.taskMelee({...task, actor:null}),
         () => natives.taskGrapple({...task, fields:[11,12,13,14]}),
         () => natives.taskPutPedDirectlyIntoGrapple({...task, byte33:256}),
         () => natives.inverseKinematicsPointAt(actor, {...aim, targetPosition:null})
       ]) {
         let rejected = false;
         try { invalid(); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       if (!natives.taskMelee(task) || !natives.taskGrapple(task)) return false;
       natives.taskPutPedDirectlyIntoMelee(task);
       natives.taskPutPedDirectlyIntoGrapple(task);
       natives.inverseKinematicsPointAt(actor, aim);
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 6);
}
