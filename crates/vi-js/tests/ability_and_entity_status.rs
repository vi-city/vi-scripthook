// The stand-in reads three ability settings and writes one status byte.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{NATIVES, SpecialAbilityParameters, SpecialAbilitySlot, commands, types::Ped};

const ABILITY: u64 = 0xF6D6_BFE6_D03E_A251;
const QUERY: u64 = 0x96C2_4F74_0576_EE02;
const PED: [u64; 2] = [0x1234_5678_9ABC_DEF0, 0x8000_0000_0000_0001];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The caller supplies the live settings record or status pointer described by the native's prototype.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  match hash {
    ABILITY => {
      assert_eq!(args.len(), 4);
      assert_eq!(&args[..2], &PED);
      assert_eq!(args[2], (CALLS.get() != 0) as u64);
      // SAFETY: this parameter points to at least three initialized float32 fields.
      let floats = unsafe { *(args[3] as *const [f32; 3]) };
      assert_eq!(floats.map(f32::to_bits), [-1.0f32, 0.25, 2.0].map(f32::to_bits));
      assert!(ret.is_empty());
    }
    QUERY => {
      assert_eq!(args.len(), 5);
      assert_eq!(&args[..4], &[123, PED[0], PED[1], 1]);
      assert_eq!(ret.len(), 1);
      // SAFETY: the caller gives the native a writable byte.
      unsafe { (args[4] as *mut u8).write(14) };
      ret[0] = 0;
    }
    _ => panic!("unexpected native {hash:016X}"),
  }
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn ability_settings_check_slots_and_entity_queries_return_failure_status() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  // SAFETY: the generated wrappers call the mock with a live record or status byte.
  unsafe {
    commands::set_special_ability_parameters(
      Ped(PED),
      SpecialAbilitySlot::First,
      &SpecialAbilityParameters([-1.0, 0.25, 2.0]),
    );
    let mut status = 0;
    assert!(!commands::try_query_keyed_entity_data(123, Ped(PED), true, &mut status));
    assert_eq!(status, 14);
  }

  let native = NATIVES.iter().find(|native| native.hash == ABILITY).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(ped: Ped | null, abilityIndex: 0 | 1, parameters: SpecialAbilityParameters): void")
  );

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const ped = '123456789ABCDEF08000000000000001';
     const settings = {float0:-1, float4:0.25, float8:2};
     for (const slot of [-1, 2, 1.25, '1', null, Infinity]) {
       let rejected = false;
       try { natives.setSpecialAbilityParameters(ped, slot, settings); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     natives.setSpecialAbilityParameters(ped, 1, settings);
     const [ok, status] = natives.tryQueryKeyedEntityData(123, ped, true);
     return !ok && status === 14;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 4);
}
