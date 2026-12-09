//! `unsafe`: the stand-in borrows the test VM object inside a native call.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{AnimationData, types::Entity};

const HASH: u64 = 0xB818_030E_885E_113A;
const HEADER: u64 = 0x1122_3344_5566_7788;
const BYTES: usize = AnimationData::PAYLOAD_BYTES + 8;

thread_local! {
  static AVAILABLE: Cell<bool> = const { Cell::new(true) };
  static ROOT: Cell<u64> = const { Cell::new(0) };
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn host(data: &AnimationData, call: &mut dyn FnMut(u64)) {
  if !AVAILABLE.get() {
    return;
  }
  let mut object = [0; BYTES];
  object[..8].copy_from_slice(&HEADER.to_le_bytes());
  object[8..].copy_from_slice(&data.payload());
  let address = object.as_ptr() as u64;
  ROOT.set(address);
  call(address);
  ROOT.set(0);
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, HASH);
  assert!(ret.is_empty());
  let [12, 34, address] = *args else {
    panic!("expected a two-cell entity and the object reference")
  };
  assert_ne!(address, 0);
  assert_eq!(address, ROOT.get());
  // SAFETY: the host set ROOT to the live object of this exact size for the callback.
  let object = unsafe { &*(address as *const [u8; BYTES]) };
  let read = |at| u32::from_le_bytes(object[at..at + 4].try_into().expect("four bytes at the field offset"));
  assert_eq!(object[..8], HEADER.to_le_bytes());
  assert_eq!(read(8), 7);
  assert_eq!(read(12), 9);
  assert_eq!(read(0x14), 1.0f32.to_bits());
  assert_eq!(read(0x24), 0.125f32.to_bits());
  assert_eq!(read(0x28), (-1i32) as u32);
  if CALLS.get() == 0 {
    assert_eq!(read(0x10), 0.5f32.to_bits());
    assert_eq!(read(0x3C), 0x8000_0000);
    assert_eq!(read(0x58), 1.0f32.to_bits());
    assert_eq!(read(0x6C), 45.0f32.to_bits());
    assert_eq!(object[0x8A], 1);
  } else {
    assert_eq!(read(0x10), 0);
    assert_eq!(read(0x3C), 0);
    assert_eq!(object[0x8A], 0);
  }
  CALLS.set(CALLS.get() + 1);
}

fn eval(engine: &Engine, script: &str) {
  let result = engine.eval(script, None, Instant::now()).expect("script run");
  assert_eq!(engine.eval_result(result), Some(Ok("true".to_owned())));
  assert_eq!(ROOT.get(), 0);
}

#[test]
fn animation_data_passes_a_rooted_vm_object_to_both_wrappers() {
  vi_natives::set_invoker(invoke).expect("stand-in invoker");
  // SAFETY: the stand-in keeps its VM object live until the callback returns.
  unsafe { vi_natives::set_animation_data_host(host) }.expect("stand-in host");
  let native = vi_natives::NATIVES.iter().find(|native| native.hash == HASH).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(entity: Entity | null, animationData: AnimationData): void")
  );
  assert!(declare::types([native]).contains("type AnimationData ="));
  let engine = Engine::new(Duration::from_millis(200)).expect("engine");
  eval(
    &engine,
    "const call = natives.playEntityScriptedAnim;
     const entity = '000000000000000C0000000000000022';
     const animation = { dictionary: 7, clip: 9 };
     const result = call(entity, {
       ...animation, startPhase: 0.5, flags38: 0x8000000000000000n,
       position: { x: 1, y: 2, z: 3 }, rotation: { x: 0, y: 45, z: 0 }, flag8A: true,
     });
     for (const argument of [null, { clip: 9 }, { ...animation, blendIn: 1e50 },
         { ...animation, duration: 0.5 }, { ...animation, flags38: 2 ** 53 },
         { ...animation, position: { x: 0, y: 1e50, z: 0 } }]) {
       try { call(entity, argument); return false; } catch (error) {
         if (!(error instanceof TypeError)) return false;
       }
     }
     return result === undefined;",
  );
  assert_eq!(CALLS.get(), 1);
  let data = AnimationData {
    dictionary: 7,
    clip: 9,
    ..AnimationData::default()
  };
  vi_natives::with_animation_data(&data, |object| {
    // SAFETY: the stand-in accepts this entity and the borrowed object supplied by its registered host.
    unsafe { vi_natives::commands::play_entity_scripted_anim(Entity([12, 34]), &object) };
  })
  .expect("stand-in can allocate");
  assert_eq!(CALLS.get(), 2);
  AVAILABLE.set(false);
  eval(
    &engine,
    "try {
       natives.playEntityScriptedAnim('000000000000000C0000000000000022', { dictionary: 7, clip: 9 });
     } catch (error) { return error.message.includes('AnimationData is unavailable'); }
     return false;",
  );
  assert_eq!(CALLS.get(), 2);
}
