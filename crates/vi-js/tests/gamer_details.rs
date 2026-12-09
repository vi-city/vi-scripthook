//! The stand-in supplies the display name only during the native call.

#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::{GamerDetails, capture_gamer_name, signature::ManagedOutput, with_gamer_name_capture};

fn scope(output: ManagedOutput, run: &mut dyn FnMut()) {
  assert_eq!(output, ManagedOutput::GamerDetails);
  run();
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x3F53_1268_3BF8_A426);
  assert_eq!(args.len(), 2);
  assert!(ret.is_empty());
  // SAFETY: the argument addresses the bridge's initialized 12-byte input handle.
  let input = unsafe { (args[0] as *const u64).read_unaligned() };
  if input == 0 {
    return;
  }
  // SAFETY: the argument addresses at least seven aligned output cells owned by the bridge.
  let output = unsafe { &mut *(args[1] as *mut [u64; 7]) };
  assert_eq!(*output, [0; 7]);
  let slot = args[1] + GamerDetails::DISPLAY_NAME_OFFSET;
  capture_gamer_name(slot + 8, || panic!("the other slot was captured"));
  if input != 2 {
    let mut source = if input == 3 {
      String::new()
    } else {
      "Álvaro".to_owned()
    };
    capture_gamer_name(slot, || source.clone());
    source.clear();
  }
  // Cell 5 is deliberately unreadable as a pointer.
  *output = [0x12, 0xFFFF_FFFF_0000_0034, 0x8_0000_0007, 0xA_0000_0009, 11, 1, 255];
}

#[test]
fn gamer_details_capture_live_text_and_copy_scalar_values() {
  vi_natives::set_invoker(invoke).expect("the stand-in is installed");
  // SAFETY: the stand-in keeps the whole output live through the callback.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("the scope is installed");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == 0x3F53_1268_3BF8_A426)
    .unwrap();
  let signature = declare::signature(native).expect("the native is callable");
  assert_eq!(signature, "(gamerHandle?: GamerHandle | null): GamerDetails | null");
  let declarations = declare::types([native]);
  assert!(declarations.contains("type GamerHandle = "));
  assert!(declarations.contains("type GamerDetails = "));

  let engine = Engine::new(Duration::from_millis(200)).expect("the JS engine starts");
  let id = engine
    .eval(
      "const call = natives.networkGetGamerDetails;
       const record = call('00000000000000010000000000000000');
       const empty = call('00000000000000030000000000000000');
       let missing = false;
       try { call('00000000000000020000000000000000'); }
       catch (error) { missing = error.message.includes('without a captured display name'); }
       return call(null) === null && missing && empty.displayName === '' &&
         record.displayName === 'Álvaro' && record.gamerHandle === '00000000000000120000000000000034' &&
         record.words[12] === 4294967295 && record.words[16] === 7 && record.words[20] === 8 &&
         record.words[24] === 9 && record.words[28] === 10 && record.words[32] === 11 &&
         record.byte48 === 255;",
      None,
      Instant::now(),
    )
    .expect("the test script compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn gamer_name_capture_restores_the_outer_destination() {
  let (_, name) = with_gamer_name_capture(8, || {
    let (_, nested) = with_gamer_name_capture(16, || {
      capture_gamer_name(8, || panic!("the outer slot was captured during the inner call"));
      capture_gamer_name(16, || "inner".to_owned());
    });
    assert_eq!(nested.as_deref(), Some("inner"));
    capture_gamer_name(8, || "outer".to_owned());
    capture_gamer_name(8, || panic!("the same slot was captured twice"));
  });
  assert_eq!(name.as_deref(), Some("outer"));
  capture_gamer_name(8, || panic!("the capture remained active after the call"));
}
