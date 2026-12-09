// The mock writes through the output pointer just as the volume component handler does.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{VolumeComponent30Data, commands, types::VolumeId};

unsafe fn volume_component_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x709F_D3E7_5432_4D2A);
  assert_eq!(args.len(), 2);
  assert_eq!(args[1] % 16, 0);
  if args[0] != 42 {
    ret[0] = 0;
    return;
  }

  let mut data = [0_u8; 46];
  for (lane, value) in data[..12].chunks_exact_mut(4).zip([1.5_f32, -2.25, 3.75]) {
    lane.copy_from_slice(&value.to_le_bytes());
  }
  data[16..20].copy_from_slice(&0xFEDC_BA98_u32.to_le_bytes());
  data[40] = 1;
  // SAFETY: both callers reserve 48 writable bytes at the checked alignment.
  unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), args[1] as *mut u8, data.len()) };
  ret[0] = 1;
}

#[test]
fn volume_component_output_is_aligned_and_decoded_by_both_callers() {
  vi_natives::set_invoker(volume_component_handler).expect("the mock is installed");
  assert_eq!(align_of::<VolumeComponent30Data>(), 16);
  assert_eq!(size_of::<VolumeComponent30Data>(), 48);

  let mut rust_data = VolumeComponent30Data::default();
  // SAFETY: this process uses the mock handler above, which writes 46 bytes on a match.
  assert!(unsafe { commands::try_get_volume_component_30_data(VolumeId([42]), &mut rust_data) });
  assert_eq!(rust_data.position().z, 3.75);
  assert_eq!(rust_data.key(), 0xFEDC_BA98);
  assert!(rust_data.status());

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const [ok, { position, key, status }] = natives.tryGetVolumeComponent30Data('000000000000002A');
       const [found, empty] = natives.tryGetVolumeComponent30Data('000000000000002B');
       return ok && position.x === 1.5 && position.y === -2.25 && position.z === 3.75 &&
         key === 0xFEDCBA98 && status === true && !found && empty.status === false;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
