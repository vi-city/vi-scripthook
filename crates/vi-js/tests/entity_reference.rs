//! The stand-in checks the extra pointer cell the resolver and wrapper provide.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  ffi::c_void,
  ptr,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{EntityReference, NATIVES, commands, types::Entity};

const HANDLE: Entity = Entity([0x1234, 0x5678]);
const COMPUTED_FLOAT: u64 = 0xF639_1E3C_4090_072A;
const FLOAT_14: u64 = 0xFE9A_EBD6_F9FD_3B0E;
const LINKED_FLOAT: u64 = 0xB898_53B7_B990_3B39;
const NORMALIZED_SCALAR: u64 = 0xFC79_6020_E2D4_594F;
static ENTITY_OBJECT: u8 = 13;

thread_local! {
  static RESOLUTIONS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The argument is a pointer to the two initialized cells of a script Entity handle.
unsafe extern "win64" fn resolve(handle: *const u64) -> *mut c_void {
  RESOLUTIONS.set(RESOLUTIONS.get() + 1);
  // SAFETY: the caller passes a live handle containing two initialized cells.
  let cells = unsafe { handle.cast::<[u64; 2]>().read() };
  if cells == HANDLE.0 {
    ptr::from_ref(&ENTITY_OBJECT).cast_mut().cast()
  } else {
    ptr::null_mut()
  }
}

/// # Safety
/// Arguments contain the pointer slot and, for the keyed command, the writable float.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  // SAFETY: the first argument is the address of a live one-cell reference.
  let pointer = unsafe { (args[0] as *const *mut c_void).read() };
  let live = !pointer.is_null();
  if live {
    assert_eq!(pointer, ptr::from_ref(&ENTITY_OBJECT).cast_mut().cast());
  }
  assert_eq!(ret.len(), 1);
  match hash {
    COMPUTED_FLOAT | FLOAT_14 => {
      assert_eq!(args.len(), 3);
      assert_eq!(args[1], 0x1234_FEDC);
      if live || hash == FLOAT_14 {
        // SAFETY: the last argument points to a writable float.
        unsafe { (args[2] as *mut f32).write(if live { -2.25 } else { 1.5 }) };
      }
      ret[0] = u64::from(live);
    }
    0xBD10_8B2F_2E5D_5F55 => {
      assert_eq!(args.len(), 1);
      ret[0] = u64::from(live);
    }
    LINKED_FLOAT => {
      assert_eq!(args.len(), 1);
      ret[0] = u64::from(if live { 3.25f32 } else { 0.0 }.to_bits());
    }
    NORMALIZED_SCALAR => {
      assert_eq!(args.len(), 1);
      ret[0] = u64::from(if live { 0.5f32 } else { 0.0 }.to_bits());
    }
    _ => panic!("unexpected native {hash:016X}"),
  }
}

#[test]
fn entity_references_resolve_typed_handles_and_keep_null_as_a_pointer_slot() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  // SAFETY: this test process invokes only its in-process resolver and handlers.
  unsafe {
    assert!(EntityReference::resolve(HANDLE).is_err());
    vi_natives::set_entity_resolver(resolve).expect("the resolver is installed");
    let entity = EntityReference::resolve(HANDLE).unwrap();
    assert!(commands::has_linked_entity_component_flag_5(&entity));
    assert!(!commands::has_linked_entity_component_flag_5(&EntityReference::NULL));
  }

  let signature = NATIVES.iter().find(|native| native.hash == COMPUTED_FLOAT).unwrap();
  assert_eq!(
    declare::signature(signature).as_deref(),
    Some("(entity: Entity | null, componentKey: number | bigint): [boolean, number]")
  );
  assert!(declare::types([signature]).contains("type Entity ="));

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let job = engine
    .eval(
      "const live = '00000000000012340000000000005678';
     const stale = '00000000000022220000000000004444';
     let rejected = false;
     try { natives.hasLinkedEntityComponentFlag5(4660n); }
     catch (error) { rejected = error instanceof TypeError; }
     const [ok, value] = natives.tryGetEntityKeyedComponentComputedFloat(live, 0x1234FEDC);
     const [found, empty] = natives.tryGetEntityKeyedComponentComputedFloat(stale, 0x1234FEDC);
     const [hasFloat14, float14] = natives.tryGetEntityKeyedComponentFloat14(live, 0x1234FEDC);
     const [hasStaleFloat14, defaultFloat14] = natives.tryGetEntityKeyedComponentFloat14(stale, 0x1234FEDC);
     return rejected && ok && value === -2.25 && !found && empty === 0 && !natives.hasLinkedEntityComponentFlag5(null)
       && hasFloat14 && float14 === -2.25 && !hasStaleFloat14 && defaultFloat14 === 1.5
       && natives.getLinkedComponentFloat5a8(live) === 3.25 && natives.getLinkedComponentFloat5a8(null) === 0
       && natives.getReferencedPedComponentNormalizedScalar(live) === 0.5
       && natives.getReferencedPedComponentNormalizedScalar(null) === 0;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(job), Some(Ok("true".to_owned())));
  assert_eq!(RESOLUTIONS.get(), 7);
}
